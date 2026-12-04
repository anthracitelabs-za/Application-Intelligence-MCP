#!/usr/bin/env python3
"""Assert that the 1.0.0/1.1.0 differential differs, on the contract it is meant to.

    assert-differential.py <report.json> <exit-status>

The version-change scenario is supposed to break equivalence: 1.1.0 accepts three decimal
places where 1.0.0 rejects them. A differential that reports `equivalent: true` for this
pair is not proving the harness works — it is showing that the harness did not notice the
only change it was given.
"""
import json
import sys


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: assert-differential.py <report.json> <exit-status>", file=sys.stderr)
        return 2
    with open(sys.argv[1], encoding="utf-8") as handle:
        report = json.load(handle)
    status = int(sys.argv[2])

    problems = []
    if report.get("equivalent"):
        problems.append("the pair reported equivalent, but 1.1.0 changes contract B1")
    if status == 0:
        problems.append("the harness exited 0 on a pair that differs")
    if not report.get("differences"):
        problems.append("no differences were recorded for a pair that differs")
    if report.get("uncovered_contracts"):
        problems.append(f"contracts not exercised: {report['uncovered_contracts']}")

    scenarios = report.get("scenarios")
    print(f"scenarios: {scenarios}  equivalent: {report.get('equivalent')}  "
          f"differences: {len(report.get('differences') or {})}")

    for problem in problems:
        print(f"::error title=differential::{problem}")
    if problems:
        return 1
    print("the differential detected the version change it was given, and nothing else")
    return 0


if __name__ == "__main__":
    sys.exit(main())
