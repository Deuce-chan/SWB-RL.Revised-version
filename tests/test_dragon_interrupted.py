"""Provisional local ruling. A destroyed attacker never reaches combat."""
from copy import copy
import unittest

from swb.engine.card_rules import Trigger
from swb.engine.commands import Attack
from swb.engine.effects import EffectKind, EffectOperation, TargetKind
from tests.test_rotation09 import RuleBook, CardRepository, _fresh, _put_unit, _card, _play, EndTurn


class InterruptedAttackTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.book = RuleBook.from_directory("data/rules")
        cls.db = CardRepository("data/cards.sqlite3")

    def interrupted(self, prior=False):
        # Only this synthetic attacker destroys itself on declaration.
        book = copy(self.book)
        book._rules = dict(self.book._rules)
        book._rules[99070, Trigger.ATTACK] = (
            EffectOperation(EffectKind.DESTROY, TargetKind.SELF),
        )
        g = _fresh(book, self.db)
        a, b = g.players
        u = _put_unit(g, 0, _card(99070))
        g.apply(EndTurn(0))
        g.apply(EndTurn(1))
        if prior:
            first = _play(g, self.db, 10942110)
            g.apply(Attack(0, first.entity_id, None))
        hp = b.health
        g.apply(Attack(0, u.entity_id, None))
        self.assertNotIn(u, a.board)
        self.assertEqual(b.health, hp)
        self.assertEqual(a.attacked_leader_this_turn, prior)
        g.apply(EndTurn(0))
        g.apply(EndTurn(1))
        self.assertEqual(a.attacked_leader_last_turn, prior)
        a.mana = a.max_mana = 10
        return g

    def test_previous_completed_attack_is_kept(self):
        g = self.interrupted(True)
        self.assertTrue(_play(g, self.db, 10941110).has_keyword("疾驰"))

    def test_interrupted_attack_does_not_activate_dragon_cards(self):
        for cid in (10941110, 10942110, 10943110, 10943310, 10944110):
            with self.subTest(card_id=cid):
                g = self.interrupted()
                if cid in (10943110, 10943310):
                    target = _put_unit(g, 1, _card(99003, life=10))
                    _play(g, self.db, cid)
                    self.assertEqual(target.health, 6 if cid == 10943110 else 7)
                elif cid == 10942110:
                    u = _play(g, self.db, cid)
                    g.apply(Attack(0, u.entity_id, None))
                    self.assertEqual((u.attack, g.players[1].health), (1, 19))
                else:
                    self.assertFalse(_play(g, self.db, cid).has_keyword("疾驰"))
