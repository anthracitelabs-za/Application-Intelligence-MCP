"""Adversarial tests for the role-bundle recipient extraction command."""
import os
from pathlib import Path
import stat
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[2]
EXTRACT = ROOT / "acceptance" / "extract-bundle.py"


class RoleExtractionTest(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.root = Path(self.scratch.name)
        self.archive = self.root / "bundle.zip"
        self.destination = self.root / "recipient"
        self.destination.mkdir()

    def write(self, entries):
        with zipfile.ZipFile(self.archive, "w") as archive:
            for name, mode in entries:
                info = zipfile.ZipInfo(name)
                info.create_system = 3
                info.external_attr = mode << 16
                archive.writestr(info, b"payload" if not name.endswith("/") else b"")

    def extract(self):
        return subprocess.run([sys.executable, str(EXTRACT), str(self.archive),
                               str(self.destination)], capture_output=True, text=True,
                              timeout=30)

    def assert_rejected(self, entries):
        shutil.rmtree(self.destination)
        self.destination.mkdir()
        self.write(entries)
        result = self.extract()
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertEqual(list(self.destination.iterdir()), [])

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
        existing = self.destination / "keep"
        existing.write_bytes(b"original")
        self.write([("keep", stat.S_IFREG | 0o600)])
        self.assertNotEqual(self.extract().returncode, 0)
        self.assertEqual(existing.read_bytes(), b"original")

    @unittest.skipUnless(hasattr(os, "mkfifo"), "POSIX FIFO test")
    def test_fifo_archive_refused_without_waiting_for_writer(self):
        os.mkfifo(self.archive)
        result = subprocess.run(
            [sys.executable, str(EXTRACT), str(self.archive), str(self.destination)],
            capture_output=True, text=True, timeout=2,
        )
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertEqual(list(self.destination.iterdir()), [])

    @unittest.skipUnless(hasattr(os, "symlink") and os.name != "nt", "POSIX symlink test")
    def test_symlink_archive_refused(self):
        self.write([("file", stat.S_IFREG | 0o600)])
        other = self.root / "real.zip"
        self.archive.rename(other)
        self.archive.symlink_to(other)
        result = self.extract()
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertEqual(list(self.destination.iterdir()), [])

    @unittest.skipUnless(hasattr(os, "symlink") and os.name != "nt", "POSIX symlink test")
    def test_symlink_destination_rejected(self):
        self.destination.rmdir()
        outside = self.root / "outside"
        outside.mkdir()
        self.destination.symlink_to(outside, target_is_directory=True)
        self.write([("file", stat.S_IFREG | 0o600)])
        self.assertNotEqual(self.extract().returncode, 0)
        self.assertEqual(list(outside.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
