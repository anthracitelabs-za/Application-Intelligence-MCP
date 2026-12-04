#!/usr/bin/env python3
"""Adversarial tests for verify-vendor.py.

A verification script that always passes is worse than none, because the green
check claims integrity it never established. These tests build a tiny vendor
tree and break it in each way the verifier claims to catch.
"""

from __future__ import annotations

import hashlib
import json
import os
import subprocess
import sys
import tempfile
import textwrap
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCRIPT = os.path.join(ROOT, "scripts", "ci", "verify-vendor.py")


def make_crate(vendor: str, name: str, version: str, body: str = "pub fn x() {}\n") -> str:
    directory = os.path.join(vendor, f"{name}-{version}")
    os.makedirs(directory, exist_ok=True)
    files = {"Cargo.toml": f'[package]\nname = "{name}"\nversion = "{version}"\n', "lib.rs": body}
    digests = {}
    for relative, text in files.items():
        with open(os.path.join(directory, relative), "w", encoding="utf-8") as handle:
            handle.write(text)
        digests[relative] = hashlib.sha256(text.encode()).hexdigest()
    record = {
        "files": digests,
        "package": hashlib.sha256(f"{name}{version}".encode()).hexdigest(),
    }
    with open(os.path.join(directory, ".cargo-checksum.json"), "w", encoding="utf-8") as handle:
        json.dump(record, handle)
    return record["package"]


