"""Only invented observations in temporary, private folders."""
from datetime import date, timedelta
import json
from pathlib import Path
import tempfile
import unittest

import pilot


class Study(unittest.TestCase):
    today = date(2026, 12, 1)

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name) / "study"
        pilot.initialize(self.folder)

    def put(self, index, record):
        (self.folder / f"T{index}.json").write_text(json.dumps(record))

    def report(self):
        return pilot.aggregate(self.folder, self.today)

    def enrolled(self):
        data = pilot.blank()
        data.update(consent=True, independent=True, enrolled="2026-11-01",
                    review_on="2026-12-01", problem="PRIVATE", rule="PRIVATE",
                    useful_catch="PRIVATE", help_minutes=0)
        return data

    def test_empty_and_private(self):
        self.assertEqual(self.folder.stat().st_mode & 0o777, 0o700)
        for path in self.folder.iterdir():
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)
        with self.assertRaises(FileExistsError):
            pilot.initialize(self.folder)
        self.assertFalse(self.report()["complete"])
        self.assertEqual(self.report()["enrolled"], 0)
        self.assertEqual(self.report()["demand"]["decision"], "defer")

    def test_reject_unconsented_premature_and_inconsistent(self):
        for patch in [dict(consent=False), dict(enrolled="2026-12-02"),
                      dict(review_on="2026-11-30"), dict(ci_minutes=-1),
                      dict(outcome="required", reason="PRIVATE", decided="2026-11-30")]:
            d = self.enrolled()
            d.update(patch)
            self.put(1, d)
            with self.assertRaises(ValueError):
                self.report()
        d = self.enrolled()
        d["weeks"]["7"] = dict(observed="2026-11-08", state="advisory",
                               valid=1, violations=1, false_blocks=2, misses=0,
                               unaudited=3, incomplete=1, duration_ms=[40, 80])
        self.put(1, d)
        with self.assertRaises(ValueError):
            self.report()

    def test_complete_retains_dropouts_and_counts_only_audits(self):
        for i in range(1, 6):
            d = self.enrolled()
            if i == 5:
                d.update(outcome="withdrawn", decided="2026-11-03", reason="PRIVATE")
            else:
                for day in d["weeks"]:
                    d["weeks"][day] = dict(
                        observed=str(date(2026, 11, 1) + timedelta(days=int(day))),
                        state="advisory", valid=3, violations=1, false_blocks=1,
                        misses=1, unaudited=10, incomplete=2, duration_ms=[100, 200])
                d.update(outcome="advisory", decided="2026-12-01", reason="PRIVATE",
                         useful_minutes=2, ci_minutes=10)
            self.put(i, d)
            if i < 5:
                self.assertFalse(self.report()["complete"])
        result = self.report()
        self.assertTrue(result["complete"])
        self.assertEqual(result["outcomes"]["withdrawn"], 1)
        self.assertEqual(result["enrolled"], 5)
        self.assertEqual(result["changes"]["audited"], 64)
        self.assertEqual(result["changes"]["unaudited"], 160)
        self.assertEqual(result["changes"]["incomplete"], 32)
        self.assertEqual(result["duration_ms"]["n"], 32)
        self.assertEqual(result["duration_ms"]["p95"], 200)
        self.assertEqual(result["ci_minutes"]["n"], 4)
        self.assertEqual(result["help_minutes"]["median"], 0)
        self.assertEqual(result["help_minutes"]["n"], 4)
        self.assertNotIn("PRIVATE", json.dumps(result))

    def test_missing_weeks_and_pending_teams_stay_visible(self):
        for i in range(1, 6):
            d = self.enrolled()
            d.update(outcome="unknown", decided="2026-12-01", reason="PRIVATE")
            self.put(i, d)
        report = self.report()
        self.assertFalse(report["complete"])
        self.assertEqual(report["outcomes"]["unknown"], 5)
        self.assertEqual(report["weeks_recorded"]["7"], 0)
        self.assertIsNone(report["duration_ms"]["median"])

    def test_demand_requires_comparable_evidence(self):
        for i in range(1, 4):
            d = self.enrolled()
            d["interviews"]["rules"] = dict(
                example="PRIVATE", workaround="PRIVATE", owner="PRIVATE",
                monthly=3, minutes=20, buyer="PRIVATE", deployment="local",
                export="none", commitment="trial", evidence="PRIVATE", sufficient=False)
            self.put(i, d)
        self.assertEqual(self.report()["demand"]["decision"], "defer")
        for i in range(1, 4):
            for key in pilot.WORKFLOWS[1:]:
                d["interviews"][key] = dict(sufficient=True, workaround="PRIVATE")
            self.put(i, d)
        demand = self.report()["demand"]
        self.assertEqual(demand["decision"], "prototype rules locally")
        self.assertEqual(demand["ranking"][0]["local_only"], 3)
        self.assertNotIn("PRIVATE", json.dumps(demand))
        for i in range(1, 4):
            d["interviews"]["rules"] = dict(sufficient=True, workaround="PRIVATE")
            self.put(i, d)
        self.assertEqual(self.report()["demand"]["decision"], "defer")


if __name__ == "__main__":
    unittest.main()
