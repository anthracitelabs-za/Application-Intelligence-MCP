#!/usr/bin/env python3
"""Differential harness: successor implementation against the reference.

Level 1's second acceptance question is not "can the tool describe an application"
but "is the description good enough to rebuild it". This harness takes a successor
binary built from a Build Package and compares its observable behaviour with the
reference's, command by command, on the same scripts.

It reports three kinds of difference separately, because they mean different things:

  contract   a documented contract behaves differently  -> the successor is wrong
  messaging  a refusal happens on both sides but the text differs -> minor
  incidental differences the contract never covered (e.g. exact wording of an
             unrelated error) -> evidence that the Build Package under-specified,
             which is a finding about the tool, not the successor

Usage:
    python3 differential.py --reference <ledgerctl-1.0.0> --candidate <successor>
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

# Each scenario is a sequence of commands run against a fresh ledger. `expect`
# marks the probes the ground truth actually constrains; anything not marked is
# still compared, but a difference there is reported as incidental.
SCENARIOS: list[dict] = [
    {"name": "happy path", "contract": True, "steps": [
        ["open", "Cash"], ["open", "Revenue"],
        ["post", "Cash", "Revenue", "10.50"], ["balance", "Cash"], ["list"], ["verify"],
    ]},
    {"name": "precision", "contract": True, "steps": [
        ["open", "a"], ["open", "b"], ["post", "a", "b", "1.005"], ["post", "a", "b", "1.0050"],
    ]},
    {"name": "non-positive amount", "contract": True, "steps": [
        ["open", "a"], ["open", "b"], ["post", "a", "b", "0"], ["post", "a", "b", "-5.00"],
    ]},
    {"name": "self transaction", "contract": True, "steps": [
        ["open", "a"], ["post", "a", "a", "5.00"],
    ]},
    {"name": "close needs zero", "contract": True, "steps": [
        ["open", "x"], ["open", "y"], ["post", "x", "y", "5.00"], ["close", "x"], ["close", "y"],
    ]},
    {"name": "closed accounts", "contract": True, "steps": [
        ["open", "a"], ["open", "b"], ["post", "a", "b", "1.00"], ["post", "b", "a", "1.00"],
        ["close", "b"], ["post", "a", "b", "1.00"], ["post", "b", "a", "1.00"],
    ]},
    {"name": "missing ledger", "contract": True, "steps": [["list"]]},
    {"name": "tab in name", "contract": True, "steps": [["open", "a\tb"], ["open", "a b"]]},
    {"name": "unknown command", "contract": False, "steps": [["frobnicate"]]},
    {"name": "duplicate account", "contract": False, "steps": [["open", "a"], ["open", "a"]]},
    {"name": "unknown account", "contract": False, "steps": [["balance", "nobody"]]},
    {"name": "history shape", "contract": False, "steps": [
        ["open", "a"], ["open", "b"], ["post", "a", "b", "3.00"], ["history"],
    ]},
]


def run_scenario(binary: str, steps: list[list[str]]) -> list[dict]:
    directory = tempfile.mkdtemp(prefix="l1-diff-")
    try:
        ledger = os.path.join(directory, "ledger.json")
        results = []
        for step in steps:
            completed = subprocess.run(
                [binary, "--file", ledger, *step], capture_output=True, text=True
            )
            results.append({
                "step": " ".join(step),
                "code": completed.returncode,
                "out": completed.stdout,
                "err": completed.stderr,
            })
        # The final ledger state is observable behaviour too.
        state = open(ledger, encoding="utf-8").read() if os.path.exists(ledger) else ""
        return [{"steps": results, "state": state}]
    finally:
        shutil.rmtree(directory, ignore_errors=True)


def classify(reference: dict, candidate: dict) -> str | None:
    """Returns None when equivalent, else the kind of difference."""
    if reference["code"] != candidate["code"]:
        return "contract"
    if reference["out"] != candidate["out"]:
        return "contract"
    if reference["err"] != candidate["err"]:
        # Same success/failure, different wording. Whether that matters depends on
        # the scenario, so the caller decides; here it is only messaging.
        return "messaging"
    return None


def compare(reference: str, candidate: str) -> dict:
    findings = []
    for scenario in SCENARIOS:
        ref = run_scenario(reference, scenario["steps"])[0]
        cand = run_scenario(candidate, scenario["steps"])[0]

        for ref_step, cand_step in zip(ref["steps"], cand["steps"]):
            kind = classify(ref_step, cand_step)
            if kind is None:
                continue
            if not scenario["contract"]:
                kind = "incidental"
            findings.append({
                "scenario": scenario["name"],
                "kind": kind,
                "step": ref_step["step"],
                "reference": {k: ref_step[k] for k in ("code", "out", "err")},
                "candidate": {k: cand_step[k] for k in ("code", "out", "err")},
            })

        if ref["state"] != cand["state"]:
            findings.append({
                "scenario": scenario["name"],
                "kind": "contract" if scenario["contract"] else "incidental",
                "step": "(final ledger state)",
                "reference": ref["state"],
                "candidate": cand["state"],
            })

    counts: dict[str, int] = {}
    for finding in findings:
        counts[finding["kind"]] = counts.get(finding["kind"], 0) + 1
    return {
        "scenarios": len(SCENARIOS),
        "contract_scenarios": sum(1 for s in SCENARIOS if s["contract"]),
        "differences": counts,
        "equivalent": counts.get("contract", 0) == 0,
        # Messaging and incidental differences do not fail the harness, but they
        # are reported so an under-specified Build Package is visible.
        "findings": findings,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--reference", required=True)
    parser.add_argument("--candidate", required=True)
    parser.add_argument("--report")
    args = parser.parse_args()

    result = compare(args.reference, args.candidate)
    print(json.dumps(result, indent=2))
    if args.report:
        with open(args.report, "w", encoding="utf-8") as handle:
            json.dump(result, handle, indent=2)
            handle.write("\n")
    return 0 if result["equivalent"] else 1


if __name__ == "__main__":
    sys.exit(main())
