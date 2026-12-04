#!/usr/bin/env python3
"""Turn cargo diagnostics into GitHub annotations.

`cargo` prints `--> src/file.rs:12:5` for a diagnostic whose heading is a line or two
above it. When a job's log cannot be downloaded — which happens — the failure is a bare
exit code and a line number nobody can attribute to a cause. This script reads cargo's
stderr and emits one annotation per diagnostic, with the message attached.

It is a reporter. It does not decide pass or fail; the caller has already failed.
"""

from __future__ import annotations

import re
import sys

LOCATION = re.compile(r"^\s*--> (?P<path>[^\s:]+):(?P<line>\d+):(?P<column>\d+)$")
HEADING = re.compile(r"^(?P<level>error|warning)(\[(?P<code>[^\]]+)\])?: (?P<message>.+)$")

LIMIT = 25


def main() -> int:
    heading: tuple[str, str] | None = None
    emitted = 0
    for raw in sys.stdin:
        text = raw.rstrip("\n")
        if match := HEADING.match(text):
            level = match.group("level")
            code = match.group("code")
            message = match.group("message")
            heading = (level, f"{message} [{code}]" if code else message)
            continue
        if match := LOCATION.match(text):
            if heading and emitted < LIMIT:
                level, message = heading
                kind = "error" if level == "error" else "warning"
                print(
                    f"::{kind} file={match.group('path')},"
                    f"line={match.group('line')},"
                    f"col={match.group('column')}::{message}"
                )
                emitted += 1
            heading = None
    if emitted == 0:
        # The summary lines at the end of a failed build are still worth surfacing.
        for line in sys.stdin:
            if line.startswith(("error:", "error[")):
                print(f"::error::{line.strip()}")
                return 0
        print("::error::the build failed but no parseable diagnostic was found")
    return 0


if __name__ == "__main__":
    sys.exit(main())
