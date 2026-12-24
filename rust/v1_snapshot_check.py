"""Compatibility gates for V1, run with python rust/v1_snapshot_check.py."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import torch

from v1_snapshot import LEGACY, read_checkpoint, training_contract, write_checkpoint


class CheckpointTest(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / "first.pt"
        self.config = dict(source="sample-worker", hidden=8, games=8)
        model = torch.nn.Linear(8, 4)
        optimizer = torch.optim.Adam(model.parameters())
        write_checkpoint(self.path, model, optimizer, self.config, 2, 1, contract=training_contract())
        self.state = read_checkpoint(self.path, self.config)
        self.changed = self.path.with_name("changed.pt")

    def test_semantic_change_rejected_even_for_evaluation(self):
        for key in self.state["contract"]:
            with self.subTest(key=key):
                torch.save(dict(self.state, contract={**self.state["contract"], key: "different"}),
                           self.changed)
                for evaluation in (True, False):
                    with self.assertRaisesRegex(ValueError, key):
                        read_checkpoint(self.changed, self.config, evaluation=evaluation)

    def test_cursor_and_config(self):
        torch.save(dict(self.state, updates=3), self.changed)
        with self.assertRaisesRegex(ValueError, "counters"):
            read_checkpoint(self.changed, self.config)
        config = dict(self.config, games=16)
        read_checkpoint(self.path, config, evaluation=True)
        with self.assertRaisesRegex(ValueError, "games"):
            read_checkpoint(self.path, config)

    def test_legacy_requires_opt_in_and_exact_origin(self):
        state = dict(self.state, format=LEGACY)
        del state["contract"]
        torch.save(state, self.changed)
        with self.assertRaisesRegex(ValueError, "import-legacy"):
            read_checkpoint(self.changed, self.config)
        read_checkpoint(self.changed, self.config, import_legacy=True)
        with self.assertRaisesRegex(ValueError, "source"):
            read_checkpoint(self.changed, dict(self.config, source="unknown"), import_legacy=True)
        with self.assertRaisesRegex(ValueError, "requires V1"):
            read_checkpoint(self.path, self.config, import_legacy=True)


if __name__ == "__main__":
    unittest.main()
