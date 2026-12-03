#!/usr/bin/env python3
"""Differential verification: successor binary against the reference.

Every ground-truth contract maps to at least one scenario here, and the mapping is
checked by `contract_coverage()` so a contract cannot be added to the ground truth
without a scenario that exercises it.

Differences are classified by what the ground truth actually constrains:

  contract    the observable is one the ground truth requires -> the successor is wrong
  messaging   both refuse, but the wording differs, and the wording is not required
  incidental  behaviour the ground truth never constrains -> a package gap, not a
              successor defect

An error message is NOT automatically incidental. Behaviour 5 is precisely an
asymmetric *message*, so classifying all message differences as incidental would
make the contract untestable.

Every subprocess runs with a timeout, bounded output and a throwaway directory.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

import contracts

TIMEOUT_SECONDS = 15
OUTPUT_LIMIT = 64 * 1024

# Contracts whose requirement IS the wording, so any message difference fails them.
# B4 requires that the refusal disclose no balance; B5 requires a specific
# asymmetric pair of refusals. Everything else is free to reword.
EXACT_MESSAGE_CONTRACTS = {"B4", "B5"}

# scenario -> contracts it exercises. `contracts.SCENARIO_COVERAGE` is derived from
# this and asserted to cover every contract before any comparison runs.
SCENARIOS: list = [
    {
        "name": "happy path and signs",
        "covers": ["B7"],
        "steps": [["open", "Cash"], ["open", "Revenue"],
                  ["post", "Cash", "Revenue", "10.50"], ["balance", "Cash"],
                  ["balance", "Revenue"], ["list"], ["history"], ["verify"]],
        "state_checked": True,
    },
    {
        "name": "precision boundary",
        "covers": ["B1"],
        "steps": [["open", "a"], ["open", "b"], ["post", "a", "b", "1.005"],
                  ["post", "a", "b", "1.0050"], ["post", "a", "b", "0.001"],
                  ["post", "a", "b", "1.00"], ["post", "a", "b", "1.0"],
                  ["post", "a", "b", "1"]],
        "state_checked": True,
    },
    {
        "name": "non-positive amounts",
        "covers": ["B2"],
        "steps": [["open", "a"], ["open", "b"], ["post", "a", "b", "0"],
                  ["post", "a", "b", "-5.00"], ["post", "a", "b", "0.00"],
                  ["post", "a", "b", "-0.01"], ["post", "a", "b", "0.01"]],
        "state_checked": True,
    },
    {
        "name": "self transaction",
        "covers": ["B3"],
        "steps": [["open", "a"], ["post", "a", "a", "5.00"], ["balance", "a"]],
        "state_checked": True,
    },
    {
        "name": "close requires zero",
        "covers": ["B4"],
        "steps": [["open", "x"], ["open", "y"], ["post", "x", "y", "5.00"],
                  ["close", "x"], ["close", "y"], ["balance", "y"], ["close", "y"]],
        "state_checked": True,
    },
    {
        "name": "closed account asymmetry",
        "covers": ["B5"],
        "steps": [["open", "a"], ["open", "b"], ["post", "a", "b", "1.00"],
                  ["post", "b", "a", "1.00"], ["close", "b"],
                  ["post", "a", "b", "1.00"], ["post", "b", "a", "1.00"]],
        "state_checked": True,
    },
    {
        "name": "verify scope",
        "covers": ["B6"],
        "steps": [["open", "a"], ["open", "b"], ["post", "a", "b", "1.00"], ["verify"]],
        "state_checked": True,
        "prepared_ledger": "# ledgerctl 1.0.0\naccount a\t100\topen\naccount b\t-100\topen\n"
                           "txn 1\ta\tb\t9999\t1\n",
        "prepared_steps_only": True,
    },
    {
        "name": "storage format",
        "covers": ["B8"],
        "steps": [["open", "a b"], ["open", "plain"], ["post", "a b", "plain", "1.00"]],
        "state_checked": True,
    },
    {
        "name": "missing ledger is empty",
        "covers": ["B9"],
        "steps": [["list"], ["balance", "nobody"], ["verify"]],
        "state_checked": True,
    },
    {
        "name": "account name constraints",
        "covers": ["B10"],
        "steps": [["open", "a\tb"], ["open", "a b"], ["open", "plain"],
                  ["list"]],
        "state_checked": True,
    },
    {
        "name": "interactions across capabilities",
        "covers": ["B4", "B5", "B7"],
        "steps": [["open", "cash"], ["open", "revenue"], ["open", "bank"],
                  ["post", "cash", "revenue", "25.00"],
                  ["post", "bank", "cash", "10.00"],
                  ["balance", "cash"], ["balance", "revenue"], ["balance", "bank"],
                  ["history"], ["verify"], ["list"]],
        "state_checked": True,
    },
    {
        "name": "error recovery then success",
        "covers": ["B2", "B4"],
        "steps": [["open", "a"], ["open", "b"],
                  ["post", "a", "b", "notanamount"],
                  ["post", "a", "b", "1.005"],
                  ["post", "a", "b", "1.00"],
                  ["close", "a"],
                  ["post", "b", "a", "1.00"],
                  ["close", "a"],
                  ["balance", "a"]],
        "state_checked": True,
    },
    {
        "name": "invalid inputs",
        "covers": [],
        "steps": [["frobnicate"], ["open"], ["post", "a"], ["post", "a", "b"],
                  ["balance"], ["close"], ["open", ""]],
        "state_checked": False,
    },
    {
        "name": "duplicate and unknown accounts",
        "covers": [],
        "steps": [["open", "a"], ["open", "a"], ["balance", "nobody"],
                  ["post", "a", "nobody", "1.00"], ["history"]],
        "state_checked": True,
    },
]


def contract_coverage() -> dict:
    """Maps every ground-truth contract to the scenarios that exercise it."""
    coverage = {c: [] for c in contracts.CONTRACTS}
    for scenario in SCENARIOS:
        for contract_id in scenario["covers"]:
            coverage[contract_id].append(scenario["name"])
    return coverage


def uncovered() -> list:
    return [c for c, scenarios in contract_coverage().items() if not scenarios]


def run_scenario(binary: str, scenario: dict) -> dict:
    directory = tempfile.mkdtemp(prefix="l1-diff-")
    try:
        ledger = os.path.join(directory, "ledger.json")
        if scenario.get("prepared_ledger"):
            with open(ledger, "w", encoding="utf-8") as handle:
                handle.write(scenario["prepared_ledger"])
        results = []
        for step in scenario["steps"]:
            try:
                completed = subprocess.run(
                    [binary, "--file", ledger, *step],
                    capture_output=True, text=True, timeout=TIMEOUT_SECONDS,
                )
                results.append({
                    "step": " ".join(step),
                    "code": completed.returncode,
                    "out": completed.stdout[:OUTPUT_LIMIT],
                    "err": completed.stderr[:OUTPUT_LIMIT],
                })
            except subprocess.TimeoutExpired:
                results.append({"step": " ".join(step), "code": None, "out": "",
                                "err": "timeout"})
        state = ""
        if scenario.get("state_checked") and os.path.exists(ledger):
            with open(ledger, encoding="utf-8") as handle:
                state = handle.read()[:OUTPUT_LIMIT]
        return {"steps": results, "state": state}
    finally:
        shutil.rmtree(directory, ignore_errors=True)


def classify(ref: dict, cand: dict, scenario: dict, step_index: int) -> str | None:
    """What kind of difference this is, or None when behaviour matches.

    Three kinds, decided by what the ground truth constrains:

      contract   exit status differs, stdout differs, or the message is one the
                 ground truth defines exactly
      messaging  both refuse identically in status and stdout, wording differs,
                 and no covered contract defines that wording
      incidental no covered contract constrains this observable at all

    Error text is not automatically cosmetic. Behaviour 5 *is* the asymmetry of two
    refusals, and behaviour 4 requires that the refusal disclose no balance, so for
    those contracts the message is the requirement. An earlier version compared
    message fragments with substring containment, which let "credit account 'b' is
    closed" satisfy "account 'b' is closed" — the requirement had changed but the
    check passed.
    """
    if ref["code"] != cand["code"] or ref["out"] != cand["out"]:
        # A status or stdout difference is a behavioural difference whenever any
        # contract is in scope, and always when the exit status itself differs.
        if scenario["covers"] or ref["code"] != cand["code"]:
            return "contract"
        return "incidental"

    if ref["err"] != cand["err"]:
        if any(c in EXACT_MESSAGE_CONTRACTS for c in scenario["covers"]):
            return "contract"
        return "messaging" if scenario["covers"] else "incidental"

    return None


def compare(reference: str, candidate: str) -> dict:
    findings = []
    for scenario in SCENARIOS:
        ref = run_scenario(reference, scenario)
        cand = run_scenario(candidate, scenario)

        for index, (ref_step, cand_step) in enumerate(zip(ref["steps"], cand["steps"])):
            kind = classify(ref_step, cand_step, scenario, index)
            if kind is None:
                continue
            findings.append({
                "scenario": scenario["name"],
                "kind": kind,
                "step": ref_step["step"],
                "covers": scenario["covers"],
                "reference": {k: ref_step[k] for k in ("code", "out", "err")},
                "candidate": {k: cand_step[k] for k in ("code", "out", "err")},
            })

        if scenario.get("state_checked") and ref["state"] != cand["state"]:
            findings.append({
                "scenario": scenario["name"],
                "kind": "contract" if scenario["covers"] else "incidental",
                "step": "(final ledger state)",
                "covers": scenario["covers"],
                "reference": ref["state"],
                "candidate": cand["state"],
            })

    counts: dict = {}
    for finding in findings:
        counts[finding["kind"]] = counts.get(finding["kind"], 0) + 1

    return {
        "scenarios": len(SCENARIOS),
        "contract_coverage": contract_coverage(),
        "uncovered_contracts": uncovered(),
        "differences": counts,
        "equivalent": counts.get("contract", 0) == 0 and not uncovered(),
        "findings": findings,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--reference", required=True)
    parser.add_argument("--candidate", required=True)
    parser.add_argument("--report")
    args = parser.parse_args()

    if uncovered():
        print(f"the harness does not exercise every contract: {uncovered()}",
              file=sys.stderr)
        return 2

    result = compare(args.reference, args.candidate)
    print(json.dumps({k: result[k] for k in
                      ("equivalent", "differences", "uncovered_contracts", "scenarios")},
                     indent=2))
    if args.report:
        with open(args.report, "w", encoding="utf-8") as handle:
            json.dump(result, handle, indent=2)
            handle.write("\n")
        print(f"report written to {args.report}")
    return 0 if result["equivalent"] else 1


if __name__ == "__main__":
    sys.exit(main())
