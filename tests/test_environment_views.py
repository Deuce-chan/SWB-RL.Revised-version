"""Read-only snapshots must never leak or mutate cached training inputs."""
from __future__ import annotations

import unittest

import numpy as np

from swb.engine.card_rules import RuleBook
from swb.engine.environment import ShadowverseEnv
from tests.test_environment_cache import card


class EnvironmentViewTests(unittest.TestCase):
    def make_env(self, version="v4.1", **kwargs):
        env = ShadowverseEnv(
            [card(i) for i in range(100, 140)],
            [card(i) for i in range(200, 240)],
            class_a=1, class_b=1, seed=7, observation_version=version,
            rulebook=RuleBook(), **kwargs,
        )
        env.reset(seed=7)
        return env

    def test_readonly_mask_and_mutable_compatibility_are_independent(self):
        env = self.make_env()
        mask = env.action_mask_view()
        self.assertIs(env.action_mask_view(), mask)
        self.assertTrue(mask[env.END_TURN])
        with self.assertRaises(TypeError):
            mask[env.END_TURN] = False
        env.action_mask()[env.END_TURN] = False
        env.info()["action_mask"][env.END_TURN] = False
        self.assertTrue(env.action_mask()[env.END_TURN])

    def test_array_data_and_headers_are_isolated(self):
        for version in ("v3", "v4", "v4.1"):
            with self.subTest(version=version):
                env = self.make_env(version)
                before = env.cache_stats["observation_misses"]
                original = env.observation()
                view = env.observation_view()
                self.assertIs(view, env.observation_view())
                self.assertEqual(before, env.cache_stats["observation_misses"])
                self.assertEqual(view.keys(), original.keys())
                for name, expected in original.items():
                    np.testing.assert_array_equal(view[name], expected)
                    self.assertEqual(view[name].dtype, expected.dtype)
                    self.assertFalse(view[name].flags.writeable)
                with self.assertRaises(TypeError):
                    view["action_mask"] = None
                field = view["action_mask"]
                self.assertTrue(np.shares_memory(field, view["action_mask"]))
                with self.assertRaises(ValueError):
                    field.setflags(write=True)
                with self.assertRaises(ValueError):
                    field[0] = 0
                self.assertIsNot(field, view["action_mask"])
                env.observation()["action_mask"].fill(0)
                np.testing.assert_array_equal(view["action_mask"], original["action_mask"])

    def test_private_masks_and_caller_overrides_are_separate(self):
        for version in ("v2", "v3", "v4", "v4.1"):
            with self.subTest(version=version):
                env = self.make_env(version)
                other = 1 - env.decision_player
                env.observation(perspective=other, action_mask=[True] * env.ACTION_SIZE)
                self.assertFalse(any(env.observation_view(perspective=other)["action_mask"]))
                self.assertEqual(tuple(env.observation_view()["action_mask"]), env.action_mask_view())
                with self.assertRaises(ValueError):
                    env.observation_view(perspective=2)

    def test_legacy_views_and_closed_decks(self):
        env = self.make_env("v1")
        self.assertEqual(env.observation_view(), tuple(env.observation()))
        env = self.make_env("v2")
        indices = env.observation_view()["card_indices"]
        with self.assertRaises(TypeError):
            indices["own_hand"] = ()
        self.assertFalse(any(indices["initial_decks"][1]))
        env = self.make_env("v2", open_decklists=True)
        self.assertTrue(any(env.observation_view()["card_indices"]["initial_decks"][1]))

    def test_step_restore_and_reset_preserve_old_snapshots(self):
        env = self.make_env(max_agent_steps=1)
        snapshot = env.snapshot()
        old = env.observation_view()
        env.step(env.END_TURN)
        self.assertFalse(any(env.action_mask_view()))
        self.assertFalse(any(env.observation_view()["action_mask"]))
        self.assertTrue(any(old["action_mask"]))
        env.restore(snapshot)
        restored = env.observation_view()
        self.assertIsNot(restored, old)
        for field in old:
            np.testing.assert_array_equal(old[field], restored[field])
        env.reset(seed=8)
        self.assertIsNot(env.observation_view(), restored)

    def test_debug_guard_checks_readonly_cache_hits(self):
        env = self.make_env(debug_cache_validation=True)
        retained = env.players[0]
        env.observation_view()
        retained.mana = 9
        with self.assertRaisesRegex(RuntimeError, "invalidate_cache"):
            env.observation_view()
