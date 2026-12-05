"""Adversarial tests for the role-bundle recipient extraction command."""
import hashlib
import os
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
EXTRACT = ROOT / "acceptance" / "extract-bundle.py"
sys.path.insert(0, str(ROOT / "acceptance"))
import extract_bundle


class RoleExtractionTest(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.root = Path(self.scratch.name)
        self.archive = self.root / "bundle.zip"
        self.destination = self.root / "recipient"

    def write(self, entries):
        with zipfile.ZipFile(self.archive, "w") as archive:
            for name, mode in entries:
                info = zipfile.ZipInfo(name)
                info.create_system = 3
                info.external_attr = mode << 16
                archive.writestr(info, b"payload" if not name.endswith("/") else b"")

    def extract(self):
        return subprocess.run([sys.executable, str(EXTRACT), str(self.archive),
                               str(self.destination)], cwd=self.root, capture_output=True, text=True,
                              timeout=30)

    def assert_rejected(self, entries):
        if self.destination.is_symlink():
            self.destination.unlink()
        elif self.destination.exists():
            shutil.rmtree(self.destination)
        self.write(entries)
        result = self.extract()
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertFalse(self.destination.exists())

    def test_portable_executable(self):
        self.write([("bin/tool", stat.S_IFREG | 0o777)])
        result = self.extract()
        self.assertEqual(result.returncode, 0, result.stderr)
        target = self.destination / "bin/tool"
        self.assertEqual(target.read_bytes(), b"payload")
        if os.name != "nt":
            self.assertEqual(stat.S_IMODE(target.stat().st_mode), 0o700)

    def test_traversal_and_absolute_paths(self):
        for name in ("../outside", "/outside", "C:/outside", "a\\..\\outside",
                     "bin/CON", "bin/name:stream", "bin/trailing.", "bin//tool"):
            with self.subTest(name=name):
                self.assert_rejected([(name, stat.S_IFREG | 0o600)])

    def test_nonregular_objects(self):
        for mode in (stat.S_IFLNK, stat.S_IFIFO, stat.S_IFCHR, stat.S_IFBLK, stat.S_IFSOCK):
            with self.subTest(mode=mode):
                self.assert_rejected([("object", mode | 0o600)])

    def test_collisions_and_preflight(self):
        for names in (("A", "a"), ("file", "file/child"), ("Dir/one", "dir/two"),
                      ("valid", "../outside"), ("a", "a")):
            with self.subTest(names=names):
                self.assert_rejected([(name, stat.S_IFREG | 0o600) for name in names])

    def test_existing_destination_is_not_overwritten(self):
        self.destination.mkdir()
        existing = self.destination / "keep"
        existing.write_bytes(b"original")
        self.write([("keep", stat.S_IFREG | 0o600)])
        self.assertNotEqual(self.extract().returncode, 0)
        self.assertEqual(existing.read_bytes(), b"original")

    def test_existing_empty_destination_is_not_replaced(self):
        self.destination.mkdir()
        self.write([("file", stat.S_IFREG | 0o600)])
        result = self.extract()
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertTrue(self.destination.is_dir())
        self.assertEqual(list(self.destination.iterdir()), [])

    def test_destination_created_at_publish_boundary_is_not_removed(self):
        self.write([("file", stat.S_IFREG | 0o600)])
        original = extract_bundle.confined_path
        calls = 0

        def create_destination_after_final_confinement(root, candidate):
            nonlocal calls
            result = original(root, candidate)
            if Path(root) == self.root and Path(result) == self.destination:
                calls += 1
                if calls == 2:
                    self.destination.mkdir()
            return result

        with patch.object(extract_bundle, "confined_path",
                          side_effect=create_destination_after_final_confinement):
            with self.assertRaises((OSError, ValueError)):
                extract_bundle.extract(
                    self.archive,
                    self.destination,
                    source_root=self.root,
                    destination_root=self.root,
                )
        self.assertTrue(self.destination.is_dir())
        self.assertEqual(list(self.destination.iterdir()), [])

    def test_archive_outside_authority_refused(self):
        self.write([("file", stat.S_IFREG | 0o600)])
        with tempfile.TemporaryDirectory() as other:
            outside = Path(other) / "outside.zip"
            self.archive.rename(outside)
            self.archive = outside
            result = self.extract()
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertFalse(self.destination.exists())

    def test_destination_outside_authority_refused(self):
        self.write([("file", stat.S_IFREG | 0o600)])
        with tempfile.TemporaryDirectory() as other:
            self.destination = Path(other) / "recipient"
            result = self.extract()
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertFalse(self.destination.exists())

    def test_lexical_parent_component_refused(self):
        self.write([("file", stat.S_IFREG | 0o600)])
        (self.root / "sub").mkdir()
        self.destination = self.root / "sub" / ".." / "recipient"
        result = self.extract()
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertFalse(self.destination.exists())

    @unittest.skipUnless(hasattr(os, "symlink") and os.name != "nt", "POSIX symlink test")
    def test_linked_archive_parent_refused(self):
        self.write([("file", stat.S_IFREG | 0o600)])
        with tempfile.TemporaryDirectory() as other:
            self.archive.rename(Path(other) / "archive.zip")
            linked = self.root / "linked"
            linked.symlink_to(other, target_is_directory=True)
            self.archive = linked / "archive.zip"
            result = self.extract()
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertFalse(self.destination.exists())

    def test_unneeded_compression_method_refused(self):
        with zipfile.ZipFile(self.archive, "w", compression=zipfile.ZIP_LZMA) as bundle:
            bundle.writestr("file", b"payload")
        result = self.extract()
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertFalse(self.destination.exists())

    def test_forged_central_directory_count_refused(self):
        self.write([("one", stat.S_IFREG | 0o600), ("two", stat.S_IFREG | 0o600)])
        data = bytearray(self.archive.read_bytes())
        end = data.rfind(b"PK\x05\x06")
        struct.pack_into("<HH", data, end + 8, 1, 1)
        self.archive.write_bytes(data)
        result = self.extract()
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertFalse(self.destination.exists())

    def test_expected_digest_matches_snapshot(self):
        self.write([("file", stat.S_IFREG | 0o600)])
        digest = hashlib.sha256(self.archive.read_bytes()).hexdigest()
        command = [sys.executable, str(EXTRACT), str(self.archive), str(self.destination), "--sha256"]
        bad = subprocess.run(command + ["0" * 64], cwd=self.root, capture_output=True, text=True, timeout=30)
        self.assertNotEqual(bad.returncode, 0, bad.stdout)
        self.assertFalse(self.destination.exists())
        good = subprocess.run(command + [digest], cwd=self.root, capture_output=True, text=True, timeout=30)
        self.assertEqual(good.returncode, 0, good.stderr)
        self.assertEqual((self.destination / "file").read_bytes(), b"payload")

    @unittest.skipUnless(hasattr(os, "mkfifo"), "POSIX FIFO test")
    def test_fifo_archive_refused_without_waiting_for_writer(self):
        os.mkfifo(self.archive)
        result = subprocess.run(
            [sys.executable, str(EXTRACT), str(self.archive), str(self.destination)],
            cwd=self.root, capture_output=True, text=True, timeout=2,
        )
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertFalse(self.destination.exists())

    @unittest.skipUnless(hasattr(os, "symlink") and os.name != "nt", "POSIX symlink test")
    def test_symlink_archive_refused(self):
        self.write([("file", stat.S_IFREG | 0o600)])
        other = self.root / "real.zip"
        self.archive.rename(other)
        self.archive.symlink_to(other)
        result = self.extract()
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertFalse(self.destination.exists())

    def test_archive_replaced_between_lstat_and_open_is_refused(self):
        self.write([("file", stat.S_IFREG | 0o600)])
        replacement = self.root / "replacement.zip"
        replacement.write_bytes(b"different regular file")
        original_open = os.open
        replaced = False

        def replace_then_open(path, flags, *args, **kwargs):
            nonlocal replaced
            if Path(path) == self.archive and not replaced:
                replaced = True
                self.archive.unlink()
                replacement.rename(self.archive)
            return original_open(path, flags, *args, **kwargs)

        with patch.object(extract_bundle.os, "open", side_effect=replace_then_open):
            with self.assertRaisesRegex(ValueError, "archive changed"):
                extract_bundle.open_regular_archive(self.archive)
        self.assertTrue(replaced)
        self.assertEqual(self.archive.read_bytes(), b"different regular file")

    @unittest.skipUnless(hasattr(os, "symlink") and os.name != "nt", "POSIX symlink test")
    def test_symlink_destination_rejected(self):
        outside = self.root / "outside"
        outside.mkdir()
        self.destination.symlink_to(outside, target_is_directory=True)
        self.write([("file", stat.S_IFREG | 0o600)])
        self.assertNotEqual(self.extract().returncode, 0)
        self.assertEqual(list(outside.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
