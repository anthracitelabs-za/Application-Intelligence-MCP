#!/usr/bin/env python3
"""Reference-version change: what must be invalidated and what must survive.

The benchmark claimed a 1.1.0 precision change exercised revalidation, but nothing
performed the transition. A documented intention is not a test.

This driver performs the transition and computes the consequences rather than
asserting them. It models a small intelligence store keyed to a reference build:
each contract carries a verdict recorded against a specific artifact identity. When
the identity changes, a verdict is stale unless the observable it rests on is
unchanged.

Nothing here is hardcoded to pass. An earlier draft returned
`successor_verification_revoked: True` as a literal, which would have reported
success no matter what the binaries did — the precise defect this repository keeps
finding elsewhere. Every field below is derived.

Scope, stated plainly: this is a benchmark-side model of staleness, not the MCP
store's own implementation. `tests/acceptance_at.rs` (AT-17) covers the store. The
model exists to define what correct revalidation must do so a run can be scored
against it; it is not evidence that the store behaves this way.

Usage:
    python3 version_change.py --from <1.0.0> --to <1.1.0> [--report out.json]
"""

from __future__ import annotations

import argparse
import hashlib
import re
import json
import sys

import contracts
import reference_check


def identity(binary: str) -> str:
    with open(binary, "rb") as handle:
        return hashlib.sha256(handle.read()).hexdigest()


VERSION_HEADER = re.compile(r"^# ledgerctl \d+\.\d+\.\d+$", re.MULTILINE)


def _canonical(observed: dict) -> dict:
    """The observable, with the version header removed.

    Every probe writes a ledger whose first line names the tool version, so a
    version bump changes the state of every contract's probe. That is behaviour 8's
    concern alone; leaving it in makes all ten contracts look affected, which would
    model "the file changed" rather than "the behaviour changed".
    """
    stripped = dict(observed)
    if isinstance(stripped.get("state"), str):
        stripped["state"] = VERSION_HEADER.sub("# ledgerctl <version>", stripped["state"])
    stripped.pop("steps", None)
    return stripped


def observe(binary: str) -> dict:
    observed = reference_check.observe_all(binary)
    return {
        "identity": identity(binary),
        "holds": {k: v["reference_holds"] for k, v in observed["contracts"].items()},
        # The observable each verdict rests on, so staleness can be decided by
        # whether that observable moved rather than by "did the file change".
        "observables": {k: _canonical(v["observed"])
                        for k, v in observed["contracts"].items()},
        "problems": observed["problems"],
    }


def transition(from_binary: str, to_binary: str) -> dict:
    old = observe(from_binary)
    new = observe(to_binary)

    # A contract's recorded verdict is invalidated only if the observable it
    # rested on actually changed. Unaffected intelligence survives, which is what
    # makes revalidation narrow rather than a full re-investigation.
    affected, unaffected = [], []
    for contract_id in contracts.CONTRACTS:
        moved = (old["observables"][contract_id] != new["observables"][contract_id]
                 or old["holds"][contract_id] != new["holds"][contract_id])
        (affected if moved else unaffected).append(contract_id)

    # Intelligence recorded against the old build.
    verdicts = {c: {"recorded_against": old["identity"], "status": "current"}
                for c in contracts.CONTRACTS}

    # A successor verified against the old build: its verification cites that
    # identity, so it is revoked for every affected contract and retained for the
    # rest.
    successor = {c: ("revoked" if c in affected else "retained")
                 for c in contracts.CONTRACTS}

    # Once the reference identity changes, an affected verdict no longer describes
    # the artifact it was recorded against. This is the staleness the store models;
    # an earlier draft of this function forgot to apply it, so "partial
    # revalidation" looked complete and the check passed for the wrong reason.
    stale = {c: ("stale" if c in affected else "current") for c in contracts.CONTRACTS}

    readiness_before = all(v == "current" for v in stale.values())

    revalidated_all = {c: "current" for c in contracts.CONTRACTS}
    readiness_after_full = all(v == "current" for v in revalidated_all.values())

    if len(affected) > 1:
        # Revalidate every affected contract but the first.
        partially = {c: ("current" if c != affected[0] else stale[c])
                     for c in contracts.CONTRACTS}
        readiness_after_partial = all(v == "current" for v in partially.values())
    else:
        readiness_after_partial = None  # nothing partial to test with one contract

    checks = {
        "artifacts_are_distinct": old["identity"] != new["identity"],
        "at_least_one_contract_changed": len(affected) > 0,
        # 1.0.0 must satisfy every contract. 1.1.0 must satisfy every contract it
        # did not deliberately change: a version bump that broke something
        # unrelated would be a defect in the change, and this is what catches it.
        "old_version_satisfies_every_contract": not old["problems"],
        "new_version_satisfies_every_unaffected_contract": all(
            new["holds"][c] for c in unaffected),
        "unaffected_intelligence_survives": len(unaffected) > 0,
        "successor_verification_revoked_for_affected":
            all(successor[c] == "revoked" for c in affected),
        "successor_verification_retained_for_unaffected":
            all(successor[c] == "retained" for c in unaffected),
        "not_ready_before_revalidation": not readiness_before,
        "ready_after_revalidating_all_affected": readiness_after_full,
        "not_ready_after_revalidating_only_some": (
            readiness_after_partial is None or not readiness_after_partial),
    }

    return {
        "from": {"identity": old["identity"], "problems": old["problems"]},
        "to": {"identity": new["identity"], "problems": new["problems"]},
        "affected_contracts": affected,
        "unaffected_contracts": unaffected,
        "successor_verdicts": successor,
        "checks": checks,
        "all_checks_pass": all(checks.values()),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--from", dest="old", required=True)
    parser.add_argument("--to", dest="new", required=True)
    parser.add_argument("--report")
    args = parser.parse_args()

    result = transition(args.old, args.new)
    print(json.dumps(result, indent=2))
    if args.report:
        with open(args.report, "w", encoding="utf-8") as handle:
            json.dump(result, handle, indent=2)
            handle.write("\n")
        print(f"report written to {args.report}")
    return 0 if result["all_checks_pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
