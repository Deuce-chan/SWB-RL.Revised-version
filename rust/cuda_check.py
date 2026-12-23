"""End-to-end CUDA regression checks. Uses temporary files and the SWB2 worker."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import numpy as np
import torch
from cuda_ppo import ActorCritic, Inference, seat_gae, examples
from v1_env import ROOT, OBS, ACTIONS, BASE, CARD_SLOTS
from v1_snapshot import intermediate, read_checkpoint, source_hash


def run(*args, fail=None):
    proc = subprocess.run(
        [sys.executable, "-B", str(ROOT / "rust/cuda_ppo.py"), *map(str, args)],
        cwd=ROOT, capture_output=True, text=True, timeout=240,
    )
    if fail:
        if proc.returncode == 0 or fail not in proc.stderr:
            raise AssertionError(proc.stderr)
        return []
    if proc.returncode:
        raise RuntimeError(proc.stderr)
    return [json.loads(line) for line in proc.stdout.splitlines()]


def same(a, b):
    if isinstance(a, dict):
        return a.keys() == b.keys() and all(same(a[k], b[k]) for k in a)
    if isinstance(a, list):
        return len(a) == len(b) and all(same(x, y) for x, y in zip(a, b))
    if torch.is_tensor(a):
        return torch.equal(a, b)
    return a == b


@torch.no_grad()
def verify_masks():
    torch.manual_seed(33)
    model = ActorCritic(128).cuda().eval()
    rng = np.random.default_rng(33)
    for lanes in (17, 256):
        graph = Inference(model, lanes, True)
        eager = Inference(model, lanes, False)
        for single in (True, False):
            obs = rng.standard_normal((lanes, OBS), dtype=np.float32)
            obs[:, BASE:BASE+CARD_SLOTS] = rng.integers(0, 1500, (lanes, CARD_SLOTS))
            mask = np.zeros((lanes, ACTIONS), dtype=bool)
            if not single:
                mask[:] = rng.random(mask.shape) < 0.2
            mask[np.arange(lanes), np.arange(lanes) % ACTIONS] = True
            expected = eager.step(obs, mask, None)
            actual = graph.step(obs, mask, None)
            assert all(torch.equal(a, b) for a, b in zip(expected, actual))
            ids = actual[0].cpu().numpy()
            np.testing.assert_array_equal(graph.ids, ids)
            np.testing.assert_array_equal(eager.ids, expected[0].cpu().numpy())
            assert mask[np.arange(lanes), ids].all()
            if single:
                np.testing.assert_array_equal(ids, np.arange(lanes) % ACTIONS)
            if lanes == 256:
                fixed = Inference(model, 64, True, lanes)
                for i in range(0, lanes, 64):
                    part = slice(i, i+64)
                    small = fixed.step(obs[part], mask[part], None)
                    np.testing.assert_array_equal(fixed.ids, ids[part])
                    for x, y in zip(expected, small, strict=True):
                        assert x[part].cpu().numpy().tobytes() == y.cpu().numpy().tobytes()
        # Reusing the same physical buffers after sampling must not leak noise,
        # stale mask rows or later action IDs into an earlier trajectory.
        sampled = graph.step(obs, mask, torch.Generator(device="cuda").manual_seed(77))
        saved = graph.ids.copy()
        np.testing.assert_array_equal(saved, sampled[0].cpu().numpy())
        greedy = graph.step(obs, mask, None)
        assert all(x.cpu().numpy().tobytes() == y.cpu().numpy().tobytes()
                   for x, y in zip(expected, greedy, strict=True))
        np.testing.assert_array_equal(graph.ids, greedy[0].cpu().numpy())
        assert (saved != graph.ids).any()
    print("PASS CUDA graph versus eager FP32 action, log probability and value, all 112 slots")


def verify(folder):
    verify_masks()
    # The unfinished lane acted before it timed out and must leave no samples.
    records = [(np.array([True, True]), np.array([0, 0]), np.array([[2], [7]]),
                np.ones((2, 1), bool), np.zeros(2), torch.zeros(2, 2))]
    x, _, _, _, adv, _ = examples(records, np.array([0, 2]), "")
    np.testing.assert_array_equal(x, [[2]])
    np.testing.assert_array_equal(adv, [1.])
    # Seat 0 acts twice before seat 1. The idle final row must have no effect.
    _, returns = seat_gae(np.array([[1], [1], [1], [0]], dtype=bool),
                          np.array([[0], [0], [1], [0]]),
                          np.zeros((4, 1), dtype=np.float32), np.array([0]),
                          gamma=0.5, lam=1)
    np.testing.assert_array_equal(returns, [0.5, 1., -1.])
    full, eager, first, resume, invalid = [folder / f"{n}.pt" for n in range(5)]
    a = run("--updates", 2, "--save", full)
    b = run("--updates", 2, "--eager", "--save", eager)
    c = run("--workers", 1, "--save", first)
    c += run("--workers", 8, "--checkpoint", first, "--save", resume)
    for rows in (a, b, c):
        assert len(rows) == 2
        print([(r["graphs"], r["index"], r["trace"], r["loss"]) for r in rows], flush=True)
    assert [r["trace"] for r in a] == [r["trace"] for r in b] == [r["trace"] for r in c]

    def load(path):
        return torch.load(path, map_location="cpu", weights_only=True)

    ref = load(full)
    assert same(ref, load(eager)) and same(ref, load(resume))
    assert not same(ref["model"], load(first)["model"])
    assert same(load(intermediate(full, 1)), load(first))
    auto = folder / "auto.pt"
    run("--checkpoint", intermediate(full, 1), "--save", auto)
    assert same(ref, load(auto))
    assert not list(folder.rglob("*.partial"))
    skipped = run("--limit", 1, "--save", invalid)
    assert skipped[0]["skipped"] and skipped[0]["updates"] == 0 and skipped[0]["truncated"] == 32
    assert not invalid.exists()
    serial, queued, partial, restarted = (folder / f"group-{n}.pt" for n in range(4))
    opts = ("--games", 16, "--groups", 3, "--workers", 2, "--inference-lanes", 256)
    plain = run(*opts, "--updates", 2, "--save", serial)
    parallel = run(*opts, "--inflight", 2, "--updates", 2, "--save", queued)
    split = run(*opts, "--inflight", 3, "--save", partial)
    split += run(*opts, "--checkpoint", partial, "--save", restarted)
    for other in (parallel, split):
        assert len(plain) == len(other) == 2
        for left, right in zip(plain, other):
            for key in ("trace", "group_traces", "wins", "loss"):
                assert left[key] == right[key], key
    assert same(load(serial), load(queued)) and same(load(serial), load(restarted))
    skipped = run(*opts, "--inflight", 2, "--limit", 1, "--save", invalid)
    assert skipped[0]["truncated"] == 48 and skipped[0]["skipped"]
    assert not invalid.exists()
    mixed = run("--games", 32, "--limit", 100, "--updates", 2, "--save", invalid)
    assert any(0 < row["truncated"] < 32 and "loss" in row for row in mixed)
    assert all(sum(row["wins"]) == row["completed"] == 32-row["truncated"] for row in mixed)
    for rival in ("random", first):
        rows = run("--games", 8, "--eval", "--opponent", rival, "--checkpoint", full)
        stats = rows[0]["evaluation"]
        assert stats["completed"] == 8 and stats["games_by_seat"] == [4, 4]
        assert stats["wins"] + stats["losses"] == 8 and stats["win_rate"] == stats["wins"]/8
    assert same(ref, load(full))
    old = folder / "old.pt"
    torch.save(dict(format="swb-rust-v1-cuda-1"), old)
    run("--checkpoint", old, "--eval", fail="incompatible checkpoint")
    with np.testing.assert_raises_regex(ValueError, "source"):
        read_checkpoint(full, dict(ref["config"], source="different-engine"))
    assert ref["config"]["source"] == source_hash(None)
    print("PASS automatic snapshots, mixed truncation, old format rejection and evaluation")
    print("PASS queued groups, identical traces, losses, model, optimizer, resume and truncation")
    print("PASS seat GAE, traces, weights, optimizer, resume and truncation")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        verify(Path(folder))
