import unittest

from swb.db.repository import CardRepository
from swb.engine.card_rules import RuleBook
from swb.engine.commands import Attack
from swb.engine.events import EventType
from swb.engine.environment import ShadowverseEnv
from tests.test_real_low_coverage_token_amulet_batch import _card, _put_unit


class LeaderLethalTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.repo = CardRepository("data/cards.sqlite3")
        cls.rules = RuleBook.from_directory("data/rules")

    def test_lilim_strike(self):
        deck = [_card(i) for i in range(33410, 33450)]
        for active in (0, 1):
            for hp, expected in (((1, 1), 1 - active), ((2, 1), active), ((1, 2), 1 - active)):
                with self.subTest(active=active, hp=hp):
                    env = ShadowverseEnv(
                        deck, deck, class_a=1, class_b=1, seed=43, starting_player=active,
                        enable_mulligan=False, rulebook=self.rules, card_resolver=self.repo.get,
                        validate_invariants=True,
                    )
                    env.reset(seed=43)
                    g = env.core
                    unit = _put_unit(g, active, self.repo.get(10851120))
                    target = _put_unit(g, 1 - active, _card(33400, attack=1, life=4))
                    unit.can_attack = True
                    g.players[active].health, g.players[1 - active].health = hp
                    env.invalidate_cache(reason="strike setup")
                    result = env.step(env._encode_command(Attack(active, unit.entity_id, target.entity_id)))
                    self.assertTrue(result.terminated)
                    self.assertEqual(result.info["winner"], expected)
                    self.assertEqual(result.reward, 1.0 if expected == active else -1.0)
                    self.assertEqual(target.health, 4)
                    self.assertNotIn(EventType.COMBAT_STARTED, [e.type for e in g.event_history])
                    self.assertEqual(g.event_history[-1].type, EventType.GAME_ENDED)
                    self.assertEqual([g.players[i].health for i in (active, 1 - active)],
                                     [h - 1 for h in hp])

    def test_set_nine_simultaneous_damage(self):
        from tests.test_rotation09 import _fresh, _play

        for cid, hp, mode in (
            (10951110, 2, "normal"), (10953110, 3, "normal"),
            (10952310, 1, "normal"), (10952310, 2, "enhance_4"),
        ):
            with self.subTest(cid=cid, mode=mode):
                g = _fresh(self.rules, self.repo, seed=43)
                g.players[0].health = g.players[1].health = hp
                g.players[0].mana = g.players[0].max_mana = 10
                _put_unit(g, 1, _card(33400, attack=1, life=8))
                _play(g, self.repo, cid, mode_id=mode)
                self.assertEqual([p.health for p in g.players], [0, 0])
                self.assertEqual(g.winner, 1)
