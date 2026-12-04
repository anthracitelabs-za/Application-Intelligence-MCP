#!/usr/bin/env python3
"""Publish one compact verdict for a distribution run.

The job's failure annotations are capped, and the diagnostic logs they quote are longer
than the cap. On a real run the line naming the problem was cut. This prints what matters
in a fixed, small number of lines, as annotations the run page always shows.

    distribution-verdict.py <dist/distribution.json>
"""
import json
import sys


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: distribution-verdict.py <distribution.json>", file=sys.stderr)
        return 2
    try:
        with open(sys.argv[1], encoding="utf-8") as handle:
            report = json.load(handle)
    except (OSError, json.JSONDecodeError):
        print("::warning title=distribution::no readable distribution.json was written")
        return 0

    print(f"complete: {report.get('complete')}")
    for key, check in (report.get("reproduction") or {}).items():
        if not isinstance(check, dict):
            # Non-per-artifact keys live beside the checks. Iterating them as though they
            # were checks crashed this step, so the verdict was never published.
            print(f"  {key}: {check}")
            continue
        print(f"  {key:18} present={check.get('present')} matches={check.get('matches')} "
              f"built={str(check.get('actual'))[:16]} frozen={str(check.get('recorded'))[:16]}")
    for name, info in (report.get("bundles") or {}).items():
        print(f"  {name:24} {info.get('bytes', 0):>9,} bytes  "
              f"{info.get('frozen_matches')}/{info.get('frozen_checked')} frozen")

    problems = report.get("problems") or []
    for problem in problems:
        print(f"::error title=distribution::{' '.join(str(problem).split())[:900]}")
    if not problems:
        print("::notice title=distribution::all bundles proved and complete")
    return 0


if __name__ == "__main__":
    sys.exit(main())
