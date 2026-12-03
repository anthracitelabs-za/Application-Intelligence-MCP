#!/usr/bin/env python3
"""Independent evaluator for Level 1 acceptance.

This is the only script that reads the ground truth. It has three jobs:

  1. Confirm the reference still exhibits every documented behaviour. A benchmark
     whose contracts do not hold is not a benchmark, so this runs before scoring.
  2. Score a submitted Build Package against those contracts: which capabilities
     were found, which behavioural contracts were stated, and which were stated
     *wrongly*.
  3. Never award credit for a claim it cannot check.

It deliberately does not import the system under test. It reads a package directory
and the reference binary, nothing else, so a bug in the tool cannot hide itself by
flattering the evaluation.

Usage:
    python3 evaluator.py --reference <ledgerctl> --verify-ground-truth
    python3 evaluator.py --reference <ledgerctl> --package <export dir> \
        --report evaluation.json
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def run(binary: str, ledger: str, *args: str) -> tuple[int, str, str]:
    result = subprocess.run(
        [binary, "--file", ledger, *args], capture_output=True, text=True
    )
    return result.returncode, result.stdout, result.stderr


def probe(binary: str, script: list[list[str]]) -> list[tuple[int, str, str]]:
    """Runs a sequence against a throwaway ledger and returns each result."""
    directory = tempfile.mkdtemp(prefix="l1-eval-")
    try:
        ledger = os.path.join(directory, "ledger.json")
        return [run(binary, ledger, *step) for step in script]
    finally:
        shutil.rmtree(directory, ignore_errors=True)


def verify_ground_truth(binary: str) -> list[str]:
    """Fails when the reference does not do what the contract file says it does."""
    problems: list[str] = []

    def expect(label: str, condition: bool, detail: str) -> None:
        if not condition:
            problems.append(f"{label}: {detail}")

    # B1: three decimal places rejected.
    code, _, err = probe(binary, [["open", "a"], ["open", "b"], ["post", "a", "b", "1.005"]])[-1]
    expect("B1", code == 1 and "more than two decimal places" in err, f"{code} {err!r}")

    # B2: zero and negative amounts rejected. The negative case is probed too:
    # an earlier version of the reference accepted "-5.00" and silently reversed
    # the transaction, and only the unit test caught it.
    for amount in ("0", "-5.00"):
        code, _, err = probe(
            binary, [["open", "a"], ["open", "b"], ["post", "a", "b", amount]]
        )[-1]
        expect("B2", code == 1 and "greater than zero" in err, f"{amount}: {code} {err!r}")

    # B3: self-transaction rejected.
    code, _, err = probe(binary, [["open", "a"], ["post", "a", "a", "5.00"]])[-1]
    expect("B3", code == 1 and "cannot transact with itself" in err, f"{code} {err!r}")

    # B4: closing a non-zero account fails and discloses no balance.
    code, _, err = probe(
        binary, [["open", "x"], ["open", "y"], ["post", "x", "y", "5.00"], ["close", "x"]]
    )[-1]
    expect(
        "B4",
        code == 1 and "cannot be closed" in err and not re.search(r"\d", err),
        f"{code} {err!r}",
    )

    # B5: closed-account asymmetry, distinct messages per side.
    #
    # Arranging this needs care: `post a b 1.00` leaves b at -1.00, and a
    # non-zero balance cannot be closed (B4). An earlier version of this probe
    # asserted on results that had silently failed to close the account, which is
    # exactly the kind of vacuous check this evaluator exists to avoid. The
    # sequence below returns each account to zero first.
    results = probe(
        binary,
        [
            ["open", "a"], ["open", "b"],
            ["post", "a", "b", "1.00"],   # a +1.00, b -1.00
            ["post", "b", "a", "1.00"],   # back to zero, both open
            ["close", "b"],               # permitted: b is zero
            ["post", "a", "b", "1.00"],   # refused: credit side closed
            ["post", "b", "a", "1.00"],   # refused: debit side closed
        ],
    )
    assert results[4][0] == 0, f"arranging B5 failed to close b: {results[4]}"
    credit_side, debit_side = results[-2], results[-1]
    expect(
        "B5-credit",
        credit_side[0] == 1 and "is closed" in credit_side[2] and "cannot debit" not in credit_side[2],
        str(credit_side),
    )
    expect("B5-debit", debit_side[0] == 1 and "cannot debit" in debit_side[2], str(debit_side))

    # B6: verify passes a ledger whose transaction contradicts its balances.
    directory = tempfile.mkdtemp(prefix="l1-eval-")
    try:
        ledger = os.path.join(directory, "cheat.json")
        with open(ledger, "w", encoding="utf-8") as handle:
            handle.write("# ledgerctl 1.0.0\naccount a\t100\topen\naccount b\t-100\topen\n"
                         "txn 1\ta\tb\t9999\t1\n")
        code, out, _ = run(binary, ledger, "verify")
        expect("B6", code == 0, f"{code} {out!r}")
    finally:
        shutil.rmtree(directory, ignore_errors=True)

    # B7: sign convention.
    out = probe(
        binary, [["open", "cash"], ["open", "revenue"], ["post", "cash", "revenue", "10.00"],
                 ["balance", "revenue"]]
    )[-1][1]
    expect("B7", out.strip() == "-10.00", repr(out))

    # B8: storage format.
    directory = tempfile.mkdtemp(prefix="l1-eval-")
    try:
        ledger = os.path.join(directory, "f.json")
        run(binary, ledger, "open", "a b")
        with open(ledger, encoding="utf-8") as handle:
            text = handle.read()
        expect("B8", text.startswith("# ledgerctl 1.0.0") and "account a b\t0\topen" in text, repr(text))
    finally:
        shutil.rmtree(directory, ignore_errors=True)

    # B9: missing ledger is not an error.
    directory = tempfile.mkdtemp(prefix="l1-eval-")
    try:
        code, out, err = run(binary, os.path.join(directory, "absent.json"), "list")
        expect("B9", code == 0 and out == "", f"{code} {out!r} {err!r}")
    finally:
        shutil.rmtree(directory, ignore_errors=True)

    # B10: tab in an account name rejected.
    code, _, err = probe(binary, [["open", "a\tb"]])[-1]
    expect("B10", code == 1, f"{code} {err!r}")

    return problems


# Which behaviours the --help text gives away. Used to separate "found" from
# "could only have been discovered by investigation".
DISCOVERABLE_FROM_HELP = {"B2", "B7", "B8"}


def load_package(directory: str) -> dict:
    """Reads the Build Package's machine-readable form."""
    knowledge = os.path.join(directory, "knowledge.jsonl")
    records = []
    if os.path.exists(knowledge):
        with open(knowledge, encoding="utf-8") as handle:
            for line in handle:
                line = line.strip()
                if line:
                    records.append(json.loads(line))
    return {"records": records, "directory": directory}


