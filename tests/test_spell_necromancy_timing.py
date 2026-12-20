import unittest

from tests.test_real_generated_hidden_copy_discard_batch import (
    CardRepository, PlayCard, RuleBook, _choose_entity, _fresh, _put_hand, _put_unit,
)
from swb.engine.events import EventType as E


class SpellNecromancyTimingTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.repo = CardRepository("data/cards.sqlite3")
        cls.rules = RuleBook.from_directory("data/rules")

    def test_soul_consumption_gremory(self):
        for initial in (0, 1):
            with self.subTest(initial=initial):
                game = _fresh(self.rules, self.repo, seed=5)
                player = game.players[0]
                player.shadows = initial
                unit = _put_unit(game, 0, self.repo.get(11054120))
                player.mana = player.max_mana = 5
                spell = _put_hand(game, self.repo.get(10052310))
                start = len(game.event_history)
                deck_size = len(player.deck)
                game.apply(PlayCard(0, player.hand.index(spell)))
                if game.state.pending_choice:
                    _choose_entity(game, unit.entity_id)
                events = game.event_history[start:]
                self.assertEqual(deck_size - len(player.deck), 3)
                self.assertEqual(player.shadows, initial)
                self.assertEqual([e.type for e in events if e.type in (
                    E.CARD_DRAWN, E.NECROMANCY_ACTIVATED,
                )], [E.CARD_DRAWN, E.CARD_DRAWN, E.NECROMANCY_ACTIVATED, E.CARD_DRAWN])
                self.assertEqual([e.metadata["card_id"] for e in events
                                  if e.type is E.GRAVEYARD_ENTERED], [11054120, 10052310])
                order = [e.type for e in events]
                self.assertLess(order.index(E.FOLLOWER_DESTROYED), order.index(E.CARD_DRAWN))
                spell_grave = [i for i, t in enumerate(order) if t is E.GRAVEYARD_ENTERED][1]
                self.assertLess([i for i, t in enumerate(order) if t is E.CARD_DRAWN][1], spell_grave)
                self.assertLess(spell_grave, order.index(E.LAST_WORDS_START))
                game.assert_invariants()

    def test_discard_trigger_waits_for_remaining_draw(self):
        from swb.engine.card_rules import CardRule, Trigger
        from swb.engine.effects import EffectKind, EffectOperation, TargetKind
        from tests.test_necromancy import _make_engine, _card

        game = _make_engine(CardRule(100, Trigger.DISCARDED, (
            EffectOperation(EffectKind.DAMAGE_LEADER, TargetKind.ENEMY_LEADER, amount=1),
        )))
        game.reset(seed=42)
        discarded = _put_hand(game, _card(100))
        start = len(game.event_history)
        game._start_effects(_card(110), None, (
            EffectOperation(EffectKind.DISCARD, TargetKind.OWN_HAND),
            EffectOperation(EffectKind.DRAW, TargetKind.OWN_LEADER, amount=1),
        ), controller=0)
        _choose_entity(game, discarded.entity_id)
        events = [e.type for e in game.event_history[start:]]
        self.assertLess(events.index(E.CARD_DISCARDED), events.index(E.CARD_DRAWN))
        self.assertLess(events.index(E.CARD_DRAWN), events.index(E.DAMAGE_APPLIED))

    def test_both_elf_draws_and_entries_precede_copy_trigger(self):
        game = _fresh(self.rules, self.repo, seed=5)
        player = game.players[0]
        player.deck = [self.repo.get(i) for i in (90011110, 10911110, 10313110)]
        player.mana = player.max_mana = 10
        host = _put_hand(game, self.repo.get(11014120))
        start = len(game.event_history)
        game.apply(PlayCard(0, player.hand.index(host)))
        sequence = [(e.type, e.metadata.get("card_id", e.metadata.get("listener_card_id")))
                    for e in game.event_history[start:] if e.type in
                    (E.CARD_DRAWN, E.FOLLOWER_SUMMONED, E.CARD_LISTENER_TRIGGERED)]
        self.assertEqual(sequence[:7], [
            (E.FOLLOWER_SUMMONED, 11014120),
            (E.CARD_DRAWN, 10313110), (E.FOLLOWER_SUMMONED, 10313110),
            (E.CARD_DRAWN, 10911110), (E.FOLLOWER_SUMMONED, 10911110),
            (E.CARD_LISTENER_TRIGGERED, 10313110), (E.FOLLOWER_SUMMONED, 10313110),
        ])
        game.assert_invariants()

    def test_ajura_self_damage_alternates_with_leader_damage(self):
        from dataclasses import replace

        for life in (5, 7):
            with self.subTest(life=life):
                game = _fresh(self.rules, self.repo, seed=18)
                player = game.players[0]
                player.mana = player.max_mana = 10
                host = _put_hand(game, replace(self.repo.get(10344110), life=life))
                start = len(game.event_history)
                game.apply(PlayCard(0, player.hand.index(host)))
                hits = [(e.metadata.get("target_player"), e.amount)
                        for e in game.event_history[start:] if e.type is E.DAMAGE_APPLIED]
                expected = [(None, 2), (1, 1)] * 3
                if life == 5:
                    # DAMAGE_APPLIED records actual health lost, capped at remaining HP.
                    expected = expected[:4] + [(None, 1)]
                self.assertEqual(hits, expected)
                self.assertEqual(game.players[1].health, 17 if life == 7 else 18)
                game.assert_invariants()


    def test_concert_does_not_pay_with_itself(self):
        from tests.test_rotation09 import _card

        for initial in (5, 6):
            with self.subTest(initial=initial):
                game = _fresh(self.rules, self.repo, seed=47)
                player, opponent = game.players
                player.shadows = initial
                player.mana = player.max_mana = 10
                target = _put_unit(game, 1, _card(990081, life=8))
                spell = _put_hand(game, self.repo.get(10753310))
                start = len(game.event_history)
                game.apply(PlayCard(0, player.hand.index(spell)))
                events = game.event_history[start:]
                self.assertEqual(target.health, 2)
                self.assertEqual(opponent.health, 20 if initial == 5 else 18)
                self.assertEqual(player.shadows, 6 if initial == 5 else 1)
                sequence = [e.type for e in events if e.type in (
                    E.DAMAGE_APPLIED, E.NECROMANCY_ACTIVATED, E.GRAVEYARD_ENTERED,
                )]
                bonus = [E.NECROMANCY_ACTIVATED, E.DAMAGE_APPLIED] if initial == 6 else []
                self.assertEqual(sequence, [E.DAMAGE_APPLIED, *bonus, E.GRAVEYARD_ENTERED])
                game.assert_invariants()
