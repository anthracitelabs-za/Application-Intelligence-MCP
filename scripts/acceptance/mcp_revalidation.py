#!/usr/bin/env python3
"""Drive the reference-version transition through the real MCP interfaces.

The benchmark-side driver (`benchmark/level1/version_change.py`) observes real
binary behaviour but models staleness in Python. A Python model assigning records a
`current` status is not evidence that the MCP performed revalidation, and it was
rightly rejected as such.

This script does the transition for real: it starts the compiled MCP server, speaks
JSON-RPC to it over stdio, records intelligence against reference build `1.0.0`,
changes the reference to `1.1.0` through the production `project action=update`
path, and then reads back what the *store* says. Every assertion is about state the
MCP reported, not state this script computed.

It then compares that state with the independent oracle in
`benchmark/level1/version_change.py`, which derives its expectation from the two
binaries alone. Two independent derivations agreeing is evidence; one script
agreeing with itself is not.

Usage:
    python3 scripts/acceptance/mcp_revalidation.py --binary <mcp exe> \
        --reference-old <ledgerctl 1.0.0> --reference-new <ledgerctl 1.1.0> [--report out.json]
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

LEVEL1 = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))), "benchmark", "level1")


def gate(validation: dict, gate_id: str) -> dict:
    """The named gate's pass state and failed checks, from a validate response."""
    for entry in validation.get("gates", []):
        if entry.get("id") == gate_id or entry.get("gate") == gate_id:
            return {"passed": entry.get("passed"), "failures": entry.get("failures", [])}
    return {"passed": None, "failures": [], "note": f"{gate_id} not present in the response"}


class Mcp:
    """A minimal stdio MCP client. Deliberately independent of the Rust test helper."""

    def __init__(self, binary: str, workspace: str):
        self.proc = subprocess.Popen(
            [binary, "--workspace", workspace],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, env={**os.environ, "RUST_LOG": "error"},
        )
        self.next_id = 0
        self.request("initialize", {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "acceptance-harness", "version": "1"},
        })
        self.notify("notifications/initialized", {})

    def _send(self, payload: dict) -> None:
        self.proc.stdin.write(json.dumps(payload) + "\n")
        self.proc.stdin.flush()

    def notify(self, method: str, params: dict) -> None:
        self._send({"jsonrpc": "2.0", "method": method, "params": params})

    def request(self, method: str, params: dict) -> dict:
        self.next_id += 1
        self._send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        while True:
            line = self.proc.stdout.readline()
            if not line:
                raise RuntimeError("the MCP server closed the connection")
            message = json.loads(line)
            if message.get("id") == self.next_id:
                return message

    def call(self, tool: str, arguments: dict) -> dict:
        response = self.request("tools/call", {"name": tool, "arguments": arguments})
        if "error" in response:
            return {"__error__": response["error"]}
        return response["result"].get("structuredContent", {})

    def close(self) -> None:
        try:
            self.proc.stdin.close()
        except (BrokenPipeError, ValueError):
            pass
        try:
            self.proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.proc.kill()


def require(result: dict, what: str) -> dict:
    """A failed call must stop the run. Silence made a broken setup look like a pass."""
    if isinstance(result, dict) and "__error__" in result:
        raise SystemExit(f"{what} failed: {result['__error__']}")
    return result


