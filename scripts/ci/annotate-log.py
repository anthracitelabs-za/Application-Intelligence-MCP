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
    # The end of a failing build or test run is the part that names the cause, but a
    # compiler error appears BEFORE the "could not compile" summary, and a long log can
    # push it past the window. Lines that look like a diagnosis are therefore always
    # included, in order, in addition to the tail.
    markers = ("error", "Error", "FAIL", "fail", "panicked", "assert", "not found",
               "No such", "cannot", "denied", "missing", "unexpected")
    interesting = [line for line in lines if any(marker in line for marker in markers)]
    window: list[str] = []
    for line in lines[-MAX_ANNOTATIONS:] + interesting[-MAX_ANNOTATIONS:]:
        if line not in window:
            window.append(line)
    window = window[:MAX_ANNOTATIONS * 2]
    for line in window:
        text = line[:PER_LINE].replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
        print(f"::error file=.github/workflows/ci.yml,line=1::{label}: {text}")
    print(f"::warning::{label}: {len(lines)} lines total, {len(window)} annotated")
    return 0


if __name__ == "__main__":
    sys.exit(main())
