#!/usr/bin/env python3
"""Regression tests for synthetic profile validation and provenance binding."""

import importlib.util
import json
import math
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "performance" / "validate.py"
SPEC = importlib.util.spec_from_file_location("performance_validate", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
validator = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(validator)


def sample_report():
    return {
        "schema": "application-intelligence/benchmark@1",
        "kind": "synthetic characterisation",
        "not_acceptance": "Generated graph only; not acceptance.",
        "seed": 2709438686,
        "environment": {"os": "linux", "arch": "x86_64", "profile": "release"},
        "results": [
            {
                "records": size,
                "relationships": size - 1,
                "ingest_ms": 1.0,
                "traversal_ms": 2.0,
                "search_ms": 3.0,
                "coverage_ms": 4.0,
                "validate_ms": 5.0,
                "revalidate_ms": 0.1,
                "export_ms": 6.0,
                "database_bytes": size * 100,
                "artifact_bytes": size * 120,
                "export_bytes": size * 50,
            }
            for size in validator.EXPECTED_SIZES
        ],
    }


class ProfileValidationTests(unittest.TestCase):
    def test_accepts_the_fixed_profile_workload(self):
        rows = validator.validate_report(sample_report())
        self.assertEqual([row["records"] for row in rows], [10_000, 20_000, 30_000])

    def test_rejects_wrong_or_missing_sizes(self):
        report = sample_report()
        report["results"].pop()
        with self.assertRaisesRegex(ValueError, "expected exactly"):
            validator.validate_report(report)

    def test_rejects_nonfinite_measurements(self):
        report = sample_report()
        report["results"][0]["export_ms"] = math.inf
        with self.assertRaisesRegex(ValueError, "finite"):
            validator.validate_report(report)

    def test_rejects_reports_that_omit_non_acceptance_disclaimer(self):
        report = sample_report()
        report["not_acceptance"] = ""
        with self.assertRaisesRegex(ValueError, "not acceptance"):
            validator.validate_report(report)

    def test_cli_surfaces_a_validation_failure_as_an_action_annotation(self):
        with tempfile.TemporaryDirectory() as directory:
            report_path = Path(directory) / "results.json"
            report = sample_report()
            report["results"].pop()
            report_path.write_text(json.dumps(report), encoding="utf-8")
            result = subprocess.run(
                [
                    sys.executable,
                    str(SCRIPT),
                    str(report_path),
                    "--revision",
                    "a" * 40,
                    "--provenance",
                    str(Path(directory) / "provenance.json"),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(result.returncode, 1)
            self.assertIn("::error title=Performance profile validation::", result.stderr)
            self.assertIn("expected exactly", result.stderr)

    def test_cli_records_measurements_and_provenance_in_workflow_summary(self):
        with tempfile.TemporaryDirectory() as directory:
            report_path = Path(directory) / "results.json"
            summary_path = Path(directory) / "summary.md"
            provenance_path = Path(directory) / "provenance.json"
            report_path.write_text(json.dumps(sample_report()), encoding="utf-8")
            environment = os.environ.copy()
            environment["GITHUB_STEP_SUMMARY"] = str(summary_path)
            result = subprocess.run(
                [
                    sys.executable,
                    str(SCRIPT),
                    str(report_path),
                    "--revision",
                    "b" * 40,
                    "--provenance",
                    str(provenance_path),
                ],
                capture_output=True,
                text=True,
                check=False,
                env=environment,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            summary = summary_path.read_text(encoding="utf-8")
            self.assertIn("| 10000 |", summary)
            self.assertIn("| 20000 |", summary)
            self.assertIn("| 30000 |", summary)
            self.assertIn("not acceptance", summary)
            self.assertIn("::notice title=Synthetic performance 10000::", result.stdout)
            self.assertIn("::notice title=Synthetic performance 20000::", result.stdout)
            self.assertIn("::notice title=Synthetic performance 30000::", result.stdout)
            provenance = json.loads(provenance_path.read_text(encoding="utf-8"))
            self.assertEqual(provenance["revision"], "b" * 40)

    def test_provenance_binds_exact_report_bytes_and_full_revision(self):
        with tempfile.TemporaryDirectory() as directory:
            report_path = Path(directory) / "results.json"
            report_path.write_text(json.dumps(sample_report()), encoding="utf-8")
            provenance = validator.bind_provenance(
                report_path, "a" * 40, validator.validate_report(sample_report())
            )
            self.assertEqual(provenance["revision"], "a" * 40)
            self.assertEqual(
                provenance["report_sha256"],
                validator.hashlib.sha256(report_path.read_bytes()).hexdigest(),
            )
            self.assertFalse(provenance["acceptance"])
            with self.assertRaisesRegex(ValueError, "full 40-character"):
                validator.bind_provenance(report_path, "deadbeef", [])


if __name__ == "__main__":
    unittest.main(verbosity=2)