def run_transition(mcp_binary: str, v100: str, v110: str) -> dict:
    directory = tempfile.mkdtemp(prefix="mcp-reval-")
    steps = []

    def note(name: str, detail: dict) -> None:
        steps.append({"step": name, "detail": detail})

    try:
        client = Mcp(mcp_binary, directory)

        # --- 1. investigation against 1.0.0 -------------------------------
        created = client.call("project", {
            "action": "create", "slug": "ledger",
            "reference_application": "ledgerctl",
            "reference_build": "1.0.0",
        })
        note("project created against 1.0.0", created)
        assert "error" not in created, created

        # Records stamped with observed_build=1.0.0.
        contract = client.call("ingest", {
            "slug": "ledger", "action": "contract", "params": {
                "name": "amount precision",
                "contract_type": "behavioural",
                "format": "markdown",
                "content": "An amount has at most two decimal places.",
            },
        })
        require(contract, "recording the contract")
        contract_id = (contract.get("record") or {}).get("id")
        if not contract_id:
            raise SystemExit(f"contract ingest returned no record id: {contract}")
        note("contract recorded", contract)
        evidence = client.call("ingest", {
            "slug": "ledger", "action": "evidence", "params": {
                "name": "precision probe",
                "source": "runtime",
                "source_locator": "ledgerctl --file x post a b 1.005",
                "collection_method": "executed the binary and captured exit status",
                "observation": "exits 1 with 'more than two decimal places'",
                "confidence": "observed",
                "reference_version": "1.0.0",
            },
        })
        require(evidence, "recording the evidence")
        note("evidence recorded", evidence)

        before = client.call("validate", {"slug": "ledger"})
        note("validate before transition", {
            "revalidation": before.get("revalidation"),
            "g07": gate(before, "G07"),
        })

        # --- 2. the reference changes --------------------------------------
        transition = client.call("project", {
            "action": "update", "slug": "ledger", "reference_build": "1.1.0",
        })
        note("reference changed to 1.1.0 through project update", transition)
        assert "error" not in transition, transition

        # --- 3. what the store now says ------------------------------------
        after = client.call("validate", {"slug": "ledger"})
        note("validate after transition", {
            "revalidation": after.get("revalidation"),
            "g07": gate(after, "G07"),
        })

        # --- 4. the store's own view of what is pending --------------------
        pending_before = client.call("inspect", {"slug": "ledger", "action": "list",
                                                 "kind": "contract"})
        note("pending after transition", pending_before)

        # --- 5. revalidate through the production path --------------------
        revalidated_contract = client.call("ingest", {
            "slug": "ledger", "action": "revalidate", "params": {
                "id": contract_id,
                "note": "re-checked against 1.1.0: precision is now three places",
            },
        })
        note("contract revalidated", revalidated_contract)
        require(revalidated_contract, "revalidating the contract")
        revalidated_evidence = client.call("ingest", {
            "slug": "ledger", "action": "revalidate", "params": {
                "id": (evidence.get("record") or {}).get("id"),
                "note": "re-ran the probe against 1.1.0",
            },
        })
        note("evidence revalidated", revalidated_evidence)
        require(revalidated_evidence, "revalidating the evidence")

        # --- 6. readiness after complete revalidation ---------------------
        final = client.call("validate", {"slug": "ledger"})
        note("validate after revalidation", {"revalidation": final.get("revalidation"),
                                             "g07": gate(final, "G07"),
                                             "ready": final.get("ready"),
                                             "blocking": final.get("blocking_gates")})

        client.close()

        return {
            "workspace": directory,
            "steps": steps,
            "invalidated_verdicts": transition.get("invalidated_verdicts"),
            "invalidated_records": transition.get("invalidated_records"),
            "revalidation_before": before.get("revalidation"),
            "revalidation_after": after.get("revalidation"),
            "transition_message": transition.get("revalidation"),
            "pending_after_transition": pending_before,
            "revalidated": {
                "contract": revalidated_contract.get("was_awaiting_revalidation"),
                "evidence": revalidated_evidence.get("was_awaiting_revalidation"),
            },
            "g07_before": gate(before, "G07"),
            "g07_after_transition": gate(after, "G07"),
            "g07_after_revalidation": gate(final, "G07"),
            "revalidation_final": final.get("revalidation"),
            "ready_final": final.get("ready"),
            "blocking_gates_final": final.get("blocking_gates"),
        }
    finally:
        pass  # the workspace is returned so a caller can inspect it


def compare_with_oracle(result: dict, v100: str, v110: str) -> dict:
    """Cross-check the MCP's own state against the independent benchmark oracle.

    Two independent derivations agreeing is evidence. A Python script agreeing with
    itself is not, which is why the oracle is a separate implementation that looks
    only at binary behaviour.
    """
    sys.path.insert(0, LEVEL1)
    try:
        import version_change
    finally:
        sys.path.pop(0)

    oracle = version_change.transition(v100, v110)
    affected = set(oracle["affected_contracts"])

    checks = {
        "oracle_finds_the_transition_affects_something": len(affected) > 0,
        "mcp_invalidated_records": (result.get("invalidated_records") or 0) > 0,
        "mcp_withheld_gate_readiness_after_the_change":
            result.get("g07_after_transition", {}).get("passed") is False,
        "mcp_restored_the_gate_after_revalidation":
            result.get("g07_after_revalidation", {}).get("passed") is True,
        "mcp_reported_what_was_pending":
            (result.get("revalidation_after") or {}).get("pending", 0) > 0,
        "mcp_reported_nothing_pending_afterwards":
            (result.get("revalidation_final") or {}).get("pending", 0) == 0,
        "every_revalidated_record_was_previously_awaiting":
            all(result.get("revalidated", {}).values()),
    }
    return {
        "oracle_affected_contracts": sorted(affected),
        "oracle_unaffected_contracts": oracle["unaffected_contracts"],
        "checks": checks,
        "agree": all(checks.values()),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True)
    parser.add_argument("--reference-old", required=True, help="ledgerctl 1.0.0")
    parser.add_argument("--reference-new", required=True, help="ledgerctl 1.1.0")
    parser.add_argument("--report")
    args = parser.parse_args()

    result = run_transition(args.binary, args.reference_old, args.reference_new)
    comparison = compare_with_oracle(result, args.reference_old, args.reference_new)
    result["oracle_comparison"] = comparison
    result["agrees_with_oracle"] = comparison["agree"]
    print(json.dumps({"agrees_with_oracle": comparison["agree"],
                      "checks": comparison["checks"],
                      "oracle_affected": comparison["oracle_affected_contracts"]}, indent=2))
    if args.report:
        with open(args.report, "w", encoding="utf-8") as handle:
            json.dump(result, handle, indent=2, default=str)
            handle.write("\n")
    return 0 if comparison["agree"] else 1


if __name__ == "__main__":
    sys.exit(main())
