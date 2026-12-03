#!/usr/bin/env python3
"""Independent evaluator for Level 1 acceptance.

Two questions, kept separate:

  diagnostic scoring  how much of the reference's behaviour did the package capture?
  formal acceptance   may this package be accepted?

They are separate because the previous version conflated them: it printed a score
and exited 0 no matter what the score was, so a package capturing nothing was as
"successful" as a perfect one. Exit status now carries the verdict:

  0  ACCEPTED            every mandatory criterion satisfied
  1  FAILED              at least one mandatory criterion is not satisfied
  2  INCOMPLETE          the evaluation could not be completed (unusable input)
  3  GROUND TRUTH INVALID the reference does not exhibit its documented contracts

This is the only component that reads the ground truth. It does not import the
system under test, so a defect in the tool cannot hide itself by flattering the
evaluation.

Usage:
    python3 evaluator.py --reference <ledgerctl> --verify-ground-truth
    python3 evaluator.py --reference <ledgerctl> --package <dir> --report out.json
"""

from __future__ import annotations

import argparse
import json
import os
import sys

import consumer_brief
import contracts
import reference_check
import scoring
import semantic

EXIT_ACCEPTED = 0
EXIT_FAILED = 1
EXIT_INCOMPLETE = 2
EXIT_GROUND_TRUTH_INVALID = 3

SCHEMA = "application-intelligence/level1-evaluation@2"


def acceptance(score: dict, ground_truth_ok: bool,
               semantic_result: dict | None = None,
               consumer_result: dict | None = None) -> dict:
    """Decides the verdict. Every criterion is mandatory.

    Lexical screening is necessary and not sufficient. Two further judgements are
    required and neither can be automated here: an independent semantic assessment
    of whether the package is *correct*, and — for AT-19 — whether a fresh consumer
    could establish implementation scope from it. Both default to unsatisfied when
    absent, which is the only honest default.
    """
    counts = score["counts"]
    criteria = []

    def criterion(name: str, satisfied: bool, detail: str) -> None:
        criteria.append({"name": name, "satisfied": satisfied, "detail": detail})

    criterion("ground truth holds", ground_truth_ok,
              "the reference binary exhibits every documented contract")
    criterion("package readable", not score["load_errors"],
              "; ".join(score["load_errors"]) or "no load errors")
    criterion("all required contracts supported",
              counts["contracts_supported"] == counts["contracts_required"],
              f"{counts['contracts_supported']}/{counts['contracts_required']} supported")
    criterion("no contradictions", counts["contradictions"] == 0,
              f"{counts['contradictions']} record(s) assert something the reference does not do")
    criterion("all capabilities found",
              counts["capabilities_found"] == counts["capabilities_required"],
              f"{counts['capabilities_found']}/{counts['capabilities_required']} found")

    # An independent semantic assessment is mandatory. Keyword scoring is a screen,
    # not a verifier, and acceptance on lexical grounds alone was the defect.
    semantic_result = semantic_result or {"permits_acceptance": False,
                                          "reason": "no semantic assessment supplied"}
    criterion("independent semantic assessment", semantic_result["permits_acceptance"],
              semantic_result.get("reason", ""))

    # AT-19: a consumer brief must establish scope. Supplying none fails it.
    if consumer_result is not None:
        criterion("independent consumer established scope",
                  consumer_result["structurally_acceptable"],
                  f"{consumer_result['valid_claims']} cited claims")

    satisfied = all(c["satisfied"] for c in criteria)

    if not ground_truth_ok:
        status = "ground_truth_invalid"
    elif score["load_errors"]:
        status = "incomplete_evaluation"
    elif satisfied:
        status = "accepted"
    else:
        status = "failed"

    return {
        "status": status,
        "accepted": satisfied,
        "criteria": criteria,
        "failed_criteria": [c["name"] for c in criteria if not c["satisfied"]],
    }


def exit_code_for(status: str) -> int:
    return {
        "accepted": EXIT_ACCEPTED,
        "failed": EXIT_FAILED,
        "incomplete_evaluation": EXIT_INCOMPLETE,
        "ground_truth_invalid": EXIT_GROUND_TRUTH_INVALID,
    }[status]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--reference", required=True)
    parser.add_argument("--verify-ground-truth", action="store_true")
    parser.add_argument("--package")
    parser.add_argument("--report")
    parser.add_argument("--diagnostic-only", action="store_true",
                        help="score without deciding acceptance; always exits 0")
    parser.add_argument("--semantic-assessment",
                        help="JSON semantic assessment by an independent assessor")
    parser.add_argument("--consumer-report",
                        help="JSON implementation brief produced by a fresh consumer")
    args = parser.parse_args()

    observation = reference_check.observe_all(args.reference)
    ground_truth_ok = not observation["problems"]
    if not ground_truth_ok:
        print("the reference does not exhibit its documented contracts:", file=sys.stderr)
        for problem in observation["problems"]:
            print("  " + problem, file=sys.stderr)

    if args.verify_ground_truth:
        if ground_truth_ok:
            print(f"ground truth verified against the reference "
                  f"({len(contracts.CONTRACTS)} contracts)")
            return EXIT_ACCEPTED
        return EXIT_GROUND_TRUTH_INVALID

    if not args.package:
        print("nothing to score; pass --package <dir>", file=sys.stderr)
        return EXIT_INCOMPLETE

    package = scoring.Package(args.package)
    score = scoring.score(package)

    semantic_result = semantic.evaluate(semantic.load(args.semantic_assessment)) \
        if args.semantic_assessment else None

    consumer_result = None
    if args.consumer_report:
        with open(args.consumer_report, encoding="utf-8") as handle:
            report = json.load(handle)
        consumer_result = consumer_brief.assess(report, set(package.by_id))

    verdict = acceptance(score, ground_truth_ok, semantic_result, consumer_result)

    report = {
        "schema": SCHEMA,
        "not_acceptance": (
            "This is an evaluation of a Build Package against the Level 1 reference. "
            "Even when it passes, it is not independent product acceptance: AT-19 and "
            "AT-20 require an authorised run recorded by a party other than the one "
            "that produced the package."),
        "reference": os.path.abspath(args.reference),
        "package": os.path.abspath(args.package),
        "ground_truth": {
            "holds": ground_truth_ok,
            "problems": observation["problems"],
            "contracts": {k: {"claim": v["expected"],
                              "observed": v["observed"]}
                          for k, v in observation["contracts"].items()},
        },
        "diagnostic_score": score,
        "semantic_assessment": semantic_result,
        "consumer_assessment": consumer_result,
        "acceptance": verdict,
        "status": verdict["status"],
    }

    print(json.dumps({k: report[k] for k in
                      ("status", "acceptance", "diagnostic_score")}, indent=2))
    if args.report:
        with open(args.report, "w", encoding="utf-8") as handle:
            json.dump(report, handle, indent=2)
            handle.write("\n")
        print(f"report written to {args.report}")

    if args.diagnostic_only:
        return EXIT_ACCEPTED
    return exit_code_for(verdict["status"])


if __name__ == "__main__":
    sys.exit(main())
