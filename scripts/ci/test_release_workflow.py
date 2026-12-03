#!/usr/bin/env python3
"""Tests for the release workflow's claims (AUD-028).

A release pipeline that reports success without producing a verifiable artefact is
worse than one that fails, because the green check is read as assurance. These tests
read `.github/workflows/ci.yml` and check the properties the workflow claims, which
is the only way to check them without cutting a real tag.
"""

from __future__ import annotations

import os
import re
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
WORKFLOW = os.path.join(ROOT, ".github", "workflows", "ci.yml")


def read_workflow() -> str:
    with open(WORKFLOW, encoding="utf-8") as handle:
        return handle.read()


def release_job(text: str) -> str:
    """The release job's text, from `release:` to the next top-level job."""
    start = text.index("\n  release:")
    rest = text[start + len("\n  release:") :]
    match = re.search(r"\n  [a-z][a-z0-9_-]*:\n", rest)
    return rest[: match.start()] if match else rest


class ReleaseWorkflow(unittest.TestCase):
    def setUp(self) -> None:
        self.text = read_workflow()
        self.release = release_job(self.text)

    def test_each_target_builds_on_its_own_runner(self) -> None:
        """A macOS or Windows binary cannot be produced on ubuntu-latest.

        The matrix declared per-target `os:` entries but the job pinned
        `runs-on: ubuntu-latest`, so the macOS and Windows rows ran on Linux and
        could never have produced the artefacts they claim. The per-target `os:`
        value has to be what selects the runner.
        """
        self.assertNotIn(
            "runs-on: ubuntu-latest",
            self.release,
            "the release job ignores its per-target `os:` and always runs on Ubuntu",
        )
        self.assertIn(
            "runs-on: ${{ matrix.os }}",
            self.release,
            "the release job must run on the runner its matrix row names",
        )

    def test_release_builds_are_locked(self) -> None:
        """A release must not resolve dependencies the earlier jobs did not see."""
        self.assertRegex(
            self.release,
            r"cargo build --release[^\n]*--locked",
            "the release build must pass --locked so Cargo.lock is authoritative",
        )

    def test_release_verifies_the_vendor_tree(self) -> None:
        """A release must build from the reviewed dependency set, not the registry."""
        self.assertIn(
            "verify-vendor.py",
            self.release,
            "the release job must verify the vendored tree before building",
        )

    def test_signing_is_not_a_placeholder(self) -> None:
        """A step that echoes an intention is not a signature.

        The previous step printed "Signing is enabled once COSIGN_PRIVATE_KEY is
        configured" and exited 0, so every release reported a successful signing
        step while producing no signature. Absent signing must fail the release, not
        narrate it.
        """
        for line in self.release.splitlines():
            stripped = line.strip()
            if stripped.startswith("run: echo") and (
                "sign" in stripped.lower() or "attest" in stripped.lower()
            ):
                self.fail(f"a signing/attestation step is a placeholder: {stripped}")
        has_signature = re.search(
            r"(cosign sign|cosign attest|gpg --detach-sign|slsa-verifier|actions/attest)",
            self.release,
        )
        self.assertIsNotNone(has_signature, "the release produces no signature or attestation")

    def test_signing_fails_closed_without_a_key(self) -> None:
        """No key means no release, not an unsigned release reported as signed."""
        self.assertRegex(
            self.release,
            r"COSIGN_PRIVATE_KEY[^\n]*\n[^\n]*(exit 1|::error::)",
            "an unset signing key must fail the release",
        )

    def test_a_sbom_is_produced(self) -> None:
        """A release without a bill of materials cannot be audited later."""
        # Any established producer is acceptable as long as the output is a real
        # SBOM file the pipeline keeps.
        self.assertRegex(
            self.release,
            r"(sbom|cyclonedx|cargo-cyclonedx|syft|cdxgen)",
            "the release must produce an SBOM",
        )
        self.assertRegex(
            self.release,
            r"\.cdx\.json|bom\.json|sbom\.json",
            "the SBOM must be a file, not an intention",
        )

    def test_every_platform_publishes_its_artefact(self) -> None:
        """Windows packages a .zip; uploading only *.tar.gz dropped it."""
        self.assertRegex(
            self.release,
            r"dist/\*\.tar\.gz[^\n]*dist/\*\.zip|dist/\*\.tar\.gz\n?[^\n]*\.zip",
            "the upload must include the Windows archive",
        )


