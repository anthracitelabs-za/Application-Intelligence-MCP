#!/usr/bin/env python3
"""Print this machine's build toolchain and artifact digests beside the frozen ones.

A bundle is only comparable with the frozen candidate when the binaries are byte-identical
to the ones the manifest records. Whether they are is a fact about the machine, so it is
measured and printed rather than assumed — and the manifest is right there to compare
against, so a mismatch is visible in one place instead of reconstructed from an annotation.
"""

from __future__ import annotations

import json
import os
import platform
import subprocess
import sys

ARTIFACTS = (
    ("mcp_binary", "target/release/application-intelligence-mcp"),
    ("reference_1_0_0", "benchmark/level1/reference/target/release/ledgerctl"),
    ("reference_1_1_0", "benchmark/level1/versions/1.1.0/target/release/ledgerctl"),
)


def digest(path: str) -> str:
    import hashlib
    h = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def run(*args: str) -> str:
    try:
        return subprocess.run(args, capture_output=True, text=True,
                              timeout=60).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return "unavailable"


def main() -> int:
    if not os.path.exists("acceptance/manifest.json"):
        print("run from the repository root", file=sys.stderr)
        return 2
    frozen = json.load(open("acceptance/manifest.json", encoding="utf-8"))["artifacts"]

    print(f"runner:  {platform.platform()}")
    print(f"rustc:   {run('rustc', '--version')}")
    print(f"cargo:   {run('cargo', '--version')}")
    print(f"host:    {run('rustc', '-vV')}")
    print()
    print(f"{'artifact':22} {'on this runner':18} {'frozen':18} match")
    mismatched = 0
    for key, relative in ARTIFACTS:
        if not os.path.exists(relative):
            print(f"{key:22} {'absent':18} {frozen[key]['sha256'][:16]:18} no")
            mismatched += 1
            continue
        actual = digest(relative)
        recorded = frozen[key]["sha256"]
        same = actual == recorded
        mismatched += 0 if same else 1
        print(f"{key:22} {actual[:16]:18} {recorded[:16]:18} {'yes' if same else 'NO'}")
    print()
    if mismatched:
        # One line, because GitHub truncates a step's annotations and the earlier lines
        # were the ones that explained the failure. The comparison is the evidence; the
        # paragraphs were commentary.
        print("MISMATCH: " + "; ".join(
            f"{key}={frozen[key]['sha256'][:16]}"
            for key, _ in ARTIFACTS))
    if mismatched:
        print("This machine does not reproduce the frozen artifacts. A bundle built here "
              "would ship binaries the candidate does not describe.", file=sys.stderr)
        return 1
    print("this machine reproduces the frozen artifacts exactly")
    return 0


if __name__ == "__main__":
    sys.exit(main())
