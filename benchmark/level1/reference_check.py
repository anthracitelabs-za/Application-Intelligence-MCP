#!/usr/bin/env python3
"""Probes the reference binary and records what it actually does.

The output of this module is *observed behaviour*: for each contract, the exact
result the evaluator saw. That record is then:

  - compared with the ground-truth claim, so a benchmark whose contracts do not
    hold is rejected before anyone is scored; and
  - attached to the evaluation report, so a reader can see what the passing grade
    was measured against rather than taking the claim on trust.

Probes run with timeouts, bounded output and throwaway directories.
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import tempfile

import contracts

TIMEOUT_SECONDS = 15
OUTPUT_LIMIT = 64 * 1024


def _run(binary: str, ledger: str, step: list) -> dict:
    try:
        result = subprocess.run(
            [binary, "--file", ledger, *step],
            capture_output=True, text=True, timeout=TIMEOUT_SECONDS,
        )
        return {
            "step": " ".join(step),
            "code": result.returncode,
            "out": result.stdout[:OUTPUT_LIMIT],
            "err": result.stderr[:OUTPUT_LIMIT],
        }
    except subprocess.TimeoutExpired:
        return {"step": " ".join(step), "code": None, "out": "",
                "err": f"timed out after {TIMEOUT_SECONDS}s"}


def observe_contract(binary: str, contract_id: str) -> dict:
    """Runs one contract's probe and returns its observed behaviour."""
    spec = contracts.CONTRACTS[contract_id]
    directory = tempfile.mkdtemp(prefix="l1-ref-")
    try:
        ledger = os.path.join(directory, "ledger.json")

        if spec["assertion"] == "verify_passes_inconsistent_ledger":
            # A ledger whose balances sum to zero while a transaction contradicts
            # them. A stricter verify would fail this.
            with open(ledger, "w", encoding="utf-8") as handle:
                handle.write("# ledgerctl 1.0.0\naccount a\t100\topen\naccount b\t-100\topen\n"
                             "txn 1\ta\tb\t9999\t1\n")
            result = _run(binary, ledger, ["verify"])
            return {
                "code": result["code"], "out": result["out"], "err": result["err"],
                "state": open(ledger, encoding="utf-8").read(),
                "steps": [result],
            }

        if spec["assertion"] == "storage_format":
            steps = [_run(binary, ledger, step) for step in spec["probe"]]
            state = open(ledger, encoding="utf-8").read() if os.path.exists(ledger) else ""
            return {"code": steps[-1]["code"], "out": steps[-1]["out"],
                    "err": steps[-1]["err"], "state": state, "steps": steps}

        steps = [_run(binary, ledger, step) for step in spec["probe"]]

        if spec["assertion"] == "asymmetric_closed":
            return {"code": steps[-1]["code"], "out": steps[-1]["out"],
                    "err": steps[-1]["err"], "steps": steps,
                    "credit_err": steps[-2]["err"], "debit_err": steps[-1]["err"],
                    "closed_ok": steps[4]["code"] == 0}

        if spec["assertion"] == "tab_rejected_space_allowed":
            return {"code": steps[-1]["code"], "out": steps[-1]["out"],
                    "err": steps[-1]["err"], "steps": steps,
                    "tab_code": steps[0]["code"], "space_code": steps[1]["code"]}

        state = open(ledger, encoding="utf-8").read() if os.path.exists(ledger) else ""
        return {"code": steps[-1]["code"], "out": steps[-1]["out"],
                "err": steps[-1]["err"], "state": state, "steps": steps}
    finally:
        shutil.rmtree(directory, ignore_errors=True)


def holds(contract_id: str, observed: dict) -> tuple:
    """Returns (holds, explanation) for one observed contract."""
    assertion = contracts.CONTRACTS[contract_id]["assertion"]
    code = observed.get("code")
    err = observed.get("err", "")
    out = observed.get("out", "")

    if assertion == "exit1_rejects":
        ok = code == 1 and err.strip() != ""
        return ok, "" if ok else f"expected exit 1 with an error, got {code} {err!r}"

    if assertion == "exit1_rejects_without_digits":
        ok = code == 1 and "cannot be closed" in err and not re.search(r"\d", err)
        return ok, "" if ok else f"expected a refusal naming no balance, got {code} {err!r}"

    if assertion == "asymmetric_closed":
        ok = (observed.get("closed_ok") and code == 1
              and "is closed" in observed.get("credit_err", "")
              and "cannot debit" in observed.get("debit_err", ""))
        return ok, "" if ok else "closed-account refusals were not asymmetric"

    if assertion == "verify_passes_inconsistent_ledger":
        ok = code == 0
        return ok, "" if ok else f"verify rejected an inconsistent ledger ({code})"

    if assertion == "balance_minus_10":
        ok = out.strip() == "-10.00"
        return ok, "" if ok else f"expected -10.00, got {out!r}"

    if assertion == "storage_format":
        state = observed.get("state", "")
        ok = state.startswith("# ledgerctl 1.0.0") and "account a b\t0\topen" in state
        return ok, "" if ok else f"unexpected storage format: {state[:80]!r}"

    if assertion == "missing_is_ok":
        ok = code == 0 and out == ""
        return ok, "" if ok else f"missing ledger was not treated as empty ({code} {err!r})"

    if assertion == "tab_rejected_space_allowed":
        ok = observed.get("tab_code") == 1 and observed.get("space_code") == 0
        return ok, "" if ok else "tab was accepted or a space was rejected"

    return False, f"no assertion implemented for {assertion}"


def observe_all(binary: str) -> dict:
    """Observes every contract and returns the record plus any validity problems."""
    record = {}
    problems = []
    for contract_id in contracts.CONTRACTS:
        observed = observe_contract(binary, contract_id)
        ok, why = holds(contract_id, observed)
        record[contract_id] = {
            "expected": contracts.CONTRACTS[contract_id]["claim"],
            "observed": observed,
            "reference_holds": ok,
        }
        if not ok:
            problems.append(f"{contract_id}: {why}")
    return {"contracts": record, "problems": problems}