if __name__ == "__main__":
    unittest.main()


class VendorArchiveAddressing(unittest.TestCase):
    """AUD-016: the vendor archive must be addressed by content, not by branch tip.

    `vendor-deps` is a mutable branch. Fetching `origin vendor-deps` resolves to
    whatever was published last, so the only thing binding a build to the dependency
    set it reviewed is the cargo-lock.digest comparison — the *ref itself* carries no
    guarantee. Publishing `vendor-deps-<digest>` and fetching that makes the
    addressed set the reviewed set, with the digest check as a second line of
    defence rather than the only one.
    """

    def setUp(self) -> None:
        path = os.path.join(ROOT, ".github", "actions", "checkout-vendor", "action.yml")
        with open(path, encoding="utf-8") as handle:
            self.action = handle.read()

    def test_the_archive_is_fetched_by_digest_tag(self) -> None:
        self.assertRegex(
            self.action,
            r"git fetch[^\n]*origin[^\n]*vendor-deps-|refs/tags/vendor-deps-",
            "the action fetches the mutable branch tip instead of a digest-addressed tag",
        )
        # A bare `git fetch origin vendor-deps` follows whatever the branch points
        # at now; the ref must name a digest.
        self.assertNotIn(
            "git fetch -q origin vendor-deps\n",
            self.action,
            "a bare `git fetch origin vendor-deps` resolves a mutable ref",
        )

    def test_the_digest_check_remains(self) -> None:
        """Content addressing and the digest check are independent; keep both."""
        self.assertIn("cargo-lock.digest", self.action)
        self.assertIn("expected", self.action)


class VendorPublisherTagging(unittest.TestCase):
    """A published digest tag must be created once and never rewritten.

    The first version of this check asked `/git/ref/refs/tags/vendor-deps-…`, which
    returns 404 for a tag that exists — so it concluded the tag was missing and tried
    to create it again, and the vendor job failed. The REST path takes the short form.
    """

    def setUp(self) -> None:
        path = os.path.join(ROOT, "scripts", "ci", "publish-vendor.py")
        with open(path, encoding="utf-8") as handle:
            self.publisher = handle.read()

    def test_the_ref_lookup_uses_the_short_form(self) -> None:
        self.assertNotIn(
            'api("GET", f"/git/ref/{ref}"',
            self.publisher,
            "a fully-qualified ref in the path 404s for a tag that exists",
        )
        self.assertRegex(
            self.publisher,
            r'api\("GET",\s*f"/git/ref/tags/vendor-deps-',
            "the existence check must use /git/ref/tags/<name>",
        )

    def test_the_tag_is_never_moved(self) -> None:
        """A digest tag names a dependency set, not a commit.

        The vendor job republishes on every push, producing a new commit with
        identical content, so the tag normally points at an older commit. Refusing
        that was this file's second bug: it failed the vendor job on every run. The
        tag must be left where it is, and what gets checked is that it points at an
        object that actually contains the published archive.
        """
        self.assertNotIn(
            'existing["object"]["sha"] != commit',
            self.publisher,
            "comparing commit identity fails a legitimate republish",
        )
        self.assertIn("cargo-lock.digest", self.publisher)
        self.assertIn('"/git/trees/', self.publisher)
        self.assertIn("SystemExit", self.publisher)

    def test_the_tag_is_created_on_publish(self) -> None:
        self.assertRegex(
            self.publisher,
            r"publish_tag\(commit,\s*lock_digest\)",
            "publishing must create the digest tag, or builds cannot fetch it",
        )

    def test_a_missing_archive_fails_rather_than_falling_back(self) -> None:
        path = os.path.join(ROOT, ".github", "actions", "checkout-vendor", "action.yml")
        with open(path, encoding="utf-8") as handle:
            action = handle.read()
        self.assertIn("no vendor archive is published for Cargo.lock", action)
        self.assertNotIn("git fetch -q origin vendor-deps\n", action)
