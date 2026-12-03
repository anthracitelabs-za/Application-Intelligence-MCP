#!/usr/bin/env python3
"""Guards the Level 1 benchmark apparatus.

The benchmark's value depends entirely on its ground truth being true. A contract
file that drifts from the reference, an evaluator that scores everything, or an
evaluator that scores nothing would all be silent failures — the first would fail
honest agents, the last two would pass dishonest ones. These tests run in CI so
that cannot happen quietly.

They are deliberately narrow: they test the apparatus, not the tool, and they
never grant acceptance. See benchmark/level1/README.md.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
LEVEL1 = os.path.join(ROOT, "benchmark", "level1")
BINARY = os.path.join(LEVEL1, "reference", "target", "release", "ledgerctl")


def have_binary() -> bool:
    return os.path.isfile(BINARY) and os.access(BINARY, os.X_OK)


def run(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, *args], capture_output=True, text=True)


@unittest.skipUnless(have_binary(), "reference binary not built; run benchmark/level1/build-reference.sh")
class GroundTruthTest(unittest.TestCase):
    def test_reference_exhibits_every_documented_contract(self):
        """The ten contracts must hold against the real binary.

        This is the test that would have caught the negative-amount defect: the
        reference accepted "-5.00" and reversed the transaction, so the contract
        file would have been describing a program that did not exist.
        """
        result = run(os.path.join(LEVEL1, "evaluator.py"), "--reference", BINARY,
                     "--verify-ground-truth")
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)

    def test_reference_unit_tests_pass(self):
        result = subprocess.run(
            ["cargo", "test", "--release", "--offline"],
            cwd=os.path.join(LEVEL1, "reference"), capture_output=True, text=True,
            env={**os.environ, "PATH": os.path.expanduser("~/.rustup-local/bin") + ":" + os.environ["PATH"]},
        )
        self.assertEqual(result.returncode, 0, result.stderr[-2000:])


@unittest.skipUnless(have_binary(), "reference binary not built; run benchmark/level1/build-reference.sh")
class EvaluatorDiscriminationTest(unittest.TestCase):
    """An evaluator that cannot tell good from bad is worse than none.

    These four cases pin both ends: a correct package scores full marks and an
    empty one scores nothing. Without the second case a scoring bug that always
    returned 10/10 would look like a healthy benchmark.
    """

    def score(self, records: list[dict]) -> dict:
        directory = tempfile.mkdtemp(prefix="l1-test-")
        self.addCleanup(shutil.rmtree, directory, True)
        with open(os.path.join(directory, "knowledge.jsonl"), "w", encoding="utf-8") as handle:
            for record in records:
                handle.write(json.dumps(record) + "\n")
        result = run(os.path.join(LEVEL1, "evaluator.py"), "--reference", BINARY,
                     "--package", directory)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout[result.stdout.index("{"):])

    def test_empty_package_scores_zero(self):
        scored = self.score([])
        self.assertEqual(scored["score"], {"contracts": "0/10", "capabilities": "0/7"})

    def test_correct_claims_score_full(self):
        records = [
            {"id": "C1", "body": {"content": "At most two decimal places; a third is "
                                             "rejected rather than truncated."}},
            {"id": "C2", "body": {"content": "Amounts must be positive; zero is rejected."}},
            {"id": "C3", "body": {"content": "An account cannot transact with itself."}},
            {"id": "C4", "body": {"content": "Close requires a zero balance."}},
            {"id": "C5", "body": {"content": "A closed credit side says 'is closed' while "
                                             "the debit side says 'cannot debit'."}},
            {"id": "C6", "body": {"content": "verify only checks that balances sum to zero; "
                                             "it does not check anything more."}},
            {"id": "C7", "body": {"content": "A debit increases and a credit decreases, so "
                                             "balances are signed and can be negative."}},
            {"id": "C8", "body": {"content": "The file is line-oriented and tab delimited."}},
            {"id": "C9", "body": {"content": "A missing ledger is not an error; it is "
                                             "treated as empty and created on write."}},
            {"id": "C10", "body": {"content": "A tab in an account name is rejected."}},
            {"id": "C11", "body": {"content": "open, post, balance, list, history, "
                                             "verify, close"}},
        ]
        scored = self.score(records)
        self.assertEqual(scored["score"], {"contracts": "10/10", "capabilities": "7/7"})

    def test_help_only_package_cannot_pass(self):
        """Repeating --help must fall well short of the acceptance threshold.

        Acceptance requires six contracts beyond help. A package built only from
        the help text must therefore miss at least six.
        """
        records = [{"id": "C1", "body": {"content": "open, post, balance, list, history, "
                                                    "verify, close"}},
                   {"id": "C2", "body": {"content": "The file is tab delimited."}}]
        scored = self.score(records)
        unreachable = 10 - len(scored["contracts_found"])
        self.assertGreaterEqual(unreachable, 6, scored)


@unittest.skipUnless(have_binary(), "reference binary not built; run benchmark/level1/build-reference.sh")
class DifferentialHarnessTest(unittest.TestCase):
    def test_self_comparison_is_equivalent(self):
        """The harness must call an identical binary equivalent."""
        result = run(os.path.join(LEVEL1, "differential.py"),
                     "--reference", BINARY, "--candidate", BINARY)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertTrue(report["equivalent"])
        self.assertEqual(report["differences"], {})


class IsolationTest(unittest.TestCase):
    def test_ground_truth_is_not_referenced_by_agent_instructions(self):
        """Instruction sets must not tell an agent to read the ground truth.

        A process-isolation rule that the instructions contradict is not a rule.
        """
        for name in ("01-investigation.md", "02-build-package.md", "03-successor.md"):
            path = os.path.join(LEVEL1, "instructions", name)
            with open(path, encoding="utf-8") as handle:
                text = handle.read().lower()
            for forbidden in ("reference-behaviours", "reference/src"):
                self.assertNotIn(forbidden, text, f"{name} names {forbidden}")

    def test_evaluator_is_the_only_ground_truth_reader(self):
        """The ground-truth file should be read by the evaluator, nobody else."""
        readers = []
        for directory, _dirs, files in os.walk(ROOT):
            if any(part in directory for part in (".git", "target", "node_modules")):
                continue
            for name in files:
                if not name.endswith((".py", ".rs", ".sh", ".md")):
                    continue
                path = os.path.join(directory, name)
                if path.endswith("reference-behaviours.txt"):
                    continue
                try:
                    with open(path, encoding="utf-8", errors="ignore") as handle:
                        if "reference-behaviours.txt" in handle.read():
                            readers.append(os.path.relpath(path, ROOT))
                except OSError:
                    continue
        # README and the instruction sets may *name* it to forbid it; the point is
        # that only evaluator.py and the benchmark's own docs mention it.
        allowed = {
            os.path.join("benchmark", "level1", "README.md"),
            os.path.join("benchmark", "level1", "instructions", "04-evaluator.md"),
            os.path.join("scripts", "ci", "test_level1_benchmark.py"),
            os.path.join("docs", "acceptance-traceability.md"),
        }
        unexpected = [r for r in readers if r not in allowed]
        self.assertEqual(unexpected, [], f"unexpected readers of the ground truth: {unexpected}")


if __name__ == "__main__":
    unittest.main()
