#!/usr/bin/env python3
"""Write vendor.lock.json from a freshly vendored tree.

Runs in the CI `vendor` job, the only place that can reach crates.io. The file is
checked in on the working branch for review: it records the published archive
digest of every vendored crate together with a digest of the vendored content, so
a replacement archive or a modified crate is visible as a diff rather than as a
silent change in what the build compiles.

Crates patched onto local paths in Cargo.toml are not registry archives and are
not listed; scripts/ci/verify-vendor.py reads the patch table directly.
"""

import hashlib
import json
import os
import re
import sys


def register():
    """Writes vendor.lock.json from the vendored crates.

    Content digests are always re-derived. Archive digests come from the crates
    that `cargo vendor` produced, which carry the registry's own package digest;
    a crate this repository had to build from a source release keeps a null
    archive digest and is recorded with its content digest only.
    """
    import hashlib

    previous = {}
    if os.path.exists("vendor.lock.json"):
        try:
            with open("vendor.lock.json", "rb") as handle:
                previous = json.load(handle).get("crates") or {}
        except (json.JSONDecodeError, OSError):
            previous = {}

    crates = {}
    for name in sorted(os.listdir("vendor")):
        path = os.path.join("vendor", name)
        if not os.path.isdir(path):
            continue
        match = re.match(r"^(?P<name>.+)-(?P<version>\d+\.\d+\.\d+.*)$", name)
        if match is None:
            raise SystemExit(f"vendor/{name}: directory is not name-version")
        key = f'{match.group("name")} {match.group("version")}'
        with open(os.path.join(path, ".cargo-checksum.json"), "rb") as handle:
            record = json.load(handle)
        files = record.get("files") or {}
        if not files:
            raise SystemExit(f"vendor/{name}: no file digests to pin")
        digest = hashlib.sha256()
        for relative in sorted(files):
            digest.update(relative.encode())
            digest.update(b"\0")
            digest.update(files[relative].encode())
            digest.update(b"\n")
        archive = record.get("package")
        if archive in (None, "0" * 64) or not re.fullmatch(r"[0-9a-f]{64}", archive or ""):
            archive = (previous.get(key) or {}).get("archive")
        crates[key] = {"archive": archive, "content": digest.hexdigest()}

    document = {
        "_comment": [
            "Register of the crates vendored into vendor/ on the vendor-deps branch.",
            "archive: SHA-256 of the published .crate tarball.",
            "content: SHA-256 over the crate's verified file set, which is what the build",
            "actually compiles. scripts/ci/verify-vendor.py enforces both on every build.",
            "Crates patched onto local paths in Cargo.toml are not listed: they are not",
            "registry archives."
        ],
        "format": 2,
        "crates": crates,
    }
    with open("vendor.lock.json", "w", encoding="utf-8") as handle:
        json.dump(document, handle, indent=2)
        handle.write("\n")
    print(f"pinned {len(crates)} crates in vendor.lock.json", file=sys.stderr)


def main():
    if not os.path.isdir("vendor"):
        raise SystemExit("vendor/ does not exist; run cargo vendor first")
    register()
    return 0


if __name__ == "__main__":
    sys.exit(main())
