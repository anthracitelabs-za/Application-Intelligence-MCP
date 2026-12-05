"""Exercise the real distribution proof against sealed and substituted archives."""
import hashlib
import os
from pathlib import Path
import shutil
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


class DistributionOutputConfinementTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.repo = self.root / "repo"
        (self.repo / "acceptance").mkdir(parents=True)
        shutil.copy2(ROOT / "acceptance" / "verify-bundle.py",
                     self.repo / "acceptance" / "verify-bundle.py")
        self.manifest = {
            "artifacts": {},
            "candidate": {"commit": "candidate-test"},
            "digest": "candidate-digest-test",
        }
        self.plan = {name: {"files": [], "directories": []}
                     for name in distribute.BUNDLES}

    def build_with_test_inputs(self, out):
        with patch.object(distribute, "frozen_manifest", return_value=self.manifest), \
                patch.object(distribute, "composition", return_value=self.plan), \
                patch.object(distribute, "ROOT", str(self.repo)):
            return distribute.build(str(out))

    def test_output_root_refuses_symlinked_parent(self):
        real = self.root / "real"
        real.mkdir()
        linked = self.root / "linked"
        linked.symlink_to(real, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "plain directory"):
            self.build_with_test_inputs(linked / "distribution")
        self.assertFalse((real / "distribution").exists())

    def test_nonempty_output_root_is_preserved(self):
        out = self.root / "distribution"
        out.mkdir()
        marker = out / "keep.txt"
        marker.write_text("original", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "must be empty"):
            self.build_with_test_inputs(out)
        self.assertEqual(marker.read_text(encoding="utf-8"), "original")

    @unittest.skipUnless(os.name != "nt", "POSIX symlink assertion")
    def test_report_creation_never_follows_or_overwrites_existing_symlink(self):
        out = self.root / "distribution"
        target = self.root / "outside-report.json"
        target.write_text("preserve", encoding="utf-8")

        def create_report_link(path, recording_host_flag=False):
            Path(path).mkdir()
            (Path(path) / "distribution.json").symlink_to(target)
            return {
                "candidate": {"commit": "candidate-test"},
                "bundles": {},
                "problems": [],
            }

        with patch.object(distribute, "frozen_manifest", return_value=self.manifest), \
                patch.object(distribute, "reproduction", return_value={"recording_host": True}), \
                patch.object(distribute, "build", side_effect=create_report_link), \
                patch.object(distribute, "ROLE_PROBES", {}), \
                patch.object(distribute.sys, "argv", ["distribute.py", "--out", str(out),
                                                        "--skip-proof"]):
            with self.assertRaises(FileExistsError):
                distribute.main()
        self.assertEqual(target.read_text(encoding="utf-8"), "preserve")


if __name__ == "__main__":
    unittest.main()
