#!/usr/bin/env python3
"""Turn a rustfmt diff into GitHub annotations.

`cargo fmt --check` reports "Diff in /path:12" and then prints the hunk, which is
the right thing to read in a log and the wrong thing to receive in a pull-request
check: the failure is a line number in a file the reader has to go and open. The
quality job has failed twice on formatting alone, and each time the only way to
learn what rustfmt wanted was to reproduce the toolchain locally.

This script reads a unified diff on stdin and emits one `::error file=…,line=…`
annotation per changed line, so the check surfaces exactly what has to change.
It never decides whether the job passes: the caller has already failed, and this
only explains why.
"""

from __future__ import annotations

import re
import sys

HUNK = re.compile(r"^\+\+\+ b/(?P<path>.+)$")
REMOVED = re.compile(r"^@@ -\d+(?:,\d+)? \+(?P<line>\d+)(?:,\d+)? @@")
ADDED = re.compile(r"^@@ -\d+(?:,\d+)? \+\d+(?:,\d+)? @@")

# Annotations are capped per job; past the cap GitHub drops them and the report
# becomes misleading rather than merely long.
LIMIT = 40


def main() -> int:
    path = "?"
    line = 0
    emitted = 0
    for raw in sys.stdin:
        text = raw.rstrip("\n")
        if match := HUNK.match(text):
            path = match.group("path")
            continue
        if match := REMOVED.match(text):
            # The added-side start; rustfmt's deletions are what it would rewrite.
            line = int(match.group("line"))
            continue
        if text.startswith("+++") or text.startswith("---"):
            continue
        if text.startswith("-") and not text.startswith("---"):
            if emitted < LIMIT:
                print(
                    f"::error file={path},line={line}::rustfmt would rewrite this: "
                    f"{text[1:].strip() or '(removed blank line)'}"
                )
                emitted += 1
            continue
        if text.startswith("+"):
            line += 1
            continue
        line += 1
    if emitted == 0:
        print("::error::cargo fmt --check failed but produced no parseable diff")
    elif emitted > LIMIT:
        print(f"::warning::{emitted - LIMIT} further formatting annotations were suppressed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
