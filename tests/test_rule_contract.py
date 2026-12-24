"""Cross-language malformed input corpus, shared by the two loader tests."""
import json
import sqlite3
import tempfile
import unittest
from pathlib import Path

from swb.engine.card_rules import RuleBook, Trigger
from swb.engine.effects import ConditionType, EffectKind, ExprType, TargetKind
from swb.engine.rule_validation import CONTRACT, validate_document


class RuleContractTests(unittest.TestCase):
    def test_enum_coverage(self):
        for enum in (ConditionType, EffectKind, ExprType, TargetKind, Trigger):
            with self.subTest(enum=enum.__name__):
                self.assertEqual(set(CONTRACT["enums"][enum.__name__]), {e.value for e in enum})

    def test_shared_cases(self):
        fixtures = Path(__file__).parent / "fixtures" / "rule_contract.json"
        with tempfile.TemporaryDirectory() as tmp:
            rules = Path(tmp, "rules")
            rules.mkdir()
            db = sqlite3.connect(Path(tmp, "cards.sqlite3"))
            try:
                db.executescript("CREATE TABLE cards(card_id INTEGER); INSERT INTO cards VALUES(1), (2);")
            finally:
                db.close()
            for i, (valid, payload) in enumerate(json.loads(fixtures.read_text(encoding="utf8"))):
                with self.subTest(i=i):
                    (rules / "example.json").write_text(json.dumps(payload), encoding="utf8")
                    if valid:
                        RuleBook.from_directory(rules)
                    else:
                        with self.assertRaises(ValueError):
                            validate_document(payload, "example", frozenset([1, 2]))
                        with self.assertRaises(ValueError):
                            RuleBook.from_directory(rules)

    def test_nested_depth(self):
        item = {"kind": "draw", "target": "own_leader", "amount": 1}
        for _ in range(CONTRACT["max_effect_depth"] + 1):
            item = {"kind": "conditional", "then": [item]}
        with self.assertRaisesRegex(ValueError, "depth"):
            validate_document([{"card_id": 1, "trigger": "play", "operations": [item]}], "example")
