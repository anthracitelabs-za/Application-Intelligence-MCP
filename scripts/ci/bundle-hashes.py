#!/usr/bin/env python3
"""Print each bundle's SHA-256 as an annotation.

The hashes are in distribution.json inside the uploaded artifact, but an artifact download
is one more step than a reader needs, and on a run whose artifacts are not retained the
hash becomes unavailable while the run page survives. Printing them costs nothing.

    bundle-hashes.py <distribution.json>
"""
import json
import sys


def main() -> int:
    with open(sys.argv[1], encoding="utf-8") as handle:
        report = json.load(handle)
    # distribution.py records these flat: {"archive": "x.zip", "sha256": ..., "bytes": ...}
    # The first version of this script read `archive` as an object and silently produced no
    # output at all, which is worse than failing.
    for name, info in (report.get("bundles") or {}).items():
        digest = info.get("sha256")
        archive = info.get("archive") or name
        if digest:
            print(f"::notice title={archive}::{digest}  ({info.get('bytes', 0):,} bytes)")
        else:
            print(f"::warning title={name}::no archive digest recorded")
    return 0


if __name__ == "__main__":
    sys.exit(main())
