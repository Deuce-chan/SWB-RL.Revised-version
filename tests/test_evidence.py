import unittest

from swb.engine.card_rules import RuleBook
from swb.engine.commands import ActivateAmulet, PlayCard
from swb.engine.effects import EffectKind, EffectOperation, TargetKind
from swb.engine.events import EventType
from tests.test_rotation09 import CardRepository, _fresh, _play, _card, _put_hand, _put_unit


class EvidenceTests(unittest.TestCase):
    def setUp(self):
        self.db = CardRepository("data/cards.sqlite3")
        self.g = _fresh(RuleBook.from_directory("data/rules"), self.db)
        self.p = self.g.players[0]

    def place(self):
        self.p.mana = 10
        _play(self.g, self.db, 11003210)
        return self.p.board[-1]

    def summon(self):
        operation = EffectOperation(EffectKind.SUMMON, TargetKind.OWN_LEADER, card_id=90001210)
        self.g._start_effects(_card(99011), None, (operation,), controller=0)
        self.g._resolve_event_queue()
        self.g._stabilize()

    def test_transfer_and_activation(self):
        first = self.place()
        self.assertEqual(first.evidence_count, 1)
        self.summon()
        token = self.p.board[-1]
        self.assertEqual((token.definition.card_id, token.evidence_count), (90001210, 2))
        current = self.place()
        self.assertEqual((len(self.p.board), current.evidence_count), (1, 3))
        self.assertEqual([c.card_id for c in self.p.banished], [11003210, 90001210])
        self.p.mana = 2
        before = len(self.p.hand)
        cmd = ActivateAmulet(0, current.entity_id)
        self.g.apply(cmd)
        self.assertEqual((self.p.mana, len(self.p.hand), current.evidence_count), (1, before + 1, 2))
        self.assertNotIn(cmd, self.g.legal_commands())
        self.summon()
        fresh = self.p.board[-1]
        self.assertEqual(fresh.evidence_count, 3)
        self.g.apply(ActivateAmulet(0, fresh.entity_id))
        self.assertEqual((self.p.mana, len(self.p.hand), fresh.evidence_count), (0, before + 2, 2))
        self.g.assert_invariants()

    def test_banishment_heals_only_the_owner(self):
        for merge in (False, True):
            with self.subTest(merge=merge):
                self.setUp()
                self.p.health = 10
                self.g.players[1].health = 11
                u = self.place()
                if merge:
                    self.summon()
                else:
                    self.g._banish_board_entity(u, 0)
                    self.g._resolve_event_queue()
                self.assertEqual(self.p.health, 12)
                self.assertEqual(self.g.players[1].health, 11)

    def test_last_stack_is_destroyed(self):
        self.p.health = 10
        u = self.place()
        self.g.apply(ActivateAmulet(0, u.entity_id))
        self.assertFalse(self.p.board)
        self.assertFalse(self.p.banished)
        self.assertEqual(self.p.health, 10)
        self.assertTrue(any(e.type is EventType.AMULET_DESTROYED and e.source_id == u.entity_id
                            for e in self.g.event_history))

    def test_full_board_blocks_both_paths(self):
        old = self.place()
        for n in range(4):
            _put_unit(self.g, 0, _card(99030 + n))
        c = _put_hand(self.g, self.db.get(11003210))
        self.p.mana = 10
        self.assertNotIn(PlayCard(0, self.p.hand.index(c)), self.g.legal_commands())
        self.summon()
        self.assertIn(old, self.p.board)
        self.assertEqual(old.evidence_count, 1)
        self.assertFalse(self.p.banished)
