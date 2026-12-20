import unittest

import numpy as np

from swb.engine import observation_v4_1 as v41
from swb.engine.commands import Choose
from swb.engine.effects import EffectKind, EffectOperation, TargetKind
from swb.engine.environment import ShadowverseEnv
from swb.engine.events import EventType
from swb.engine.state import Amulet, HandCard, Unit
from tests.test_fusion import _card


class DiscardPrivacyTests(unittest.TestCase):
    def scenario(self, version, player, cid):
        deck = [_card(i) for i in range(200, 240)]
        env = ShadowverseEnv(
            deck, deck, class_a=1, class_b=1, seed=42, starting_player=player,
            enable_mulligan=False, observation_version=version,
            card_vocabulary=tuple(range(100, 240)), validate_invariants=True,
        )
        env.reset(seed=42)
        g = env.core
        side = g.players[player]
        card = HandCard(definition=_card(cid, cost=cid - 100), entity_id=g.state.allocate_entity_id())
        side.hand.append(card)
        side.hand_entity_ids.append(card.entity_id)
        g._start_effects(
            _card(110), None, (EffectOperation(EffectKind.DISCARD, TargetKind.OWN_HAND),),
            controller=player, label="discard",
        )
        g.apply(Choose(player, f"hand:{card.entity_id}"))
        self.assertTrue(any(e.type is EventType.CARD_DISCARDED for e in g.event_history))
        self.assertEqual(side.graveyard[-1].definition.card_id, cid)
        return env

    def test_discard_identity(self):
        for version in ("v2", "v3", "v4", "v4.1"):
            for player in (0, 1):
                with self.subTest(version=version, player=player):
                    a, b = [self.scenario(version, player, cid) for cid in (101, 102)]
                    x, y = [env.observation(perspective=1 - player) for env in (a, b)]
                    for key in x:
                        np.testing.assert_equal(x[key], y[key], err_msg=key)
                    if version in ("v4", "v4.1"):
                        self.assertIn(a._v2_card_index[101], a.observation(perspective=player)["history_source_cards"])

    def test_public_destroyed_counts(self):
        for version in ("v2", "v3", "v4", "v4.1"):
            with self.subTest(version=version):
                env = self.scenario(version, 0, 101)
                state = env.core.state
                board = env.core.players[0].board
                for _ in range(2):
                    board.append(Unit(
                        attack=1, health=0, max_health=1, base_attack=1, base_health=1,
                        definition=_card(103), entity_id=state.allocate_entity_id(),
                    ))
                board.append(Amulet(
                    definition=_card(104, card_type="\u62a4\u7b26", attack=None, life=None),
                    entity_id=state.allocate_entity_id(), pending_destroy=True,
                ))
                env.core._stabilize()
                self.assertFalse(board)
                obs = env.observation(perspective=1)
                ids = env._v2_card_index
                if version == "v4.1":
                    slots = slice(4 * v41.MAX_ZONE_CARD_KINDS, 5 * v41.MAX_ZONE_CARD_KINDS)
                    counts = {int(k): round(float(n) * 40) for k, n in
                              zip(obs["zone_cards"][slots], obs["zone_counts"][slots]) if k}
                else:
                    row = obs.get("card_indices", obs)["public_graveyards"][1]
                    counts = {i + 1: int(n) for i, n in enumerate(row) if n}
                self.assertEqual(counts, {ids[103]: 2, ids[104]: 1})