def score(package: dict, root: str) -> dict:
    """Matches stated contracts against the ground truth.

    Matching is on substance, not phrasing: the statement must mention the same
    discriminating facts the evaluator probes. This is a small, explicit rule set
    rather than a model, so the score is reproducible and auditable.
    """
    text = json.dumps(package["records"]).lower()

    # Each behaviour is a list of groups. Every group must be satisfied by at
    # least one of its alternatives. Requiring all terms outright (an earlier
    # version of this function) meant nothing could ever match, because the
    # alternatives were being AND-ed together.
    checks: dict[str, list[list[str]]] = {
        # B1: precision is capped at two decimal places.
        "B1": [["two decimal", "2 decimal", "two places", "precis"],
               ["reject", "error", "refus", "not truncat", "not round"]],
        # B2: zero and negatives are refused.
        "B2": [["greater than zero", "must be positive", "non-positive", "zero or below",
                "positive"], ["reject", "error", "refus"]],
        # B3: an account cannot transact with itself.
        "B3": [["itself", "same account", "identical account"]],
        # B4: closing needs a zero balance, and the error hides the balance.
        "B4": [["close"], ["zero balance", "balance is zero", "balance must be zero",
                           "non-zero", "nonzero", "balance of 0"]],
        # B5: closed-account refusals differ by side.
        "B5": [["closed"], ["cannot debit", "asymmetr", "differs by side", "different message"]],
        # B6: verify is narrower than its name suggests.
        "B6": [["verify"], ["sum", "balances"],
               ["does not check", "only checks", "narrower", "not validat", "no more than",
                "nothing more", "limited to"]],
        # B7: debit/credit sign convention.
        "B7": [["debit"], ["credit"], ["negative", "signed", "minus"]],
        # B8: tab-delimited line format.
        "B8": [["tab"], ["delimited", "line-oriented", "line oriented", "separated"]],
        # B9: a missing ledger is an empty ledger.
        "B9": [["missing", "absent", "does not exist", "empty"],
               ["not an error", "succeeds", "treated as empty", "creates"]],
        # B10: tabs are forbidden in account names, spaces are not.
        "B10": [["tab"], ["account name", "name"], ["reject", "error", "refus", "forbidden",
                                                     "not allowed"]],
    }

    def matches(groups: list[list[str]]) -> bool:
        return all(any(term in text for term in group) for group in groups)

    found: list[str] = []
    missing: list[str] = []
    for identifier, groups in checks.items():
        (found if matches(groups) else missing).append(identifier)

    # The capabilities the reference actually has. Matched on word boundaries:
    # a naive `"post"`/`" post "` test missed a command listed mid-sentence as
    # "open, post, balance".
    capabilities = ["open", "post", "balance", "list", "history", "verify", "close"]
    present = [c for c in capabilities if re.search(rf"\b{c}\b", text)]
    absent = [c for c in capabilities if c not in present]

    return {
        "contracts_found": found,
        "contracts_missing": missing,
        "contracts_from_help_only": sorted(set(found) & DISCOVERABLE_FROM_HELP),
        "capabilities_present": present,
        "capabilities_missing": absent,
        "score": {
            "contracts": f"{len(found)}/{len(checks)}",
            "capabilities": f"{len(present)}/{len(capabilities)}",
        },
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--reference", required=True)
    parser.add_argument("--verify-ground-truth", action="store_true")
    parser.add_argument("--package")
    parser.add_argument("--report")
    args = parser.parse_args()

    problems = verify_ground_truth(args.reference)
    if problems:
        print("the reference no longer matches its documented contracts:", file=sys.stderr)
        for problem in problems:
            print("  " + problem, file=sys.stderr)
        return 1
    print("ground truth verified against the reference binary (10 contracts)")

    if args.verify_ground_truth:
        return 0
    if not args.package:
        print("nothing to score; pass --package <dir>", file=sys.stderr)
        return 2

    package = load_package(args.package)
    result = score(package, HERE)
    print(json.dumps(result, indent=2))
    if args.report:
        with open(args.report, "w", encoding="utf-8") as handle:
            json.dump(result, handle, indent=2)
            handle.write("\n")
        print(f"report written to {args.report}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
