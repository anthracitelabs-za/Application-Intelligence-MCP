#!/usr/bin/env python3
"""Compare rebuilt artifacts with the frozen candidate and print one table.

A separate script rather than an inline heredoc: this repo has already lost a whole CI run
to a heredoc inside a YAML block scalar, and the failure mode is a workflow that does not
parse, which produces no job and no useful error.

    compare-artifacts.py [manifest.json]

Exits 0 when everything matches, 1 when it does not — so a caller can treat "does this
machine reproduce the candidate" as a question with an answer, not a printout to read.
"""
import hashlib
import json
import os
import sys

MANIFEST = sys.argv[1] if len(sys.argv) > 1 else "acceptance/manifest.json"
PAIRS = (
    ("mcp_binary", "target/release/application-intelligence-mcp"),
    ("reference_1_0_0", "benchmark/level1/reference/target/release/ledgerctl"),
    ("reference_1_1_0", "benchmark/level1/versions/1.1.0/target/release/ledgerctl"),
)


def digest(path):
    with open(path, "rb") as handle:
        return hashlib.sha256(handle.read()).hexdigest()


def main():
    manifest = json.load(open(MANIFEST, encoding="utf-8"))
    print(f"candidate {manifest['candidate']['commit'][:12]}  "
          f"manifest {manifest['digest'][:12]}")
    print(f"{'artifact':18} {'built':34} {'frozen':34} match")
    mismatched = []
    for key, path in PAIRS:
        frozen = manifest["artifacts"][key]["sha256"]
        built = digest(path) if os.path.exists(path) else "MISSING"
        match = built == frozen
        if not match:
            mismatched.append(key)
        print(f"{key:18} {built:34} {frozen:34} {'yes' if match else 'NO'}")
    if mismatched:
        print(f"\n{len(mismatched)} of {len(PAIRS)} artifacts do not reproduce", file=sys.stderr)
        return 1
    print("\nevery artifact reproduces the frozen candidate exactly")
    return 0


if __name__ == "__main__":
    sys.exit(main())
