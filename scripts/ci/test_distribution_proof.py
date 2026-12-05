"""Exercise the real distribution proof against sealed and substituted archives."""
import hashlib
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "acceptance"))
import distribute


class DistributionProofTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.marker = self.root / "executed"
        self.archive = self.root / "investigation-agent.zip"
        probes = {"investigation-agent": [("test probe", [sys.executable, "probe.py"], 0)]}
        replacement = patch.object(distribute, "ROLE_PROBES", probes)
        replacement.start()
        self.addCleanup(replacement.stop)

    def write(self, code):
        with zipfile.ZipFile(self.archive, "w") as bundle:
            bundle.writestr("probe.py", code)

    def report(self):
        return {"bundles": {"investigation-agent": {
            "sha256": hashlib.sha256(self.archive.read_bytes()).hexdigest(),
        }}, "problems": []}

    def marker_code(self):
        return f"from pathlib import Path; Path({str(self.marker)!r}).write_text('ran')"

    def test_replaced_archive_is_not_executed(self):
        self.write("pass")
        report = self.report()
        self.write(self.marker_code())
        distribute.prove(str(self.root), report)
        self.assertFalse(self.marker.exists(), "substituted archive code executed")
        self.assertTrue(any("SHA-256 mismatch" in problem for problem in report["problems"]))

    def test_verified_probe_does_not_inherit_credentials(self):
        self.write("import os; assert 'AI_PROOF_TEST_SECRET' not in os.environ; " + self.marker_code())
        report = self.report()
        with patch.dict(os.environ, {"AI_PROOF_TEST_SECRET": "fixture-not-a-real-secret"}):
            distribute.prove(str(self.root), report)
        self.assertTrue(self.marker.exists(), report["problems"])
        self.assertEqual(report["problems"], [])
        self.assertEqual(report["bundles"]["investigation-agent"]["probes"][0]["result"], "pass")

    def test_known_bad_candidate_is_not_executed(self):
        self.write(self.marker_code())
        report = self.report()
        report["problems"].append("candidate identity mismatch")
        distribute.prove(str(self.root), report)
        self.assertFalse(self.marker.exists(), "known invalid candidate executed")


if __name__ == "__main__":
    unittest.main()
