"""Review artifacts cannot silently replace an already reviewed crate."""
import unittest
from prepare_approval_deps import candidate_manifest, compare_registers


class CandidateReviewTests(unittest.TestCase):
    def test_candidate_only_adds_pinned_signature_library(self):
        original = '[package]\nname = "demo"\n\n[dependencies]\nsha2 = "0.10"\n'
        changed = candidate_manifest(original)
        self.assertEqual(changed.replace('ed25519-dalek = { version = "=3.0.0", default-features = false, features = ["fast", "zeroize"] }\n', ''), original)
        with self.assertRaises(ValueError):
            candidate_manifest(changed)

    def test_unchanged_crate_must_match_independent_pin(self):
        old = {'old 1.0': {'archive': 'a', 'content': 'b'}}
        with self.assertRaises(ValueError):
            compare_registers(old, {'old 1.0': {'archive': 'a', 'content': 'x'}})

    def test_added_removed_and_retained_are_explicit(self):
        old = {'old 1.0': {'archive': 'a', 'content': 'b'}, 'removed 1.0': {'archive': 'c', 'content': 'd'}}
        new = {'old 1.0': old['old 1.0'], 'new 1.0': {'archive': 'e', 'content': 'f'}}
        self.assertEqual(compare_registers(old, new), {'added': ['new 1.0'], 'removed': ['removed 1.0'], 'retained': ['old 1.0']})


if __name__ == '__main__':
    unittest.main()
