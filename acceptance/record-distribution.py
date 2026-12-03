#!/usr/bin/env python3
"""Print the delivered bundles and their digests, for the run summary and the log."""

from __future__ import annotations

import json
import os
import sys


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: record-distribution.py <distribution.json>", file=sys.stderr)
        return 2
    with open(sys.argv[1], encoding="utf-8") as handle:
        report = json.load(handle)
    print(f"candidate commit: {os.environ.get('GITHUB_SHA', 'unknown')}")
    if os.environ.get("GITHUB_RUN_ID"):
        print(f"workflow run:     {os.environ.get('GITHUB_SERVER_URL')}/"
              f"{os.environ.get('GITHUB_REPOSITORY')}/actions/runs/"
              f"{os.environ.get('GITHUB_RUN_ID')}")
    print()
    print(f"complete: {report['complete']}")
    for name, info in report["bundles"].items():
        print(f"  {name:24} {info['sha256']}  {info['bytes']:,} bytes")
    if report["problems"]:
        print("problems:", *report["problems"], sep="\n  ")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
