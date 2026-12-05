"""Exercise the production checkout script with a real, local Git remote."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[2]


def sha(data):
    return hashlib.sha256(data).hexdigest()


class CheckoutVendor(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name) / "checkout"
        self.remote = Path(scratch.name) / "remote"
        self.root.mkdir()
        self.remote.mkdir()
        self.git(self.remote, "init", "-q")
        self.git(self.root, "init", "-q")
        self.git(self.root, "remote", "add", "origin", str(self.remote))
        for relative in ("scripts/ci/checkout-vendor.sh", "scripts/ci/materialize-vendor.py", "scripts/ci/verify-vendor.py", "acceptance/extract-bundle.py"):
            target = self.root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / relative, target)
        package = "a" * 64
        self.lock = f'[[package]]\nname = "sample"\nversion = "1.0.0"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "{package}"\n'
        (self.root / "Cargo.lock").write_text(self.lock, encoding="utf-8")
        (self.root / "Cargo.toml").write_text('[package]\nname = "app"\nversion = "0.1.0"\n', encoding="utf-8")
        self.digest = sha(self.lock.encode())
        self.ref = f"vendor-deps-{self.digest}"
        manifest = b'[package]\nname = "sample"\nversion = "1.0.0"\n'
        files = {"Cargo.toml": sha(manifest)}
        content = sha(f'Cargo.toml\0{files["Cargo.toml"]}\n'.encode())
        (self.root / "vendor.lock.json").write_text(json.dumps({"crates": {"sample 1.0.0": {"archive": package, "content": content}}}), encoding="utf-8")
        self.entries = {
            "vendor/sample-1.0.0/Cargo.toml": manifest,
            "vendor/sample-1.0.0/.cargo-checksum.json": json.dumps({"package": package, "files": files}).encode(),
        }

    def git(self, directory, *args):
        return subprocess.run(["git", "-C", str(directory), *args], check=True, capture_output=True, text=True, timeout=30)

    def publish(self, *, tag=True, digest=None, parts="1", extra=None):
        (self.remote / "cargo-lock.digest").write_text(self.digest if digest is None else digest)
        (self.remote / "vendor-deps.zip.parts").write_text(parts)
        with zipfile.ZipFile(self.remote / "vendor-deps.zip.part000", "w") as bundle:
            for name, data in (self.entries | (extra or {})).items():
                bundle.writestr(name, data)
        self.git(self.remote, "add", ".")
        self.git(self.remote, "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "-qm", "fixture")
        self.git(self.remote, "branch", "vendor-deps")
        if tag:
            self.git(self.remote, "tag", self.ref)

    def checkout(self):
        return subprocess.run(["bash", str(self.root / "scripts/ci/checkout-vendor.sh")], cwd=self.root, capture_output=True, text=True, timeout=30)

    def assert_refused(self):
        result = self.checkout()
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertFalse((self.root / "vendor").exists())
        self.assertEqual((self.root / "Cargo.lock").read_text(), self.lock)
        self.assertFalse((self.root / ".cargo/config.toml").exists())

    def test_exact_tag_materialized_and_reverified(self):
        self.publish()
        result = self.checkout()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((self.root / "vendor/sample-1.0.0/Cargo.toml").is_file())
        self.assertEqual(self.checkout().returncode, 0)
        (self.root / "vendor/sample-1.0.0/build.rs").write_text("unexpected")
        self.assertNotEqual(self.checkout().returncode, 0)

    def test_missing_tag_never_falls_back_to_branch(self):
        self.publish(tag=False)
        self.assert_refused()

    def test_tag_digest_mismatch_refused(self):
        self.publish(digest="0" * 64)
        self.assert_refused()

    def test_excessive_part_count_refused(self):
        self.publish(parts="33")
        self.assert_refused()

    def test_archive_cannot_overwrite_lockfile(self):
        self.publish(extra={"Cargo.lock": b"substituted"})
        self.assert_refused()


if __name__ == "__main__":
    unittest.main()
