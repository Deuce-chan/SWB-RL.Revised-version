"""Regression checks for the December 18 rotation snapshot."""
import json
import unittest
from pathlib import Path

from scripts.report_rule_coverage import _build_coverage_report
from scripts.report_token_audit import _build_token_audit
from swb.db.repository import CardRepository
from swb.rl.catalog import TrainableCardCatalog


class RotationCatalogTests(unittest.TestCase):
    def test_live_catalog(self):
        repo = CardRepository("data/cards.sqlite3")
        report = _build_coverage_report("data/cards.sqlite3", "data/rules")
        self.assertEqual(report["rule_consistency_issues"], [])
        self.assertEqual(report["clause_audit_issues"], [])
        packs = json.loads(Path("data/rotation_packs.json").read_text(encoding="utf-8-sig"))
        active = {c.card_id for c in repo.all_cards() if c.is_collectible}
        self.assertEqual(active, {c.card_id for c in repo.all_cards()
                                  if c.card_set_id - 10000 in packs} | {10131320})
        self.assertEqual(len(active), 516)
        catalog = TrainableCardCatalog.from_repository(repo)
        candidates = set(catalog.exact_collectible_ids)
        self.assertEqual(len(candidates), 516)
        self.assertEqual(candidates, active)
        self.assertEqual(candidates, {int(k) for k, c in report["classifications"].items()
                                     if c["clause_audit"]["status"] == "mapped_exact"})

    def test_storm_blast_and_evidence_type(self):
        repo = CardRepository("data/cards.sqlite3")
        self.assertEqual({c.card_id for c in repo.all_cards()
                          if c.card_set_id == 10001 and c.is_collectible}, {10131320})
        for cid in (11003210, 90001210):
            card = repo.get(cid)
            self.assertEqual((card.card_type, card.tribe_id, card.tribe_name), ("护符", 21, "证据"))
        self.assertFalse(repo.get(90001210).is_collectible)

    def test_tokens(self):
        audit = _build_token_audit("data/cards.sqlite3", "data/rules")
        self.assertEqual(audit["summary"]["total"], 95)
        self.assertTrue(all(c["card_set_id"] == 90000 for c in audit["cards"]))
        self.assertEqual({c["card_id"] for c in audit["cards"]
                          if c["category"] != "entry_behavior_complete"}, set())
