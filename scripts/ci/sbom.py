#!/usr/bin/env python3
"""Produce a CycloneDX SBOM from Cargo.lock and the vendored manifests.

A release without a bill of materials cannot be audited after the fact: the
question "which version of which crate is in this binary" has no answer once the
lockfile is gone. This generates one from the lockfile — the authoritative
resolution — and records each crate's registry checksum, which is the same anchor
verify-vendor.py checks (AUD-016/029).

CycloneDX is used rather than an invented format because §13 asks for established
specifications, and CycloneDX is what tooling already reads.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
import tomllib


def read_lock(root: str) -> tuple[dict, list[dict]]:
    with open(os.path.join(root, "Cargo.lock"), "rb") as handle:
        lock = tomllib.load(handle)
    metadata = lock.get("metadata", {}) or {}
    return metadata, lock.get("package", [])


def component(package: dict) -> dict:
    name = package["name"]
    version = package["version"]
    source = package.get("source", "")
    checksum = package.get("checksum", "")
    properties = [{"name": "ai-mcp:source", "value": source or "path"}]
    if checksum:
        properties.append({"name": "ai-mcp:checksum", "value": checksum})
    return {
        "type": "library",
        "name": name,
        "version": version,
        "bom-ref": f"pkg:cargo/{name}@{version}",
        "properties": properties,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=".")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    metadata, packages = read_lock(args.root)
    if not packages:
        print("Cargo.lock lists no packages", file=sys.stderr)
        return 1

    components = [component(package) for package in sorted(packages, key=lambda p: (p["name"], p["version"]))]
    with open(os.path.join(args.root, "Cargo.lock"), "rb") as handle:
        lock_digest = hashlib.sha256(handle.read()).hexdigest()

    bom = {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {
            "tools": [{"vendor": "Application Intelligence MCP", "name": "sbom.py"}],
            "component": {
                "type": "application",
                "name": "application-intelligence-mcp",
                "version": metadata.get("cargo", {}).get("version", "unknown"),
            },
            "properties": [{"name": "ai-mcp:cargo-lock-sha256", "value": lock_digest}],
        },
        "components": components,
    }
    with open(args.out, "w", encoding="utf-8") as handle:
        json.dump(bom, handle, indent=2, sort_keys=True)
        handle.write("\n")
    print(f"SBOM written to {args.out}: {len(components)} components, lock digest {lock_digest[:12]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
