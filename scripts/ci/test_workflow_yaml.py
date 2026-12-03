#!/usr/bin/env python3
"""Parse every workflow file before GitHub does.

A workflow that does not parse produces a run with zero jobs and a one-line failure.
That is indistinguishable from an infrastructure outage and costs a full CI cycle to
diagnose. This check is cheap and catches it locally.
"""
import glob
import os
import sys

try:
    import yaml
except ImportError:
    print("SKIP: pyyaml is not installed; workflow parsing not checked here")
    sys.exit(0)

root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
failures = 0
for path in sorted(glob.glob(os.path.join(root, ".github", "workflows", "*.yml"))):
    name = os.path.basename(path)
    try:
        document = yaml.safe_load(open(path, encoding="utf-8"))
    except Exception as error:  # noqa: BLE001 - any parse error is the finding
        print(f"FAIL {name}: {str(error).splitlines()[0]}")
        failures += 1
        continue
    if not isinstance(document, dict) or "jobs" not in document:
        print(f"FAIL {name}: no jobs mapping")
        failures += 1
        continue
    for job_name, job in document["jobs"].items():
        steps = job.get("steps", [])
        if not steps and "uses" not in job:
            print(f"FAIL {name}:{job_name}: no steps and no reusable workflow")
            failures += 1
        # A heredoc inside a `run: |` block has to be indented to the block's level. A
        # body written at column 0 ends the block scalar silently: the YAML still
        # parses, it just means something else, and the run produces zero jobs. That
        # happened here and was diagnosed as an outage.
        for step in steps:
            script = step.get("run") or ""
            if any(marker in script for marker in ("<<'", '<<"', "<<EOF", "<<PY")):
                print(f"FAIL {name}:{job_name}: "
                      f"{step.get('name', 'a step')!r} uses an inline heredoc; "
                      f"put the body in a script file")
                failures += 1
    print(f"OK   {name}: {len(document['jobs'])} jobs")

if failures:
    print(f"\n{failures} workflow file(s) would fail to load")
    sys.exit(1)
print("\nall workflows parse")
