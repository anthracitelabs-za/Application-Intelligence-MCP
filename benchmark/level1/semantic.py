#!/usr/bin/env python3
"""Semantic assessment: the part no deterministic check can do.

The lexical evaluator screens. It can establish that a contract-typed record
asserts the right terms and cites evidence that exists. It cannot establish that the
statement is *true of the application*. A record can say "amounts are truncated to
two decimal places" where the reference rejects them, using every right word.

So formal acceptance requires a second, independent judgement recorded here by a
party other than the one that produced the package. This module defines the shape of
that judgement and refuses to let anything else stand in for it:

  - an unrecorded assessment is `not_performed`, and blocks acceptance;
  - an assessment with any criterion unsatisfied is `rejected`;
  - only a `confirmed` assessment, with a named assessor and per-criterion
    justification, allows acceptance.

Nothing in this repository can fill that in. That is the point: the file exists so
that "we could not automate it" becomes a named, visible requirement rather than an
omission.
"""

from __future__ import annotations

import json
import os

CRITERIA = [
    ("behavioural_correctness",
     "every stated behavioural contract is true of the reference application"),
    ("evidence_relevance",
     "each cited evidence record actually supports the claim it is attached to"),
    ("absence_of_contradiction",
     "no two records assert incompatible things"),
    ("mandatory_completeness",
     "every capability and mandatory contract is covered, not merely the easy ones"),
    ("scope_accuracy",
     "the stated implementation scope matches what must be built, neither wider nor narrower"),
    ("reconstruction_adequacy",
     "a competent implementer could build the successor from the package alone"),
]


def load(path: str) -> dict:
    if not os.path.exists(path):
        return {"status": "not_performed", "path": path}
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def evaluate(assessment: dict) -> dict:
    """Decides whether a recorded semantic assessment permits acceptance."""
    status = assessment.get("status", "not_performed")
    if status != "confirmed":
        return {
            "permits_acceptance": False,
            "status": status,
            "reason": ("no independent semantic assessment has been performed; "
                       "lexical screening alone cannot establish correctness"
                       if status == "not_performed" else
                       f"the semantic assessment was {status}"),
        }

    assessor = (assessment.get("assessor") or "").strip()
    if not assessor:
        return {"permits_acceptance": False, "status": status,
                "reason": "an assessment without a named assessor is not attributable"}

    results = assessment.get("criteria", {})
    missing = [key for key, _ in CRITERIA if key not in results]
    if missing:
        return {"permits_acceptance": False, "status": status,
                "reason": f"the assessment does not address: {missing}"}

    failed = [key for key, _ in CRITERIA if results.get(key, {}).get("satisfied") is not True]
    if failed:
        return {"permits_acceptance": False, "status": status,
                "reason": f"criteria not satisfied: {failed}"}

    unjustified = [key for key, _ in CRITERIA
                   if not str(results.get(key, {}).get("justification", "")).strip()]
    if unjustified:
        return {"permits_acceptance": False, "status": status,
                "reason": (f"criteria marked satisfied without justification: {unjustified}; "
                           "a bare true is an assertion, not an assessment")}

    if assessor == "the agent that produced the package":
        return {"permits_acceptance": False, "status": status,
                "reason": "the producing party cannot be its own semantic assessor"}

    return {"permits_acceptance": True, "status": status, "assessor": assessor,
            "reason": "independent semantic assessment recorded and complete"}


def template() -> dict:
    """What an assessor is asked to fill in. Written out on request."""
    return {
        "schema": "application-intelligence/level1-semantic-assessment@1",
        "status": "confirmed | rejected | not_performed",
        "assessor": "<name or role of the independent assessor>",
        "assessed_at": "<date>",
        "package": "<path or identity of the package assessed>",
        "criteria": {
            key: {"satisfied": "<true|false>", "justification": "<why, with examples>"}
            for key, _ in CRITERIA
        },
        "notes": "<anything the assessor wants on the record>",
    }
