#!/usr/bin/env python3
"""Summarise a finished rehearsal evaluation and say plainly what it is not.

The evaluator writes a report whether or not anything was scored. This reads it back and
prints both the status and the disclaimer, so that a log retrieved six months later
cannot be mistaken for a result. A score of zero from an empty package proves the
instrument runs; it says nothing about any Build Package.
"""

from __future__ import annotations

import json
import sys


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: record-rehearsal.py <evaluation.json>", file=sys.stderr)
        return 2
    try:
        with open(sys.argv[1], encoding="utf-8") as handle:
            report = json.load(handle)
    except (OSError, json.JSONDecodeError) as error:
        print(f"no readable evaluation report: {error}", file=sys.stderr)
        return 1
    print(f"rehearsal evaluation written: {report.get('status')}")
    print("REHEARSAL: this is not independent acceptance and its score means nothing "
          "about any package.")
    acceptance = report.get("acceptance") or {}
    if acceptance.get("accepted"):
        # An empty rehearsal package cannot be accepted; if it were, the instrument is
        # broken and saying so here is cheaper than discovering it later.
        print("the report claims acceptance for a rehearsal; the instrument is wrong",
              file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
