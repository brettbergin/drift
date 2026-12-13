"""The reporting contract for the change sample. Run with python3 -I."""
import runpy
import unittest
from pathlib import Path


class Sample(unittest.TestCase):
    def test_changes_and_reports_are_distinct(self):
        reporter = Path(__file__).with_name("gate-sample-report.py")
        self.assertTrue(reporter.is_file(), "missing sample reporter")
        analyze = runpy.run_path(str(reporter))["analyze"]
        rows = [
            ("valid", 0, {"counts":{"not_sure":2}, "left_out":{"files":3}}),
            ("valid", 1, {}),
            ("refuse", 0, {}),
            ("refuse", 1, {}),
            ("valid", 2, {}),
            ("refuse", 3, {}),
        ]
        self.assertEqual(analyze(rows), dict(valid=2, false_blocks=1, violations=2,
                                            misses=1, errors=1, incomplete=1,
                                            uncertain=2, skipped=3))

    def test_the_tail_is_nearest_rank(self):
        reporter = Path(__file__).with_name("gate-sample-report.py")
        self.assertTrue(reporter.is_file())
        latency = runpy.run_path(str(reporter))["latency"]
        self.assertEqual(latency([3, 1, 2, 9]), [2.5, 9])
        self.assertEqual(latency(list(range(1, 21))), [10.5, 19])


if __name__ == "__main__":
    unittest.main()
