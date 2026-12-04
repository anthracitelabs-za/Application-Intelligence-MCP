#!/usr/bin/env python3
"""Rebuild the reference under controlled differences to locate a reproducibility gap.

Building the same source twice on one machine gives the same binary. Building it on a
different machine does not, and the reason is one of a short list: a different compiler
build, different codegen settings, a different linker, or a different path baked into the
output. This narrows it down by rebuilding with one variable changed at a time and
reporting which one moves the digest.

Diagnostic only. It does not change the candidate and is not part of acceptance.
"""

from __future__ import annotations

import hashlib
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REFERENCE = os.path.join(ROOT, "benchmark", "level1", "reference")

VARIANTS = (
    ("baseline (no extra flags)", []),
    ("codegen-units=16", ["-C", "codegen-units=16"]),
    ("no debuginfo", ["-C", "debuginfo=0"]),
    ("remap the source path", ["--remap-path-prefix", "SELF=.", "-C", "debuginfo=0"]),
)


def digest(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    if not os.path.isdir(REFERENCE):
        print("reference source is missing", file=sys.stderr)
        return 2
    print(f"rustc:    {subprocess.run(['rustc', '--version'], capture_output=True, text=True).stdout.strip()}")
    print(f"recorded: 4e47c8af39d2fb58")
    print()

    scratch = tempfile.mkdtemp(prefix="profile-")
    try:
        for label, flags in VARIANTS:
            target = os.path.join(scratch, label.split()[0].strip("(=)"))
            shutil.copytree(REFERENCE, target, ignore=shutil.ignore_patterns("target"))
            command = ["cargo", "build", "--release", "--offline"]
            if flags:
                resolved = [f.replace("SELF", target) for f in flags]
                os.environ["RUSTFLAGS"] = " ".join(resolved)
            else:
                os.environ.pop("RUSTFLAGS", None)
            result = subprocess.run(command, cwd=target, capture_output=True, text=True,
                                    timeout=900)
            if result.returncode != 0:
                print(f"{label:28} build failed: {result.stderr.strip().splitlines()[-1:]}")
                continue
            binary = os.path.join(target, "target", "release", "ledgerctl")
            if not os.path.exists(binary):
                print(f"{label:28} no binary produced")
                continue
            print(f"{label:28} {digest(binary)[:16]}")
    finally:
        shutil.rmtree(scratch, True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
