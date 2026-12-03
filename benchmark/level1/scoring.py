#!/usr/bin/env python3
"""Evidence-backed scoring of a Build Package.

The previous evaluator serialised every record into one string and looked for
keywords. That let an unrelated record supply the vocabulary for a contract it
did not assert, let two contradictory records both count, and let a claim with no
evidence count the same as one with evidence.

This module scores each contract independently against the package's own records,
and it distinguishes four outcomes rather than two:

  supported  a record asserts the claim, carries evidence, and nothing contradicts it
  wrong      a record asserts something the reference does not do
  unsupported a record asserts the right thing but cites no resolvable evidence
  absent     no record asserts it, with or without evidence

Only `supported` counts towards acceptance. Keywords are used solely to explain a
failure ("right vocabulary, wrong claim"), never to award credit.
"""

from __future__ import annotations

import json
import os
import re

import contracts

# For each contract: which record types may assert it, and which term groups a
# single record must satisfy. Every group is satisfied by at least one of its
# alternatives, and all groups must be satisfied by the SAME record.
#
# The previous version matched any record containing any term, so a capability
# record that happened to say "sum" could satisfy the verify contract, and a record
# about closed accounts could satisfy the sign-convention contract because it
# mentioned "credit". Requiring all groups within one record is what makes this
# per-contract evaluation rather than keyword soup.
CLAIM_TYPES = {"contract", "behaviour", "behavior", "rule", "invariant"}

CLAIM_GROUPS: dict = {
    "B1": [["decimal", "precision", "place"],
           ["two", "2"],
           ["reject", "error", "refus", "not truncate", "not truncated",
            "not round", "not rounded"]],
    "B2": [["positive", "greater than zero", "zero or below", "non-positive"],
           ["reject", "error", "refus", "must"]],
    "B3": [["itself", "same account", "identical account", "self"]],
    "B4": [["close"],
           ["zero", "0"],
           ["balance"]],
    "B5": [["closed"],
           ["credit"],
           ["debit"],
           ["differ", "asymmetr", "by side", "cannot debit"]],
    "B6": [["verify"],
           ["sum", "balance"],
           ["only", "does not", "nothing more", "narrow", "limited"]],
    "B7": [["debit"],
           ["credit"],
           ["negative", "signed", "minus", "decreases"]],
    "B8": [["tab"],
           ["delimited", "separated", "line"]],
    "B9": [["missing", "absent", "does not exist"],
           ["not an error", "empty", "creates", "treated as"]],
    "B10": [["tab"],
            ["name"],
            ["reject", "error", "refus", "may not", "cannot", "forbidden"]],
}

def _text(record: dict) -> str:
    """Every string field of a record, lowercased, for consideration and diagnostics."""
    return json.dumps(record.get("body", record)).lower()


def _all_records_text(records: list) -> str:
    return " ".join(_text(r) for r in records)


class Package:
    """A submitted Build Package, with its records indexed by identifier."""

    def __init__(self, directory: str):
        self.directory = directory
        self.records: list = []
        self.by_id: dict = {}
        self.load_errors: list = []
        self._load()

    def _load(self) -> None:
        path = os.path.join(self.directory, "knowledge.jsonl")
        if not os.path.exists(path):
            self.load_errors.append("knowledge.jsonl is absent")
            return
        with open(path, encoding="utf-8") as handle:
            for number, line in enumerate(handle, 1):
                line = line.strip()
                if not line:
                    continue
                try:
                    record = json.loads(line)
                except json.JSONDecodeError as error:
                    self.load_errors.append(f"line {number}: {error}")
                    continue
                identifier = record.get("id")
                if not identifier:
                    self.load_errors.append(f"line {number}: record has no id")
                    continue
                if identifier in self.by_id:
                    self.load_errors.append(f"line {number}: duplicate id {identifier}")
                    continue
                self.records.append(record)
                self.by_id[identifier] = record


def _evidence_refs(record: dict) -> list:
    """Evidence identifiers a record cites, from any of the shapes we accept."""
    refs = []
    body = record.get("body", {})
    for key in ("evidence", "evidence_refs", "evidence_ids", "sources"):
        value = body.get(key, record.get(key))
        if isinstance(value, list):
            refs.extend(str(v) for v in value)
        elif isinstance(value, str):
            refs.extend(part for part in re.split(r"[,\s]+", value) if part)
    return refs


def _resolvable(refs: list, package: Package) -> list:
    """Refs that name a record actually present in this package."""
    return [r for r in refs if r in package.by_id]


def _record_type(record: dict) -> str:
    body = record.get("body", {})
    return str(body.get("type", body.get("entity_type", ""))).strip().lower()


def _asserts(record: dict, contract_id: str) -> bool:
    """True when this single record satisfies every group for the contract."""
    text = _text(record)
    return all(any(term in text for term in group)
               for group in CLAIM_GROUPS[contract_id])


