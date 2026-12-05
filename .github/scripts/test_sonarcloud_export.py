import unittest
from sonarcloud_export import pages, chunks, ApiError, required_reports_available, METRICS


class ExportTests(unittest.TestCase):
    def test_all_pages(self):
        calls = []
        def fetch(endpoint, params):
            calls.append(params["p"])
            return {"paging": {"total": 205, "pageSize": 100},
                    "issues": [params["p"]]}
        result, complete = pages(fetch, "issues/search", {"componentKeys": "sample"})
        self.assertEqual(calls, [1, 2, 3])
        self.assertEqual(len(result), 3)
        self.assertTrue(complete)

    def test_result_cap_is_not_silently_complete(self):
        def fetch(endpoint, params):
            return {"paging": {"total": 250, "pageSize": 100}}
        result, complete = pages(fetch, "issues/search", {}, limit=200)
        self.assertEqual(len(result), 2)
        self.assertFalse(complete)

    def test_missing_paging_fails(self):
        with self.assertRaises(ApiError):
            pages(lambda *_: {}, "issues/search", {})

    def test_core_reports_required_but_optional_errors_allowed(self):
        required = ["project", "branches", "branches/001/quality-gate",
                    "branches/001/issues", "branches/001/security-hotspots"]
        required += ["branches/001/project-measures-" + str(i)
                     for i in range(1, len(list(chunks(METRICS))) + 1)]
        manifest = {"analysed_branches": ["main"],
                    "reports": {key: {"complete": True} for key in required},
                    "errors": [{"report": "metric-history", "error": "HTTP 403"}]}
        self.assertTrue(required_reports_available(manifest))
        manifest["reports"]["branches/001/issues"]["complete"] = False
        self.assertFalse(required_reports_available(manifest))

    def test_no_analysed_branches_is_not_success(self):
        self.assertFalse(required_reports_available({"analysed_branches": []}))

    def test_metric_batches(self):
        self.assertEqual(list(chunks(list(range(31)))), [list(range(15)), list(range(15, 30)), [30]])


if __name__ == "__main__":
    unittest.main()
