#!/usr/bin/env python3
"""Parse every workflow file before GitHub does.

A workflow that does not parse produces a run with zero jobs and a one-line failure.
That is indistinguishable from an infrastructure outage and costs a full CI cycle to
diagnose. This check is cheap and catches it locally.
"""
import glob
import os
import re
import subprocess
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

# Exercise the actual verdict shell script with simulated GitHub step contexts.
# In particular, a tolerated failure has conclusion=success but outcome=failure.
ci_path = os.path.join(root, ".github", "workflows", "ci.yml")
with open(ci_path, encoding="utf-8") as handle:
    ci = yaml.safe_load(handle)
vendor = ci["jobs"]["vendor"]
if vendor.get("permissions", {}).get("contents") != "read":
    print("FAIL vendor: ordinary CI must be read-only")
    failures += 1
if any("publish-vendor" in str(step) for step in vendor["steps"]):
    print("FAIL vendor: ordinary CI must not publish dependencies")
    failures += 1
if not any(step.get("uses") == "./.github/actions/checkout-vendor" for step in vendor["steps"]):
    print("FAIL vendor: mandatory dependency verification missing")
    failures += 1
quality = ci["jobs"]["quality"]["steps"]
gate = next(step for step in quality if step.get("name") == "Every check must pass")
required = ("wfparse", "fmt", "lints")
expression = re.compile(r"\$\{\{\s*steps\.(\w+)\.(outcome|conclusion)\s*\}\}")

def gate_passes(outcomes):
    def value(match):
        step, field = match.groups()
        outcome = outcomes.get(step, "")
        if field == "conclusion" and step in ("fmt", "lints") and outcome == "failure":
            return "success"
        return outcome
    rendered = expression.sub(value, gate["run"])
    result = subprocess.run(["bash", "-c", rendered], capture_output=True, text=True)
    return result.returncode == 0

positive = dict.fromkeys(required, "success")
cases = [("all mandatory checks succeed", positive, True)]
for step in required:
    for result in ("failure", "skipped", "cancelled", "", "unexpected"):
        outcomes = dict(positive)
        outcomes[step] = result
        cases.append((f"{step}={result or 'missing'}", outcomes, False))
for label, outcomes, expected in cases:
    if gate_passes(outcomes) != expected:
        print(f"FAIL quality gate: {label}")
        failures += 1

rehearsal = ci["jobs"]["release-rehearsal"]["steps"]
upload = next(step for step in rehearsal if step.get("name") == "Retain the rehearsal report")
expected_paths = {
    "target/rehearsal/report.txt",
    "target/rehearsal/SHA256SUMS",
    "target/rehearsal/dist/*.tar.gz",
    "target/rehearsal/dist/*-sbom.cdx.json",
}
if set(upload["with"]["path"].split()) != expected_paths or upload["with"].get("if-no-files-found") != "error":
    print("FAIL rehearsal: must retain the current run's required artifacts")
    failures += 1
if not any(step.get("name") == "Verify current rehearsal artifacts" for step in rehearsal):
    print("FAIL rehearsal: required-artifact validation missing")
    failures += 1

if failures:
    print(f"\n{failures} workflow file(s) would fail to load")
    sys.exit(1)
print("\nall workflows parse")
