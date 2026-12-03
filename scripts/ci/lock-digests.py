#!/usr/bin/env python3
"""Fill in Cargo.lock checksums for crates this repository builds from source.

Six crates cannot come from their published archives here — `rusqlite` 0.41.1 and
its dependency tree were cut from upstream source releases to ship SQLite 3.54.0
(RUSTSEC-2026-0459). Resolving them offline left a zero checksum in Cargo.lock,
which is a false statement about their content and makes `cargo fetch` abort with
"checksum changed between lock files" once the registry is reachable.

This reads the real SHA-256 from the registry sparse index
(https://index.crates.io) and writes it into Cargo.lock. It only fills checksums
that are currently absent or zero; it never changes an existing non-zero checksum,
so it cannot silently re-pin a normal dependency. Use --check to fail instead of
writing, which is what a build job wants: a zero checksum means the lockfile is
wrong and the vendoring job has not fixed it yet.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import urllib.request

ZERO = "0" * 64


def index_path(name: str) -> str:
    lowered = name.lower()
    if len(lowered) == 1:
        return f"1/{lowered}"
    if len(lowered) == 2:
        return f"2/{lowered}"
    if len(lowered) == 3:
        return f"3/{lowered[0]}/{lowered}"
    return f"{lowered[:2]}/{lowered[2:4]}/{lowered}"


def registry_checksum(name: str, version: str, timeout: float = 30.0) -> str:
    url = f"https://index.crates.io/{index_path(name)}"
    request = urllib.request.Request(url, headers={"User-Agent": "application-intelligence-ci"})
    with urllib.request.urlopen(request, timeout=timeout) as response:
        for line in response.read().decode().splitlines():
            if not line.strip():
                continue
            entry = json.loads(line)
            if entry.get("vers") == version:
                checksum = entry.get("cksum")
                if not checksum or not re.fullmatch(r"[0-9a-f]{64}", checksum):
                    raise SystemExit(f"{name} {version}: registry has no usable checksum")
                return checksum
    raise SystemExit(f"{name} {version}: not found in the registry index")


def zero_checksummed_packages(lock_text: str) -> list[tuple[str, str]]:
    packages = []
    for block in lock_text.split("[[package]]"):
        name = re.search(r'^name = "(.+)"$', block, re.M)
        version = re.search(r'^version = "(.+)"$', block, re.M)
        checksum = re.search(r'^checksum = "(.+)"$', block, re.M)
        if not (name and version and checksum):
            continue
        if checksum.group(1) == ZERO:
            packages.append((name.group(1), version.group(1)))
    return packages


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="fail if any checksum is a placeholder")
    parser.add_argument("--from-registry", action="store_true", help="fill placeholders from the registry")
    parser.add_argument("--lock", default="Cargo.lock")
    args = parser.parse_args()

    text = open(args.lock, encoding="utf-8").read()
    pending = zero_checksummed_packages(text)
    if not pending:
        print("Cargo.lock: no placeholder checksums")
        return
    names = ", ".join(f"{n} {v}" for n, v in pending)
    if args.check:
        print(f"::error::Cargo.lock has placeholder checksums for {names}")
        raise SystemExit(1)
    if not args.from_registry:
        raise SystemExit(f"placeholder checksums for {names}; pass --from-registry or --check")
    for name, version in pending:
        checksum = registry_checksum(name, version)
        pattern = re.compile(
            r'(name = "' + re.escape(name) + r'"\nversion = "' + re.escape(version) + r'"\n'
            r'(?:source = "[^"]*"\n)?)checksum = "' + ZERO + r'"'
        )
        text, count = pattern.subn(rf'\1checksum = "{checksum}"', text)
        if count != 1:
            raise SystemExit(f"{name} {version}: expected exactly one placeholder, replaced {count}")
        print(f"{name} {version}: {checksum}")
    with open(args.lock, "w", encoding="utf-8") as handle:
        handle.write(text)


if __name__ == "__main__":
    sys.exit(main())
