"""Regression for copying an opponent's already fused hand card and fusing it again."""
import json
from pathlib import Path
import unittest

from swb.db.repository import CardRepository
from swb.engine.card_rules import RuleBook
from swb.engine.environment import ShadowverseEnv
from swb.engine.observation_v4 import _fusion_card_indices
from swb.engine.resolution import IllegalCommand


class CopiedFusionTests(unittest.TestCase):
    def test_seed_533_keeps_the_materials_private(self):
        case = json.loads(Path(__file__).with_name("fixtures").joinpath("fusion_copy_533.json").read_bytes())
        root = Path(__file__).resolve().parents[1]
        repo = CardRepository(root / "data/cards.sqlite3")
        env = ShadowverseEnv(
            *[[repo.get(i) for i in case[k]] for k in ("deck_a", "deck_b")],
            class_a=case["class_a"], class_b=case["class_b"], seed=case["game_seed"],
            rulebook=RuleBook.from_directory(root / "data/rules"), card_resolver=repo.get,
            match_setup="official", validate_invariants=True,
            card_vocabulary=sorted(card.card_id for card in repo.all_cards()),
        )
        env.reset()
        for index, action in enumerate(case["actions"]):
            self.assertTrue(env.action_mask()[action])
            env.step(action)
            if index == 11:
                owner, recipient = env.players
                source = next(c for c in owner.hand if c.card_id == 10934110)
                copied = next(c for c in recipient.hand if c.card_id == source.card_id)
                self.assertEqual(source.fused_material_ids, [15, 3])
                self.assertEqual(copied.fused_material_ids, source.fused_material_ids)
                self.assertIsNot(copied.fused_material_ids, source.fused_material_ids)
                self.assertEqual(recipient.fusion_materials, [])
                self.assertTrue(all(_fusion_card_indices(env, [source], owner)[:2]))
                self.assertEqual(_fusion_card_indices(env, [copied], recipient), (0,) * 9)
                self.assertEqual(
                    env.core._fusion_material_records(recipient, copied.fused_material_ids),
                    tuple(owner.fusion_materials),
                )
                with self.assertRaises(IllegalCommand):
                    env.core._fusion_material_records(recipient, [999999])
        self.assertEqual(len(env.players[1].fusion_materials), 1)
        self.assertEqual(len(next(c for c in env.players[1].hand if c.card_id == 10934110).fused_material_ids), 3)
        self.assertEqual(len(env.players[0].fusion_materials), 2)