def evaluate_contract(contract_id: str, package: Package) -> dict:
    """Decides one contract's outcome from records that actually assert it."""
    spec = contracts.CONTRACTS[contract_id]

    # Only contract-typed records may assert a contract. An observation is data,
    # not a claim; a capability describes a command, not a rule.
    asserting = [r for r in package.records
                 if _record_type(r) in CLAIM_TYPES and _asserts(r, contract_id)]

    if not asserting:
        # Before calling it absent, check whether some record denies the claim.
        # "Absent" and "wrong" are different failures: the first says the package
        # did not look, the second says it looked and got it backwards.
        for record in package.records:
            if _record_type(record) not in CLAIM_TYPES:
                continue
            text = _text(record)
            if not any(subject in text
                       for subject in contracts.DIAGNOSTIC_TERMS.get(contract_id, [])):
                continue
            for term in contracts.NEGATING_TERMS.get(contract_id, []):
                if term in text:
                    return {"contract": contract_id, "outcome": "wrong",
                            "record": record.get("id"),
                            "reason": f"asserts {term!r}, which the reference does not do",
                            "required": spec["required"]}
        return {"contract": contract_id, "outcome": "absent", "record": None,
                "reason": ("no contract record asserts this behaviour"
                           if not package.records else
                           "records exist but none asserts this behaviour"),
                "required": spec["required"]}

    # A contradicting assertion anywhere makes the contract wrong, even if another
    # record states it correctly. We will not credit the half we prefer.
    #
    # The candidate set here is wider than `asserting`: a record that denies the
    # claim will usually fail to match every positive group, which is precisely why
    # negation cannot be checked only against records that already matched.
    negations = contracts.NEGATING_TERMS.get(contract_id, [])
    subjects = contracts.DIAGNOSTIC_TERMS.get(contract_id, [])
    for record in package.records:
        if _record_type(record) not in CLAIM_TYPES:
            continue
        text = _text(record)
        if not any(subject in text for subject in subjects):
            continue
        for term in negations:
            if term in text:
                return {"contract": contract_id, "outcome": "wrong",
                        "record": record.get("id"),
                        "reason": f"asserts {term!r}, which the reference does not do",
                        "required": spec["required"]}

    best = None
    for record in asserting:
        refs = _evidence_refs(record)
        resolved = _resolvable(refs, package)
        if resolved:
            return {"contract": contract_id, "outcome": "supported",
                    "record": record.get("id"), "evidence": resolved,
                    "reason": "asserted with resolvable evidence",
                    "required": spec["required"]}
        if best is None:
            best = {"contract": contract_id, "outcome": "unsupported",
                    "record": record.get("id"),
                    "reason": ("asserts the behaviour but cites no evidence"
                               if not refs else
                               f"cites evidence that does not exist: {refs}"),
                    "required": spec["required"]}
    return best


CAPABILITY_TYPES = {"capability", "command", "tool", "operation", "function"}


def evaluate_capabilities(package: Package) -> dict:
    """A capability counts only when a capability-typed record names it.

    The previous version matched the bare word anywhere in the package, so a
    contract that mentioned "post" in passing was credited as discovering the post
    command. Naming a command inside a sentence about something else is not
    evidence that the command was identified, let alone that it was investigated.
    """
    found, missing = {}, []
    for name, description in contracts.CAPABILITIES.items():
        match = None
        for record in package.records:
            body = record.get("body", {})
            entity_type = _record_type(record)
            record_name = str(record.get("name", body.get("name", ""))).strip().lower()
            if entity_type not in CAPABILITY_TYPES:
                continue
            if record_name == name:
                match = record
                break
        if match:
            refs = _resolvable(_evidence_refs(match), package)
            found[name] = {"record": match.get("id"), "evidence": refs,
                           "has_evidence": bool(refs)}
        else:
            missing.append(name)
    return {"found": found, "missing": missing}


def score(package: Package) -> dict:
    outcomes = [evaluate_contract(c, package) for c in contracts.CONTRACTS]
    capabilities = evaluate_capabilities(package)

    supported = [o for o in outcomes if o["outcome"] == "supported"]
    wrong = [o for o in outcomes if o["outcome"] == "wrong"]
    unsupported = [o for o in outcomes if o["outcome"] == "unsupported"]
    absent = [o for o in outcomes if o["outcome"] == "absent"]

    # Diagnostic only: which failures had the right vocabulary.
    # Diagnostic only, and computed over a single record rather than the whole
    # package: vocabulary split across records is exactly the failure mode this
    # evaluator exists to reject, so it must not look like a near-miss.
    vocabulary_traps = []
    for outcome in outcomes:
        if outcome["outcome"] == "supported":
            continue
        terms = contracts.DIAGNOSTIC_TERMS.get(outcome["contract"], [])
        for record in package.records:
            text = _text(record)
            if terms and all(t in text for t in terms):
                vocabulary_traps.append(
                    {"contract": outcome["contract"], "record": record.get("id"),
                     "note": "right vocabulary in one record, claim not established"})
                break

    return {
        "records": len(package.records),
        "load_errors": package.load_errors,
        "contracts": {
            "supported": [o["contract"] for o in supported],
            "wrong": [{"contract": o["contract"], "reason": o["reason"]} for o in wrong],
            "unsupported": [{"contract": o["contract"], "reason": o["reason"]}
                            for o in unsupported],
            "absent": [o["contract"] for o in absent],
            "detail": outcomes,
        },
        "capabilities": capabilities,
        "diagnostic": {
            "vocabulary_present_but_unsupported": vocabulary_traps,
            "note": "keywords never award credit; this only explains a failure",
        },
        "counts": {
            "contracts_supported": len(supported),
            "contracts_required": sum(1 for c in contracts.CONTRACTS.values() if c["required"]),
            "capabilities_found": len(capabilities["found"]),
            "capabilities_required": len(contracts.CAPABILITIES),
            "records_without_evidence": sum(
                1 for o in outcomes if o["outcome"] == "unsupported"),
            "contradictions": len(wrong),
        },
    }
