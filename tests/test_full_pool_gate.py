from __future__ import annotations

import json
import subprocess
import unittest
from pathlib import Path

from scripts.report_full_pool_gate import (
    DEFAULT_MARKDOWN,
    DEFAULT_OUTPUT,
    ROOT,
    build_report,
    render_json,
    render_markdown,
)


class FullPoolGateTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.report = build_report()
        cls.saved_report = json.loads(
            (ROOT / DEFAULT_OUTPUT).read_text(encoding="utf-8")
        )

    def test_saved_reports_match_frozen_generation(self) -> None:
        # Historical reports remain immutable at the original paths.
        for path in (Path("data/reports/card_bug_audit/final_gate.json"),
                     Path("docs/card_bug_audit_report.md")):
            original = subprocess.check_output(
                ["git", "show", "193e704:" + path.as_posix()], cwd=ROOT, text=True, encoding="utf8"
            )
            self.assertEqual((ROOT / path).read_text(encoding="utf8"), original)
        self.assertEqual(self.saved_report, json.loads(render_json(self.report)))
        self.assertEqual((ROOT / DEFAULT_MARKDOWN).read_text(encoding="utf8"),
                         render_markdown(self.report))

    def test_all_nine_checklist_gates_pass(self) -> None:
        summary = self.report["summary"]
        self.assertTrue(summary["passed"])
        self.assertEqual(summary["gate_count"], 9)
        self.assertEqual(summary["passed_gate_count"], 9)
        self.assertEqual(summary["failed_gates"], [])

    def test_full_pool_counts_and_bug_blockers_are_exact(self) -> None:
        summary = self.report["summary"]
        self.assertEqual(summary["collectible_audited"], 516)
        self.assertEqual(summary["generated_audited"], 95)
        self.assertEqual(summary["open_p0"], 0)
        self.assertEqual(summary["open_p1"], 0)

    def test_uncertain_ruling_is_outside_rotation(self) -> None:
        summary = self.report["summary"]
        frozen = self.report["frozen"]
        self.assertEqual(summary["trainable_collectible"], 516)
        self.assertEqual(summary["excluded_pending_ruling"], 0)
        self.assertEqual(frozen["excluded_collectible_ids"], [])
        limitation = next(
            row
            for row in self.report["known_limitations"]
            if row["id"] == "SWB-RULING-SET-STATS-TEMP-001"
        )
        self.assertEqual(limitation["status"], "ruling_uncertain")

    def test_runtime_statuses_are_not_relabelled(self) -> None:
        gate = next(
            row for row in self.report["gates"]
            if row["gate_id"] == "1.15.5"
        )
        counts = gate["metrics"]["runtime_status_counts"]
        self.assertGreater(counts["not_sampled_full_pool"], 0)
        self.assertGreater(counts["not_triggered"], 0)
        self.assertGreater(counts["triggered_not_executed"], 0)
        self.assertNotIn("passed", counts)
        self.assertEqual(gate["metrics"]["unexplained_count"], 0)

    def test_sampling_and_preserved_failure_are_both_recorded(self) -> None:
        gate = next(
            row for row in self.report["gates"]
            if row["gate_id"] == "1.15.6"
        )
        self.assertEqual(gate["metrics"]["games"], 10_000)
        self.assertEqual(gate["metrics"]["replays"], 98)
        self.assertIn("earlier failed run", gate["conclusion"])
        self.assertEqual(gate["status"], "passed")
        self.assertTrue(gate["checks"]["all_current_deck_cards_sampled"])
        self.assertEqual(gate["metrics"]["strata"], 98)
        self.assertEqual(gate["metrics"]["model_games"], 196)
        self.assertEqual(gate["metrics"]["random_games"], 9804)

    def test_previous_sample_remains_archived(self) -> None:
        path = ROOT / "data/reports/card_bug_audit/full_pool_sampling_10000.json"
        historical = json.loads(path.read_text(encoding="utf8"))
        self.assertNotEqual(historical["summary"]["deck_exact_card_count"],
                            self.report["summary"]["collectible_audited"])
        self.assertNotEqual(path, ROOT / self.report["inputs"]["sampling_10000"]["path"])

    def test_freeze_contains_all_required_hashes(self) -> None:
        frozen = self.report["frozen"]
        for key in (
            "database_sha256",
            "rules_sha256",
            "coverage_report_sha256",
            "catalog_exclusion_policy_sha256",
            "catalog_sha256",
            "card_vocabulary_sha256",
            "training_pool_sha256",
            "tests_sha256",
            "scripts_sha256",
        ):
            with self.subTest(key=key):
                self.assertEqual(len(frozen[key]), 64)
        self.assertEqual(
            set(frozen["observation"]),
            {"observation-v3.6", "observation-v4.1"},
        )
        self.assertEqual(frozen["action_layout"]["size"], 112)

    def test_machine_report_is_valid_json(self) -> None:
        self.assertEqual(
            json.loads(render_json(self.report))["report_kind"],
            "swb_card_bug_audit_final_gate",
        )


if __name__ == "__main__":
    unittest.main()
