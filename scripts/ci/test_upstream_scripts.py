#!/usr/bin/env python3
"""AUD-025: a live upstream check must not report success when it was skipped.

The original defect was not that verify-unwind.sh could not run the upstream scanner —
it was that when it could not, it printed a notice and then exited 0 with the word
"passed". A skipped check and a passing check were indistinguishable to CI.

These tests read the script rather than running it, because the failure they guard
against is structural: which branch owns the success line.
"""

from __future__ import annotations

import os
import re
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


class UnwindVerification(unittest.TestCase):
    def setUp(self) -> None:
        path = os.path.join(ROOT, "scripts", "upstream", "verify-unwind.sh")
        with open(path, encoding="utf-8") as handle:
            self.script = handle.read()

    def test_fixture_and_live_checks_are_separate(self) -> None:
        """The two claims must be reported apart so neither can stand in for the other."""
        self.assertIn("check 1/2: fixture regression", self.script)
        self.assertIn("check 2/2: live integration", self.script)

    def test_a_missing_prerequisite_fails_the_script(self) -> None:
        """A skipped live check is a failure, not a note."""
        for prerequisite in ("node", "pnpm", "upstream/unwind"):
            self.assertRegex(
                self.script,
                rf'blocked "[^"]*{re.escape(prerequisite)}',
                f"a missing {prerequisite} must call blocked()",
            )
        self.assertIn("blocked() {", self.script)
        self.assertRegex(
            self.script,
            r"blocked\(\) \{[\s\S]*?exit 1",
            "blocked() must exit non-zero",
        )

    def test_no_unconditional_success_after_a_skip(self) -> None:
        """The old shape: `else echo ...skipped; fi` followed by a success line."""
        self.assertNotIn("fixture parity verified by the Rust test", self.script)
        # The only place "passed" appears must be reachable only after the live check.
        passed = [m.start() for m in re.finditer(r"Unwind verification passed", self.script)]
        self.assertEqual(len(passed), 1, "there must be exactly one success line")
        live_compare = self.script.index("Live Unwind scan agrees")
        self.assertGreater(
            passed[0],
            live_compare,
            "the success line must come after the live comparison, not before a skip",
        )

    def test_the_pinned_revision_is_checked(self) -> None:
        self.assertIn("upstream.lock.json", self.script)
        self.assertIn("expected_revision", self.script)
        self.assertIn("actual_revision", self.script)

    def test_the_comparison_is_field_by_field(self) -> None:
        """Comparing only paths is what let a placeholder manifest pass."""
        self.assertIn("VOLATILE", self.script)
        self.assertIn("generatedAt", self.script)
        self.assertIn("gitCommitHash", self.script)
        self.assertIn("differences", self.script)

    def test_ci_installs_pnpm(self) -> None:
        path = os.path.join(ROOT, ".github", "workflows", "ci.yml")
        with open(path, encoding="utf-8") as handle:
            workflow = handle.read()
        self.assertIn("pnpm/action-setup", workflow)
        self.assertRegex(workflow, r"pnpm/action-setup@v4[\s\S]*?version: 9\.")


class FixtureVocabularyTest(unittest.TestCase):
    """The Rust inline fixture must use the same vocabulary as the real scanner.

    `src/integrations/unwind.rs` carries a hand-written manifest for its unit
    tests. It once said `rebuildLayer: "service"`, a value the pinned scanner never
    emits, so the test was checking a shape that could not occur in practice. This
    guard compares the two directly.
    """

    ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

    def test_rebuild_layers_match_the_real_scan(self):
        manifest_path = os.path.join(self.ROOT, "fixtures", "unwind", "scan-manifest.json")
        source_path = os.path.join(self.ROOT, "src", "integrations", "unwind.rs")
        if not (os.path.exists(manifest_path) and os.path.exists(source_path)):
            self.skipTest("fixture or source absent")

        with open(manifest_path, encoding="utf-8") as handle:
            real = set(re.findall(r'"rebuildLayer"\s*:\s*"([^"]+)"', handle.read()))
        with open(source_path, encoding="utf-8") as handle:
            inline = set(re.findall(r'"rebuildLayer"\s*:\s*"([^"]+)"', handle.read()))

        self.assertTrue(real, "no rebuildLayer values in the real scan manifest")
        unknown = inline - real
        self.assertEqual(
            unknown, set(),
            f"inline fixture uses rebuildLayer values the real scanner never emits: {unknown}",
        )


if __name__ == "__main__":
    unittest.main()
