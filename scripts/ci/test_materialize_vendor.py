"""Production vendor materialization must not overwrite checkout inputs."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[2]
MATERIALIZE = ROOT / "scripts/ci/materialize-vendor.py"


def sha(data):
    return hashlib.sha256(data).hexdigest()


class VendorMaterializationTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.archive = self.root / "archive.zip"
        self.package = "a" * 64
        self.lock = f'[[package]]\nname = "sample"\nversion = "1.0.0"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "{self.package}"\n'
        (self.root / "Cargo.lock").write_text(self.lock, encoding="utf-8")
        (self.root / "Cargo.toml").write_text('[package]\nname = "app"\nversion = "0.1.0"\n', encoding="utf-8")
        manifest = b'[package]\nname = "sample"\nversion = "1.0.0"\n'
        files = {"Cargo.toml": sha(manifest)}
        content = sha(f'Cargo.toml\0{files["Cargo.toml"]}\n'.encode())
        (self.root / "vendor.lock.json").write_text(json.dumps({"crates": {"sample 1.0.0": {"archive": self.package, "content": content}}}), encoding="utf-8")
        self.entries = {
            "vendor/sample-1.0.0/Cargo.toml": manifest,
            "vendor/sample-1.0.0/.cargo-checksum.json": json.dumps({"package": self.package, "files": files}).encode(),
        }

    def run_materialize(self, extra=None):
        with zipfile.ZipFile(self.archive, "w") as bundle:
            for path, data in (self.entries | (extra or {})).items():
                bundle.writestr(path, data)
        return subprocess.run([sys.executable, str(MATERIALIZE), str(self.archive), "--root", str(self.root)], cwd=self.root, capture_output=True, text=True, timeout=30)

    def assert_clean(self):
        self.assertEqual((self.root / "Cargo.lock").read_text(), self.lock)
        self.assertFalse((self.root / "vendor").exists())
        self.assertEqual(list(self.root.glob(".vendor-stage-*")), [])

    def test_valid_archive_published(self):
        result = self.run_materialize()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.root / "vendor/sample-1.0.0/Cargo.toml").read_bytes(), self.entries["vendor/sample-1.0.0/Cargo.toml"])
        self.assertEqual(list(self.root.glob(".vendor-stage-*")), [])

    def test_archive_cannot_replace_checkout_lock(self):
        result = self.run_materialize({"Cargo.lock": b"substitution"})
        self.assertNotEqual(result.returncode, 0)
        self.assert_clean()

    def test_corrupt_crate_never_published(self):
        result = self.run_materialize({"vendor/sample-1.0.0/Cargo.toml": b"tampered"})
        self.assertNotEqual(result.returncode, 0)
        self.assert_clean()

    def test_unlisted_file_never_published(self):
        result = self.run_materialize({"vendor/sample-1.0.0/build.rs": b"unreviewed"})
        self.assertNotEqual(result.returncode, 0)
        self.assert_clean()

    def test_missing_archive_pin_never_published(self):
        register = self.root / "vendor.lock.json"
        data = json.loads(register.read_text())
        data["crates"]["sample 1.0.0"]["archive"] = None
        register.write_text(json.dumps(data))
        result = self.run_materialize()
        self.assertNotEqual(result.returncode, 0)
        self.assert_clean()

    @unittest.skipUnless(hasattr(os, "symlink") and os.name != "nt", "POSIX symlink test")
    def test_symlink_archive_refused(self):
        actual = self.root / "actual.zip"
        with zipfile.ZipFile(actual, "w") as bundle:
            for path, data in self.entries.items():
                bundle.writestr(path, data)
        self.archive.symlink_to(actual)
        result = subprocess.run([sys.executable, str(MATERIALIZE), str(self.archive), "--root", str(self.root)], cwd=self.root, capture_output=True, text=True, timeout=30)
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assert_clean()

    def test_existing_vendor_not_replaced(self):
        (self.root / "vendor").mkdir()
        keep = self.root / "vendor/keep"
        keep.write_bytes(b"existing")
        result = self.run_materialize()
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(keep.read_bytes(), b"existing")


if __name__ == "__main__":
    unittest.main()
