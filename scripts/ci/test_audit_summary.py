#!/usr/bin/env python3
"""The audit verdict must fail on vulnerabilities and pass on information.

`cargo audit --deny warnings` failed on yanked and unmaintained crates the same
way it failed on a real vulnerability, so the verdict carried no information. This
tests the replacement policy in both directions.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "audit-summary.py")


def advisory(identifier: str, informational: str | None) -> dict:
    return {
        "advisory": {"id": identifier, "title": "t", "informational": informational},
        "package": {"name": "demo", "version": "1.0.0"},
    }


def report(entries: list[dict], kinds: dict[str, str], yanked: int = 0) -> dict:
    """Builds the shape `cargo audit --json` emits."""
    vulnerabilities: dict = {"found": bool(entries), "count": len(entries), "list": entries}
    for kind, informational in kinds.items():
        vulnerabilities[kind] = {
            "found": any(e["advisory"]["informational"] == informational for e in entries),
            "count": sum(1 for e in entries if e["advisory"]["informational"] == informational),
            "informational": informational,
        }
    return {
        "vulnerabilities": vulnerabilities,
        "warnings": {"yanked": yanked} if yanked else {},
    }


class AuditVerdict(unittest.TestCase):
    def run_verdict(self, payload: dict) -> subprocess.CompletedProcess[str]:
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as handle:
            json.dump(payload, handle)
            path = handle.name
        try:
            return subprocess.run(
                [sys.executable, SCRIPT, path], capture_output=True, text=True
            )
        finally:
            os.unlink(path)

    def test_a_clean_tree_passes(self) -> None:
        result = self.run_verdict(report([], {"unsound": "unsound"}))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("no vulnerable or unsound crate", result.stdout)

    def test_a_vulnerability_fails(self) -> None:
        payload = report([advisory("RUSTSEC-2026-0459", None)], {"unsound": "unsound"})
        result = self.run_verdict(payload)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("RUSTSEC-2026-0459", result.stdout)
        self.assertIn("::error::", result.stdout)

    def test_an_unsound_crate_fails(self) -> None:
        payload = report([advisory("RUSTSEC-2026-0001", "unsound")], {"unsound": "unsound"})
        result = self.run_verdict(payload)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("RUSTSEC-2026-0001", result.stdout)

    def test_an_unmaintained_crate_is_reported_not_fatal(self) -> None:
        payload = report(
            [advisory("RUSTSEC-2026-0002", "unmaintained")], {"unmaintained": "unmaintained"}
        )
        result = self.run_verdict(payload)
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn("RUSTSEC-2026-0002", result.stdout)
        self.assertIn("not fatal", result.stdout)

    def test_a_yanked_release_is_reported_not_fatal(self) -> None:
        result = self.run_verdict(report([], {"unsound": "unsound"}, yanked=1))
        self.assertEqual(result.returncode, 0)
        self.assertIn("yanked: 1", result.stdout)

    def test_a_vulnerability_beside_an_unmaintained_crate_still_fails(self) -> None:
        payload = report(
            [
                advisory("RUSTSEC-2026-0459", None),
                advisory("RUSTSEC-2026-0002", "unmaintained"),
            ],
            {"unmaintained": "unmaintained", "unsound": "unsound"},
        )
        result = self.run_verdict(payload)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("RUSTSEC-2026-0459", result.stdout)


if __name__ == "__main__":
    unittest.main()
