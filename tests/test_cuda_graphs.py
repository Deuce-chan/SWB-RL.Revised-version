"""Exercise real recurrent V4.1 inputs, CUDA graph storage and optimizer updates."""
import os
from pathlib import Path
import unittest

import numpy as np
import torch
from swb.db.repository import CardRepository
from swb.rl.ppo import PPOConfig, PPOTrainer
from swb.rl.runtime import WorkerAssetsSnapshot


@unittest.skipUnless(torch.cuda.is_available(), "requires CUDA")
class GraphTests(unittest.TestCase):
    def test_central_learner_update_and_recurrent_replay(self):
        snapshot = WorkerAssetsSnapshot.build(CardRepository(Path("data/cards.sqlite3")))
        cfg = PPOConfig(
            rollout_steps=16, rollout_workers=2, sequence_length=4, minibatch_sequences=2,
            update_epochs=1, hidden_size=64, card_embedding_dim=16,
            policy_architecture="entity_action_v1", model_dim=32,
            transformer_layers=1, attention_heads=4, feedforward_dim=64,
            max_agent_steps_per_episode=8, observation_version="v4.1",
            training_class_ids=(6,), training_deck="rotation_1218_class_6",
        )
        trainer = PPOTrainer(snapshot, master_seed=784, config=cfg, device="cuda")
        try:
            # Restoring all of os.environ drops unrelated empty values on Windows.
            key = "SWB_V41_CUDA_GRAPHS"
            if key in os.environ:
                self.addCleanup(os.environ.__setitem__, key, os.environ[key])
            else:
                self.addCleanup(os.environ.pop, key, None)
            os.environ[key] = "1"
            records, bootstrap, _ = trainer.collect_rollout()
            graphs = trainer._policy_vector_rollout._graphs
            self.assertTrue(graphs.entries)
            self.assertTrue(all(r.action_mask[r.action] for r in records))
            inputs = [
                torch.as_tensor(np.stack([getattr(r, key) for r in records[:2]]), device="cuda")
                for key in ("observation", "hidden_before", "card_indices")
            ]
            inputs[1] = inputs[1].reshape(2, -1)
            inputs[2] = inputs[2].long()
            host = inputs[2].cpu().numpy()
            trainer.model.eval()
            with torch.no_grad():
                before = graphs.step(*inputs, host)
                frozen = [x.clone() for x in before]
                graphs.step(inputs[0].flip(0), inputs[1], inputs[2], host)
                for x, y in zip(before, frozen):
                    self.assertTrue(torch.equal(x, y))
                bad = host.copy()
                bad[0, 0] = -1
                with self.assertRaises(ValueError):
                    graphs.step(*inputs, bad)
            trainer.model.train()
            trainer.update(records, bootstrap)
            trainer.model.eval()
            with torch.no_grad():
                actual = graphs.step(*inputs, host)
                reference = trainer.model.forward_step(*inputs)
                for x, y in zip(actual, reference):
                    self.assertTrue(torch.equal(x, y))
                self.assertFalse(torch.equal(before[0], actual[0]))
        finally:
            trainer.close()


if __name__ == "__main__":
    unittest.main()