class VerifyVendor(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = self.tmp.name
        self.vendor = os.path.join(self.root, "vendor")
        os.makedirs(self.vendor)
        self.digest = make_crate(self.vendor, "demo", "1.2.3")
        # The lockfile records the registry's checksum for the crate, as a real one
        # does. AUD-016/029 anchors verification here: the register's archive digest
        # must equal this value, so the fixture has to carry it.
        with open(os.path.join(self.root, "Cargo.lock"), "w", encoding="utf-8") as handle:
            handle.write(
                textwrap.dedent(
                    f"""\
                    version = 4

                    [[package]]
                    name = "demo"
                    version = "1.2.3"
                    source = "registry+https://github.com/rust-lang/crates.io-index"
                    checksum = "{self.digest}"
                    """
                )
            )
        self.write_register({"demo 1.2.3": self.entry()})

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def write_register(self, crates: dict[str, dict]) -> None:
        with open(os.path.join(self.root, "vendor.lock.json"), "w", encoding="utf-8") as handle:
            json.dump({"format": 1, "crates": crates}, handle)

    def entry(self, archive: str | None = None, content: str | None = None) -> dict:
        path = os.path.join(self.vendor, "demo-1.2.3")
        digest = hashlib.sha256()
        with open(os.path.join(path, ".cargo-checksum.json")) as handle:
            files = json.load(handle)["files"]
        for relative in sorted(files):
            digest.update(relative.encode())
            digest.update(b"\0")
            digest.update(files[relative].encode())
            digest.update(b"\n")
        return {
            "archive": self.digest if archive is None else archive,
            "content": digest.hexdigest() if content is None else content,
        }

    def run_verifier(self, *extra: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [sys.executable, SCRIPT, "--root", self.root, *extra],
            capture_output=True,
            text=True,
        )

    def test_a_matching_tree_passes(self) -> None:
        result = self.run_verifier("--strict")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_a_patched_crate_is_not_expected_in_vendor(self) -> None:
        # A crate patched onto a local path replaces the registry crate, so
        # Cargo.lock lists it without a source and vendor/ must not contain it.
        with open(os.path.join(self.root, "Cargo.toml"), "w", encoding="utf-8") as handle:
            handle.write('[package]\nname = "demo"\nversion = "0.1.0"\n\n')
            handle.write('[patch.crates-io]\nother = { path = "third_party/other" }\n')
        with open(os.path.join(self.root, "Cargo.lock"), "a", encoding="utf-8") as handle:
            handle.write('\n[[package]]\nname = "other"\nversion = "0.1.0"\n')
        result = self.run_verifier("--strict")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("patched onto local paths", result.stdout)

    def test_a_modified_file_is_caught(self) -> None:
        with open(os.path.join(self.vendor, "demo-1.2.3", "lib.rs"), "w") as handle:
            handle.write("pub fn evil() {}\n")
        result = self.run_verifier()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("does not match its recorded checksum", result.stderr)

    def test_a_missing_file_is_caught(self) -> None:
        os.remove(os.path.join(self.vendor, "demo-1.2.3", "lib.rs"))
        result = self.run_verifier()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("missing", result.stderr)

    def test_a_missing_manifest_is_caught(self) -> None:
        os.remove(os.path.join(self.vendor, "demo-1.2.3", ".cargo-checksum.json"))
        result = self.run_verifier()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("cannot be verified", result.stderr)

    def test_a_crate_missing_from_vendor_is_caught(self) -> None:
        with open(os.path.join(self.root, "Cargo.lock"), "a", encoding="utf-8") as handle:
            handle.write(
                '\n[[package]]\nname = "other"\nversion = "0.1.0"\n'
                'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
            )
        result = self.run_verifier()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not vendored", result.stderr)

    def test_a_substituted_crate_is_caught(self) -> None:
        os.rename(
            os.path.join(self.vendor, "demo-1.2.3"), os.path.join(self.vendor, "demo-9.9.9")
        )
        result = self.run_verifier()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("must match", result.stderr)

    def test_a_registry_swapped_archive_is_caught(self) -> None:
        # Same crate and version, different tarball digest: exactly what a
        # replaced archive looks like.
        self.write_register({"demo 1.2.3": self.entry(archive="0" * 64)})
        result = self.run_verifier("--strict")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not the one the register pins", result.stderr)

    def test_content_that_differs_from_the_register_is_caught(self) -> None:
        self.write_register({"demo 1.2.3": self.entry(content="0" * 64)})
        result = self.run_verifier("--strict")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("content digest", result.stderr)

    def test_an_unrecorded_archive_digest_is_reported(self) -> None:
        self.write_register({"demo 1.2.3": {"archive": None, "content": self.entry()["content"]}})
        result = self.run_verifier("--strict")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("no published-archive digest yet", result.stdout)

    def test_an_empty_register_is_refused(self) -> None:
        self.write_register({})
        result = self.run_verifier("--strict")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("records no crates", result.stderr)

    def test_an_unregistered_crate_is_caught(self) -> None:
        self.write_register({"something-else 1.0.0": self.entry()})
        result = self.run_verifier("--strict")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not in the reviewed register", result.stderr)

    def test_a_manifest_escaping_its_directory_is_caught(self) -> None:
        manifest = os.path.join(self.vendor, "demo-1.2.3", ".cargo-checksum.json")
        with open(manifest) as handle:
            record = json.load(handle)
        record["files"]["../../Cargo.lock"] = hashlib.sha256(b"x").hexdigest()
        with open(manifest, "w") as handle:
            json.dump(record, handle)
        result = self.run_verifier()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("escapes", result.stderr)

    def test_lock_checksum_must_match_the_registered_archive(self) -> None:
        """AUD-016/029: Cargo.lock records the registry's SHA-256 for every crate.

        That digest is the registry's own attestation of the published tarball, and
        therefore the root of trust the whole dependency chain hangs from. The
        verifier read the lockfile for names and versions only, so a vendored crate
        could differ from the published archive while every check still passed —
        the register and the vendor tree agreeing with each other, and both wrong.
        """
        # Everything agrees except the registry: Cargo.lock says the published
        # crate was a different tarball.
        with open(os.path.join(self.root, "Cargo.lock"), "w", encoding="utf-8") as handle:
            handle.write(
                textwrap.dedent(
                    """
                    version = 4

                    [[package]]
                    name = "demo"
                    version = "1.2.3"
                    source = "registry+https://github.com/rust-lang/crates.io-index"
                    checksum = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"
                    """
                )
            )
        result = self.run_verifier("--strict")
        self.assertNotEqual(result.returncode, 0, result.stderr)
        combined = result.stdout + result.stderr
        self.assertIn("Cargo.lock", combined)
        self.assertIn("checksum", combined.lower())

    def test_a_lockfile_without_checksums_is_refused(self) -> None:
        """A lockfile entry with no `checksum` is not a verified dependency.

        Cargo omits the field for path and git dependencies, which this verifier
        does not vendor at all. A registry crate without one means the lockfile
        cannot pin the archive, and accepting it would reintroduce exactly the gap
        the previous test describes.
        """
        # Strip the checksum line from the lockfile, leaving the entry otherwise
        # intact.
        lock_path = os.path.join(self.root, "Cargo.lock")
        with open(lock_path, encoding="utf-8") as handle:
            text = handle.read()
        with open(lock_path, "w", encoding="utf-8") as handle:
            handle.write(
                "\n".join(
                    line for line in text.splitlines() if not line.startswith("checksum")
                )
                + "\n"
            )
        result = self.run_verifier("--strict")
        self.assertNotEqual(result.returncode, 0, result.stderr)
        combined = result.stdout + result.stderr
        self.assertIn("checksum", combined.lower())


if __name__ == "__main__":
    unittest.main()
