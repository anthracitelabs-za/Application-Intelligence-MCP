#!/usr/bin/env python3
"""Verify vendored crates against Cargo.lock and the reviewed digest register.

Three independent things are checked, and any of them failing is fatal:

1. Completeness — every registry crate Cargo.lock requires has a directory in
   vendor/. A missing crate means the build would silently fall back to
   something other than the reviewed set.
2. Identity — the name and version in each vendored Cargo.toml match the
   directory name and appear in Cargo.lock, so a crate cannot be substituted
   under a familiar directory name.
3. Integrity — every file listed in the crate's .cargo-checksum.json is present
   and hashes to the recorded value. Cargo verifies this when vendoring; doing it
   again on every build means a tampered or partially-extracted vendor tree is
   caught even if it was produced elsewhere.

With --strict the register in vendor.lock.json is enforced as well: every crate
must be recorded there with a content digest, and a crate whose content digest
differs from the reviewed one fails, as does a crate the register does not
mention. That flag belongs on the build jobs, not on the job that introduces new
dependencies.

Strict verification refuses missing registry archive digests and any unlisted
crate files. The reviewed register must be independent of the input archive.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import stat
import sys
import tomllib


def fail(message: str) -> "NoReturn":  # type: ignore[name-defined]
    print(f"::error::{message}")
    print(message, file=sys.stderr)
    raise SystemExit(1)


def patched_packages(root: str) -> set[str]:
    """Names patched onto local paths in Cargo.toml.

    A `[patch.crates-io]` entry replaces the registry crate with a path
    dependency, so that crate is legitimately absent from vendor/ and has no
    registry archive to pin.
    """
    manifest_path = os.path.join(root, "Cargo.toml")
    if not os.path.exists(manifest_path):
        return set()
    with open(manifest_path, "rb") as handle:
        manifest = tomllib.load(handle)
    patch = manifest.get("patch", {}).get("crates-io", {})
    return set(patch)


def lock_packages(root: str) -> dict[str, str]:
    """Registry crates Cargo.lock requires, mapped to their registry checksum.

    The value is the `checksum` Cargo.lock records, not the source URL. That digest
    is the registry's attestation of the published tarball and the root of trust for
    everything below it (AUD-016/029); reading the lockfile for names alone left the
    anchor unverified, so the register and the vendor tree could agree with each
    other while both disagreed with what the registry actually published.

    An empty string means the entry carries no checksum, which is refused by the
    caller rather than treated as "no constraint".
    """
    with open(os.path.join(root, "Cargo.lock"), "rb") as handle:
        lock = tomllib.load(handle)
    packages: dict[str, str] = {}
    for package in lock.get("package", []):
        source = package.get("source", "")
        if not source.startswith("registry+"):
            continue
        checksum = package.get("checksum", "")
        packages[f"{package['name']} {package['version']}"] = str(checksum).strip()
    return packages


def crate_manifest(path: str) -> tuple[str, str]:
    with open(os.path.join(path, "Cargo.toml"), "rb") as handle:
        manifest = tomllib.load(handle)
    package = manifest.get("package") or {}
    name, version = package.get("name"), package.get("version")
    if not name or not version:
        fail(f"{path}: Cargo.toml has no package name/version")
    return name, version


def content_digest(path: str) -> str:
    """A digest of the crate's verified file set, in a stable order.

    This pins the vendored content — the thing the build actually compiles —
    independently of how the directory was produced.
    """
    with open(os.path.join(path, ".cargo-checksum.json"), "rb") as handle:
        files = json.load(handle).get("files") or {}
    digest = hashlib.sha256()
    for relative in sorted(files):
        digest.update(relative.encode())
        digest.update(b"\0")
        digest.update(files[relative].encode())
        digest.update(b"\n")
    return digest.hexdigest()


def verify_files(path: str) -> int:
    checksum_path = os.path.join(path, ".cargo-checksum.json")
    if not os.path.exists(checksum_path):
        fail(f"{path}: no .cargo-checksum.json, so its contents cannot be verified")
    with open(checksum_path, "rb") as handle:
        record = json.load(handle)
    files = record.get("files") or {}
    if not files:
        fail(f"{path}: .cargo-checksum.json lists no files")
    verified = 0
    actual = set()
    for base, dirs, names in os.walk(path, followlinks=False, onerror=lambda error: fail(str(error))):
        for name in dirs + names:
            candidate = os.path.join(base, name)
            metadata = os.lstat(candidate)
            if (stat.S_ISLNK(metadata.st_mode) or getattr(metadata, "st_file_attributes", 0) & 0x400
                    or not (stat.S_ISREG(metadata.st_mode) or stat.S_ISDIR(metadata.st_mode))):
                fail(f"{candidate}: non-regular or linked dependency entry")
            if name in names:
                actual.add(os.path.relpath(candidate, path).replace(os.sep, "/"))
    for relative, expected in files.items():
        candidate = os.path.normpath(os.path.join(path, relative))
        if os.path.isabs(relative) or not candidate.startswith(os.path.normpath(path) + os.sep):
            fail(f"{path}: checksum manifest escapes the crate directory: {relative}")
        if not os.path.isfile(candidate):
            fail(f"{path}: {relative} is listed in the checksum manifest but missing")
        digest = hashlib.sha256()
        with open(candidate, "rb") as handle:
            for chunk in iter(lambda: handle.read(1 << 20), b""):
                digest.update(chunk)
        if digest.hexdigest() != expected:
            fail(f"{path}: {relative} does not match its recorded checksum")
        verified += 1
    extra = actual - set(files) - {".cargo-checksum.json"}
    if extra:
        fail(f"{path}: unlisted dependency files: {sorted(extra)[:5]}")
    return verified


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--strict", action="store_true", help="enforce vendor.lock.json")
    parser.add_argument("--root", default=".")
    args = parser.parse_args()
    root = args.root

    vendor = os.path.join(root, "vendor")
    if not os.path.isdir(vendor):
        fail("vendor/ is missing; run the vendoring job or scripts/ci/checkout-vendor.sh")

    locked = lock_packages(root)
    if not locked:
        fail("Cargo.lock lists no registry packages")

    patched = patched_packages(root)
    directories = sorted(os.listdir(vendor))
    for name in directories:
        metadata = os.lstat(os.path.join(vendor, name))
        if not stat.S_ISDIR(metadata.st_mode) or getattr(metadata, "st_file_attributes", 0) & 0x400:
            fail(f"vendor/{name}: expected a plain crate directory")
    if not directories:
        fail("vendor/ is empty")

    seen: set[str] = set()
    total_files = 0
    for directory in directories:
        path = os.path.join(vendor, directory)
        name, version = crate_manifest(path)
        key = f"{name} {version}"
        expected_directory = f"{name}-{version}"
        if directory != expected_directory:
            fail(f"vendor/{directory} contains {key}; the directory name must match")
        if key not in locked:
            fail(f"vendor/{directory} is not required by Cargo.lock")
        if key in seen:
            fail(f"vendor/ contains {key} twice")
        seen.add(key)
        total_files += verify_files(path)

    missing = sorted(key for key in set(locked) - seen if key.split(" ")[0] not in patched)
    if missing:
        fail("Cargo.lock requires crates that are not vendored: " + ", ".join(missing))

    # Every registry crate must be pinned by a checksum in Cargo.lock. Without one
    # there is nothing to compare the register against, and "no checksum recorded"
    # is not a weaker constraint — it is no constraint.
    unpinned = sorted(key for key, checksum in locked.items() if not checksum)
    if unpinned:
        fail(
            "Cargo.lock records no checksum for these registry crates, so their "
            "published archives cannot be verified: " + ", ".join(unpinned)
        )

    if args.strict:
        register_path = os.path.join(root, "vendor.lock.json")
        if not os.path.exists(register_path):
            fail("vendor.lock.json is missing; the vendored archives are unpinned")
        with open(register_path, "rb") as handle:
            register = json.load(handle)
        recorded = register.get("crates") or {}
        if not recorded:
            fail("vendor.lock.json records no crates")
        for directory in directories:
            path = os.path.join(vendor, directory)
            key = " ".join(crate_manifest(path))
            if key not in recorded:
                fail(f"{key} is vendored but not in the reviewed register")
            entry = recorded[key]
            archive = entry.get("archive") if isinstance(entry, dict) else entry
            content = entry.get("content") if isinstance(entry, dict) else None
            if archive is None:
                fail(f"{key}: no published-archive digest yet; strict verification requires it")
            if archive != json.load(
                open(os.path.join(path, ".cargo-checksum.json"), "rb")
            ).get("package"):
                fail(f"{key}: the vendored archive is not the one the register pins")
            # The register's archive digest is only meaningful if it is the digest
            # of the tarball the registry published, and Cargo.lock is where the
            # registry's own answer is recorded. Comparing the two closes the loop
            # from the lockfile through the reviewed register to the vendored files
            # (AUD-016/029).
            if archive is not None and archive != locked.get(key):
                fail(
                    f"{key}: Cargo.lock records checksum {locked.get(key) or '(none)'} "
                    f"but the register pins archive {archive}; the vendored crate is "
                    "not the archive the lockfile resolves to"
                )
            if content is None:
                fail(f"{key} has no content digest in the reviewed register")
            if content != content_digest(path):
                fail(f"{key}: vendored content differs from the reviewed content digest")
        unknown = sorted(
            key
            for key in set(recorded) - directories_keys(directories, vendor)
            if key.split(" ")[0] not in patched
        )
        if unknown:
            fail("vendor.lock.json pins crates that are not vendored: " + ", ".join(unknown))
        if patched:
            print("patched onto local paths (not vendored): " + ", ".join(sorted(patched)))

    print(
        f"vendor verified: {len(seen)} crates, {total_files} files, "
        f"all required by Cargo.lock"
        + (", all archives match the reviewed register" if args.strict else "")
    )


def directories_keys(directories: list[str], vendor: str) -> set[str]:
    return {" ".join(crate_manifest(os.path.join(vendor, directory))) for directory in directories}


if __name__ == "__main__":
    main()
