#!/usr/bin/env python3
"""AT-19: independent consumption — did a fresh agent establish implementation scope?

The specification's requirement is "Independent agent consumes package — Implementation
scope correctly established". Scoring the *investigator's* package does not test that.
This module tests the consumer: given a Build Package and nothing else, can a fresh
agent state what would have to be built, well enough for someone else to build it?

A consumer report is a structured brief, not prose. Each section is a list of claims,
and every claim must cite the package records it rests on:

    {
      "capabilities":   [{"claim": "...", "cites": ["CAP-000001"]}],
      "scope":          [...],           # what is in and out of the implementation
      "inputs_outputs": [...],
      "interfaces":     [...],
      "data_contracts": [...],           # persistence and data shapes
      "behavioural_rules": [...],
      "error_conditions": [...],
      "dependencies":   [...],
      "sequencing":     [...],           # implementation order
      "parity_requirements": [...],      # what would prove the rebuild correct
      "unknowns":       [{"claim": "...", "cites": []}]   # may cite nothing
    }

`unknowns` is the one section that may cite nothing, because "the package does not
say" is a legitimate and valuable finding. Every other claim citing nothing, or
citing a record that is not in the package, is discarded and counted against the
report.

This is the structural half of AT-19. Semantic correctness — whether the brief is
*right* — cannot be decided here and is the independent evaluator's judgement, which
is why `semantic_assessment()` exists separately and returns "not performed" unless
a human or independent assessor fills it in.
"""

from __future__ import annotations

import json
import os

REQUIRED_SECTIONS = [
    "capabilities",
    "scope",
    "inputs_outputs",
    "interfaces",
    "data_contracts",
    "behavioural_rules",
    "error_conditions",
    "dependencies",
    "sequencing",
    "parity_requirements",
]

OPTIONAL_SECTIONS = ["unknowns"]

# Sections whose claims must cite evidence, and how many are needed for a brief to
# be considered usable at all.
MINIMUM_CITED_CLAIMS = 12


def load_package(directory: str) -> set:
    """Identifiers present in the package, which citations must resolve to."""
    path = os.path.join(directory, "knowledge.jsonl")
    if not os.path.exists(path):
        return set()
    identifiers = set()
    with open(path, encoding="utf-8") as handle:
        for line in handle:
            line = line.strip()
            if not line:
                continue
            try:
                record = json.loads(line)
            except json.JSONDecodeError:
                continue
            if record.get("id"):
                identifiers.add(record["id"])
    return identifiers


def assess(report: dict, package_ids: set) -> dict:
    """Structural assessment of a consumer brief against the package it used."""
    problems = []
    per_section = {}

    missing = [s for s in REQUIRED_SECTIONS if s not in report]
    if missing:
        problems.append(f"missing required sections: {missing}")

    total_claims = 0
    valid_claims = 0
    for section in REQUIRED_SECTIONS + OPTIONAL_SECTIONS:
        claims = report.get(section, [])
        if not isinstance(claims, list):
            problems.append(f"{section} must be a list of claims")
            continue

        section_valid = 0
        section_invalid = 0
        for claim in claims:
            total_claims += 1
            text = claim.get("claim", "")
            cites = claim.get("cites", [])

            if not text.strip():
                problems.append(f"{section}: a claim has no text")
                section_invalid += 1
                continue

            if section in OPTIONAL_SECTIONS:
                # "not covered by the package" is a correct answer and must not be
                # penalised for having no citation.
                section_valid += 1
                valid_claims += 1
                continue

            unresolved = [c for c in cites if c not in package_ids]
            if unresolved:
                problems.append(
                    f"{section}: claim cites records absent from the package: {unresolved}")
                section_invalid += 1
                continue
            if not cites:
                problems.append(
                    f"{section}: claim asserts a fact with no citation: {text[:60]!r}")
                section_invalid += 1
                continue

            section_valid += 1
            valid_claims += 1

        per_section[section] = {"claims": len(claims), "cited": section_valid,
                                "uncited": section_invalid}

    criteria = [
        {"name": "all required sections present", "satisfied": not missing},
        {"name": "every factual claim cites a real record",
         "satisfied": not any("absent from the package" in p or "no citation" in p
                              for p in problems)},
        {"name": "enough cited claims to constitute a brief",
         "satisfied": valid_claims >= MINIMUM_CITED_CLAIMS},
        {"name": "unknowns are stated rather than silently omitted",
         "satisfied": bool(report.get("unknowns"))},
    ]

    return {
        "sections": per_section,
        "total_claims": total_claims,
        "valid_claims": valid_claims,
        "problems": problems[:40],
        "criteria": criteria,
        "structurally_acceptable": all(c["satisfied"] for c in criteria),
        "semantic_assessment": {
            "status": "not_performed",
            "note": ("Whether the brief is CORRECT is not decidable from structure. "
                     "An independent assessor must confirm accuracy of behavioural "
                     "statements, relevance of evidence, absence of contradictions, "
                     "completeness of mandatory functionality and adequacy of "
                     "reconstruction instructions. AT-19 is not accepted without it."),
        },
    }


def main() -> int:
    """Validate a brief against the package it cites, from the command line.

    The consumer bundle told the recipient to run this and it had no entry point, so
    the only way to check a brief was to import the module by hand. A validation tool
    a recipient cannot invoke is not a validation tool.
    """
    import argparse
    import sys

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package", required=True,
                        help="directory containing knowledge.jsonl")
    parser.add_argument("--brief", required=True, help="consumer brief JSON")
    args = parser.parse_args()

    identifiers = load_package(args.package)
    if not identifiers:
        print(f"no records found in {args.package}/knowledge.jsonl", file=sys.stderr)
        return 2

    try:
        with open(args.brief, encoding="utf-8") as handle:
            report = json.load(handle)
    except (OSError, json.JSONDecodeError) as error:
        print(f"cannot read {args.brief}: {error}", file=sys.stderr)
        return 2

    result = assess(report, identifiers)

    print(json.dumps(result, indent=2))
    print()
    print(f"package records: {len(identifiers)}")
    print(f"valid claims:    {result['valid_claims']}/{result['total_claims']} "
          f"(minimum {MINIMUM_CITED_CLAIMS} cited)")
    if result["problems"]:
        print()
        for problem in result["problems"]:
            print(f"  - {problem}")
    print()
    print("structural check only: whether these claims are *true* is the evaluator's "
          "judgement, not this tool's.")
    return 0 if result["structurally_acceptable"] else 1


if __name__ == "__main__":
    import sys

    sys.exit(main())
