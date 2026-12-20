import unittest

import numpy as np

from swb.engine import observation_v4 as v4
from swb.engine.commands import BeginFusion, Choose, PlayCard
from swb.engine.environment import ShadowverseEnv
from swb.engine.events import EventType
from tests.test_fusion import _card, _fusion_definition, HandCard, RuleBook


class FusionPrivacyTests(unittest.TestCase):
    def scenario(self, version, player, material):
        deck = [_card(i) for i in range(200, 240)]
        env = ShadowverseEnv(
            deck, deck, class_a=1, class_b=1, seed=42, starting_player=player,
            enable_mulligan=False, observation_version=version,
            card_vocabulary=tuple(range(100, 240)), validate_invariants=True,
            rulebook=RuleBook(fusion_defs={100: _fusion_definition()}),
        )
        env.reset(seed=42)
        g = env.core
        side = g.players[player]
        side.mana = side.max_mana = 5
        side.hand[:] = [HandCard(definition=_card(cid), entity_id=g.state.allocate_entity_id())
                        for cid in (100, material, 103)]
        side.hand_entity_ids[:] = [c.entity_id for c in side.hand]
        target, *mats = side.hand
        g.apply(BeginFusion(player, target.entity_id))
        for mat in mats:
            g.apply(Choose(player, f"hand:{mat.entity_id}"))
        g.apply(Choose(player, "fusion:confirm"))

        def views():
            return tuple(env.observation(perspective=p) for p in (player, 1 - player))

        hand = views()
        idx = [e.type for e in g.event_history if e.type in v4.EVENT_INDEX][::-1].index(EventType.CARD_FUSED)
        g.apply(PlayCard(player, 0))
        return hand, views(), -1 - idx, env._v2_card_index

    def test_public_fusion(self):
        for version in ("v4", "v4.1"):
            for player in (0, 1):
                with self.subTest(version=version, player=player):
                    hand, board, at, ids = self.scenario(version, player, 101)
                    self.assertEqual(hand[1]["history_source_cards"][at], ids[100])
                    self.assertAlmostEqual(hand[1]["history_amounts"][at], 2 / 40)
                    self.assertTrue(np.all(board[1]["public_board_fusion_cards"] == 0))
                    for view, key in ((hand, "own_hand_fusion_cards"), (board, "public_board_fusion_cards")):
                        np.testing.assert_array_equal(view[0][key][:2], [ids[101], ids[103]])

    def test_material_identity_is_private(self):
        for version in ("v4", "v4.1"):
            for player in (0, 1):
                with self.subTest(version=version, player=player):
                    a = self.scenario(version, player, 101)
                    b = self.scenario(version, player, 102)
                    for before, after in zip(a[:2], b[:2]):
                        for key in before[1]:
                            np.testing.assert_array_equal(before[1][key], after[1][key], err_msg=key)
