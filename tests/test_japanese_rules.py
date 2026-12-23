"""Regression checks against the production loader without replay overrides."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from swb.db.repository import CardRepository
from swb.engine.card_rules import RuleBook, Trigger
from swb.engine.effects import EffectKind, TargetKind


class JapaneseRuleTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rules = RuleBook.from_directory("data/rules")
        cls.repo = CardRepository("data/cards.sqlite3")

    def test_referenced_abilities_are_not_printed(self):
        for cid, keyword in (
            (10434110, "屏障"), (10474110, "疾驰"),
            (10954110, "谢幕曲"), (10851110, "守护"),
        ):
            with self.subTest(cid=cid):
                card = self.repo.get(cid)
                self.assertNotIn(keyword, card.keywords)
                self.assertNotIn(keyword, {ability.value for ability in card.abilities})
                self.assertNotIn(card, self.repo.cards_with_ability(keyword))
        self.assertIn("疾驰", self.repo.get(10851110).keywords)

    def test_filtered_draws(self):
        _, draw = self.rules.operations_for(10574120, Trigger.FANFARE)
        self.assertEqual(draw.deck_filter.card_type, "法术")
        _, draw = self.rules.operations_for(10241310, Trigger.PLAY)
        self.assertEqual(draw.deck_filter.card_id, 10241310)

    def test_reject_ambiguous_or_invalid_nested_filters(self):
        with TemporaryDirectory() as directory:
            for fields in (
                {"deck_filter": {"card_type": "法术"}, "card_type_filter": "随从"},
                {"deck_filter": {"card_type": "法术", "typo": True}},
                {"deck_filter": {"card_type": None}},
                {"deck_filter": []},
            ):
                op = {"kind": "draw_filtered", "target": "own_leader", "amount": 1, **fields}
                entry = {"card_id": 123, "trigger": "play", "operations": [op]}
                Path(directory, "card.json").write_text(json.dumps([entry]), encoding="utf8")
                with self.assertRaisesRegex(ValueError, "deck_filter"):
                    RuleBook.from_directory(directory)

    def test_play_and_fusion_have_distinct_effects(self):
        listener, = self.rules.listeners_for(11073310)
        self.assertEqual([op.kind for op in listener.operations], [EffectKind.SUMMON])
        heal, conditional = self.rules.operations_for(11073310, Trigger.PLAY)
        self.assertEqual((heal.kind, heal.amount), (EffectKind.HEAL_LEADER, 2))
        self.assertEqual(conditional.kind, EffectKind.CONDITIONAL)

    def test_copied_card_has_no_surcharge(self):
        for trigger in (Trigger.FANFARE, Trigger.EVOLVE):
            copy, = self.rules.operations_for(10912120, trigger)
            self.assertEqual((copy.kind, copy.amount), (EffectKind.COPY_TO_HAND, 0))

    def test_golem_buff_uses_selected_target_even_when_evolution_is_skipped(self):
        select, evolve, buff = self.rules.operations_for(10032110, Trigger.SUPER_EVOLVE)
        self.assertEqual(select.kind, EffectKind.SELECT_TARGETS)
        self.assertEqual((evolve.kind, buff.kind), (EffectKind.EVOLVE_UNIT, EffectKind.BUFF_UNIT))
        for op in (evolve, buff):
            self.assertEqual(op.target, TargetKind.PREVIOUS_TARGET)
            self.assertEqual(op.target_key, select.target_key)
        self.assertEqual((buff.amount, buff.secondary_amount), (3, 3))

    def test_spellboost_provider_cannot_target_another_provider(self):
        op, _ = self.rules.operations_for(10131310, Trigger.PLAY)
        for cid in (10131310, 10931120, 10131110, 10434110):
            self.assertEqual(
                op.hand_filter.matches(self.repo.get(cid)),
                self.rules.tracks_spellboost(cid),
                cid,
            )

    def test_only_spellboost_consumers_are_tracked(self):
        for cid in (10131110, 10434110, 10133310, 10131320, 10534120):
            self.assertTrue(self.rules.tracks_spellboost(cid), cid)
        for cid in (10131310, 10931120, 10574120):
            self.assertFalse(self.rules.tracks_spellboost(cid), cid)
