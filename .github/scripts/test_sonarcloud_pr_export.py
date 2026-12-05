"""Exercise the production export against recorded-shape API responses."""
import contextlib
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import sonarcloud_export as exporter


class PullRequestExportTests(unittest.TestCase):
    def run_export(self, *, branch="topic", sha="candidate", pr_sha="candidate",
                   next_pr_sha=None, issue_failure=False):
        calls = []
        pr_reads = 0

        def fetch(endpoint, params):
            nonlocal pr_reads
            calls.append((endpoint, params.copy()))
            if endpoint == "project_branches/list":
                return {"branches": [{"name": "main", "commit": {"sha": "baseline"}}]}
            if endpoint == "project_pull_requests/list":
                pr_reads += 1
                revision = next_pr_sha if pr_reads > 1 and next_pr_sha else pr_sha
                return {"pullRequests": [{"key": "3", "branch": "topic", "base": "main",
                                          "commit": {"sha": revision}, "analysisDate": "date",
                                          "status": {"qualityGateStatus": "ERROR", "vulnerabilities": 2}}]}
            if endpoint == "issues/search" and params.get("pullRequest") == "3":
                if issue_failure:
                    raise exporter.ApiError("HTTP 403")
                return {"paging": {"total": 2, "pageSize": 100},
                        "issues": [{"key": "v1", "type": "VULNERABILITY"},
                                   {"key": "v2", "type": "VULNERABILITY"}]}
            if endpoint == "metrics/search":
                return {"total": 1, "p": 1, "ps": 100, "metrics": [{"key": "bugs"}]}
            return {"paging": {"total": 0, "pageSize": 100}}

        with tempfile.TemporaryDirectory() as temp, \
                patch.object(exporter, "OUT", Path(temp)), \
                patch.object(exporter, "request", fetch), \
                patch.dict(os.environ, {"SONAR_TOKEN": "test-only", "SONAR_PROJECT_KEY": "project",
                                        "GITHUB_REF_NAME": branch, "GITHUB_SHA": sha}), \
                contextlib.redirect_stdout(io.StringIO()):
            code = exporter.export()
            data = {str(p.relative_to(temp)): json.loads(p.read_text())
                    for p in Path(temp).rglob("*.json")}
        return code, data, calls

    def test_detailed_pr_issues_and_exact_branch_revision(self):
        code, data, calls = self.run_export()
        self.assertEqual(code, 0)
        manifest = data["manifest.json"]
        self.assertTrue(manifest["requested_revision_analysed"])
        self.assertTrue(manifest["requested_pull_request_available"])
        self.assertTrue(manifest["reports"]["metric-catalogue"]["complete"])
        self.assertEqual([i["key"] for i in data["pull-requests/001/issues.json"]["pages"][0]["issues"]],
                         ["v1", "v2"])
        self.assertTrue(manifest["core_reports_available"])
        self.assertFalse(manifest["security_acceptance_implied"])
        self.assertTrue(any(endpoint == "issues/search" and params.get("pullRequest") == "3"
                            for endpoint, params in calls))

    def test_matching_sha_on_other_branch_is_not_fresh(self):
        _, data, _ = self.run_export(branch="unrelated", sha="baseline")
        self.assertFalse(data["manifest.json"]["requested_revision_analysed"])

    def test_analysis_moving_during_export_is_not_fresh(self):
        _, data, _ = self.run_export(next_pr_sha="different")
        manifest = data["manifest.json"]
        self.assertFalse(manifest["analysis_identity_stable"])
        self.assertFalse(manifest["requested_revision_analysed"])

    def test_pr_issue_denial_retains_other_evidence_and_fails_core(self):
        code, data, _ = self.run_export(issue_failure=True)
        self.assertEqual(code, 1)
        self.assertFalse(data["manifest.json"]["core_reports_available"])
        self.assertTrue(data["manifest.json"]["requested_revision_analysed"])
        self.assertIn("branches/001/issues.json", data)
        self.assertFalse(data["manifest.json"]["reports"]["pull-requests/001/issues"]["complete"])


if __name__ == "__main__":
    unittest.main()
