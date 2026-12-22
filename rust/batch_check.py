"""Test actual Rust self-play, including recycled lanes and the native command order."""
import argparse
import hashlib
import time
import numpy as np
from v1_env import Batch


def run(games, workers, rounds, timings=None):
    rng = np.random.default_rng(132)
    digest = hashlib.sha256()
    steps = 0
    with Batch(games, workers, 33, (1, 2)) as env:
        start = time.perf_counter()
        for i in range(rounds):
            frame = env.reset() if i else env.frame
            while True:
                digest.update(frame.tobytes())
                live = frame["status"] == 0
                if (frame["status"] == 3).any():
                    raise RuntimeError("truncated")
                if not live.any():
                    break
                assert np.array_equal(live, frame["legal"].any(axis=1))
                assert not frame["obs"][~live].any()
                # Choose uniformly among legal entries, using the same stream in both runs.
                mask = frame["legal"]
                ranks = (rng.random(games) * mask.sum(axis=1)).astype(np.int32)
                action = (mask.cumsum(axis=1, dtype=np.int32) > ranks[:, None]).argmax(axis=1)
                steps += int(live.sum())
                frame = env.step(np.where(live, action, 254).astype(np.uint8))
        elapsed = time.perf_counter() - start
    if timings is not None:
        timings.append(elapsed)
    print(workers, games * rounds, steps, digest.hexdigest(), round(elapsed, 4),
          round(games * rounds / elapsed, 2), "games/s", flush=True)
    return digest.digest()


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--games", type=int, default=64)
    p.add_argument("--rounds", type=int, default=4)
    p.add_argument("--workers", type=int, nargs="+", default=[1, 4, 8])
    args = p.parse_args()
    results = [run(args.games, w, args.rounds) for w in args.workers]
    if len(set(results)) != 1:
        raise RuntimeError("worker count changed observations, mask, seat or winner")
