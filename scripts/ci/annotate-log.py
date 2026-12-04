#!/usr/bin/env python3
"""Emit a captured log as GitHub annotations.

`.github` is the only channel this environment can read back: step logs, artifacts
and job summaries are all unreachable from where the failure is diagnosed. An
annotation is capped at 64 KiB and needs a file/line to attach to, so a log with
neither is usually lost.

This script attaches every line of a captured log to a real file at line 1. The
location is a formality — the message is the diagnosis — but it means the text
survives, which is the difference between a failure that can be fixed and an exit
code.

It never decides whether the job passes. The caller has already failed.
"""

from __future__ import annotations

import sys

# GitHub rejects annotations whose message is very long; keep each one readable.
PER_LINE = 4000
MAX_ANNOTATIONS = 60


def main() -> int:
    label = sys.argv[1] if len(sys.argv) > 1 else "log"
    lines = [line.rstrip("\n") for line in sys.stdin]
    # Trailing blank lines carry nothing.
    while lines and not lines[-1].strip():
        lines.pop()
    if not lines:
        print(f"::error::{label} failed but produced no output")
        return 0
    # The end of a failing build or test run is the part that names the cause.
    window = lines[-MAX_ANNOTATIONS:]
    for line in window:
        text = line[:PER_LINE].replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
        print(f"::error file=.github/workflows/ci.yml,line=1::{label}: {text}")
    if len(lines) > len(window):
        print(f"::warning::({len(lines) - len(window)} earlier {label} lines not annotated)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
