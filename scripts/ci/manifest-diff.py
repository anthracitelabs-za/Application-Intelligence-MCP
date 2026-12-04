#!/usr/bin/env python3
"""Report which build outputs moved when the manifest was re-recorded.

    manifest-diff.py <before.json> <after.json>
"""
import json
import sys

BUILDS = ("mcp_binary", "reference_1_0_0", "reference_1_1_0")


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: manifest-diff.py <before.json> <after.json>", file=sys.stderr)
        return 2
    before = json.load(open(sys.argv[1], encoding="utf-8"))
    after = json.load(open(sys.argv[2], encoding="utf-8"))
    moved = [key for key in BUILDS
             if before["artifacts"][key]["sha256"] != after["artifacts"][key]["sha256"]]
    sources_moved = [key for key, entry in before["artifacts"].items()
                     if key not in BUILDS
                     and entry["sha256"] != after["artifacts"].get(key, {}).get("sha256")]
    print(f"::warning title=candidate::build outputs recorded from this host: "
          f"{', '.join(moved) if moved else 'none moved'}")
    for key in BUILDS:
        print(f"  {key:18} {before['artifacts'][key]['sha256'][:16]} -> "
              f"{after['artifacts'][key]['sha256'][:16]}")
    if sources_moved:
        print(f"::error title=candidate::source artifacts changed too: {sources_moved}. "
              f"Recording build outputs must not touch anything but the binaries.")
        return 1
    print(f"  manifest digest {after['digest'][:16]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
