"""Compare complete Rust replies, including private debug state. Retain hashes only."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
from pathlib import Path
import random
import statistics
import subprocess
import sys
import time

import v1_env


def trace(folder, workers):
    def invoke(cmd, data=b""):
        return subprocess.check_output([folder/"swb", "data/cards.sqlite3", cmd], input=data)
    enabled = json.loads(invoke("rules"))["enabled"]
    import sqlite3
    with sqlite3.connect("file:data/cards.sqlite3?mode=ro", uri=True) as db:
        classes = dict(db.execute("select card_id, class_id from cards"))
    def game(seed):
        rng = random.Random(seed+250)
        leaders = [1+seed%7, 1+(seed//7)%7]
        decks = []
        for leader in leaders:
            cards = [c for c in enabled if classes[c] in (0,leader)]
            rng.shuffle(cards)
            decks.append((cards*40)[:40])
        payload = dict(seed=seed, classes=leaders, decks=decks, actions=[], structured=True,
                       mulligan=True, autoplay=True, advice={"hand": {"10954120":0.45}})
        return sha256(invoke("battle", json.dumps(payload).encode())).hexdigest()
    with ThreadPoolExecutor(workers) as pool:
        return list(pool.map(game, range(392)))


def bench(folder, timings):
    checker = Path("rust/target/native/release/batch_check.exe")
    start = time.perf_counter()
    tactical = subprocess.check_output([folder/"basic_self_play", "--games", "100",
                                        "--tactics", "--mulligan-policy", "curve"])
    seconds = time.perf_counter()-start
    result = json.loads(subprocess.check_output([
        checker, "--worker", folder/"v1_batch.exe", "--games", "256",
        "--workers", "4", "--rounds", "2"], timeout=180))
    timings.append(result["seconds"])
    return {"tactics":json.loads(tactical), "tactics_s":seconds,
            "batch":result["sha256"]}


def gpu_frames(before, after):
    """Untimed lockstep. Check binary Rust frames and the actual outputs of both graphs."""
    from contextlib import ExitStack
    import importlib.util
    import numpy as np
    import torch
    import cuda_ppo

    spec = importlib.util.spec_from_file_location("before_cuda", before / "cuda_ppo.py")
    prior = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(prior)
    torch.manual_seed(0)
    torch.set_float32_matmul_precision("highest")
    first = prior.ActorCritic(128).cuda().eval()
    second = cuda_ppo.ActorCritic(128).cuda().eval()
    second.load_state_dict(first.state_dict())
    reference = prior.Inference(first, 256, True)
    current = cuda_ppo.Inference(second, 256, True)
    grouped = cuda_ppo.Inference(second, 64, True)
    fixed = cuda_ppo.Inference(second, 64, True, 256)
    steps = split_diff = action_diff = 0
    with ExitStack() as stack:
        v1_env.BIN = before / "v1_batch.exe"
        old = stack.enter_context(v1_env.Batch(256, 4, 0, [1, 2]))
        v1_env.BIN = after / "v1_batch.exe"
        new = stack.enter_context(v1_env.Batch(256, 4, 0, [1, 2]))
        while True:
            frame = old.frame
            if frame.tobytes() != new.frame.tobytes() or (frame["status"] == 3).any():
                raise RuntimeError(("frame mismatch or truncation", steps))
            live = frame["status"] == 0
            if not live.any():
                break
            obs = frame["obs"].copy()
            mask = frame["legal"].astype(bool)
            mask[~live, 0] = True
            def outputs(policy, x, m):
                return [t.cpu().numpy() for t in policy.step(x, m, None)]

            expected = outputs(reference, obs, mask)
            actual = outputs(current, obs, mask)
            if any(x.tobytes() != y.tobytes() for x, y in zip(expected, actual, strict=True)):
                raise RuntimeError(("CUDA output mismatch", steps))
            # Shape changes are an independent diagnostic, never the equality baseline.
            for start in range(0, 256, 64):
                sl = slice(start, start+64)
                part = outputs(grouped, obs[sl], mask[sl])
                padded = outputs(fixed, obs[sl], mask[sl])
                if any(x[sl].tobytes() != y.tobytes() for x, y in zip(expected, padded, strict=True)):
                    raise RuntimeError(("padded batch changed CUDA output", steps, start))
                action_diff += int(((part[0] != expected[0][sl]) & live[sl]).sum())
                changed = (part[1].view(np.uint32) != expected[1][sl].view(np.uint32))
                changed |= (part[2].view(np.uint32) != expected[2][sl].view(np.uint32))
                split_diff += int((changed & live[sl]).sum())
            actions = np.where(live, expected[0], 254).astype(np.uint8)
            old.step(actions)
            new.step(actions)
            steps += int(live.sum())
    print("256 old/new and 64 at fixed 256 exact decisions", steps, "64 versus 256 changed actions", action_diff,
          "changed logp or value", split_diff)


def gpu(before, after, mode):
    """Run from the repo root with CUDA Python. The old snapshot includes its own V1 client."""
    runner = """
import sys
from pathlib import Path
source, binary = sys.argv[1:3]
sys.path.insert(0, source)
del sys.argv[1:3]
import v1_env
v1_env.ROOT = Path.cwd()
v1_env.BIN = Path(binary).resolve() / "v1_batch.exe"
import cuda_ppo
cuda_ppo.main()
"""
    def execute(old, args):
        cmd = [sys.executable, "-B", "-c", runner, str(before if old else Path("rust")),
               str(before if old else after), *args]
        return [json.loads(x) for x in subprocess.check_output(cmd, timeout=240).splitlines()]

    if mode == "train":
        import tempfile
        import torch
        from cuda_check import same
        with tempfile.TemporaryDirectory() as folder:
            def fit(old):
                path = Path(folder) / ("before.pt" if old else "after.pt")
                stats = execute(old, ["--updates", "2", "--save", str(path)])
                state = torch.load(path, map_location="cpu", weights_only=True)
                return [(s["trace"], s["wins"], s["loss"]) for s in stats], state

            reference, original = fit(True)
            actual, updated = fit(False)
            if len(reference) != 2 or reference != actual or not same(original, updated):
                raise RuntimeError("GPU training changed")
            print("Matched both updates, traces, losses, parameters and optimizer", actual)
        return
    if mode == "gpu256":
        # Equal work in both directions. Compare the same 24 groups by seed, even
        # when the collector overlaps two 256-lane batches in one update.
        configs = [("before", 4, 1), ("after", 4, 1), ("pair", 2, 2), ("pair8", 4, 2)]
        samples = {name: [] for name, _, _ in configs}
        reference = None
        for name, workers, groups in configs + configs[::-1]:
            cmd = ["--eval", "--games", "256", "--workers", str(workers),
                   "--updates", str(24 // groups)]
            if groups == 2:
                cmd.extend(["--groups", "2", "--inflight", "2"])
            rows = execute(name == "before", cmd)
            traces = [t for row in rows for t in row.get("group_traces", [row["trace"]])]
            if len(traces) != 24 or (reference is not None and traces != reference):
                raise RuntimeError(("256-lane replay mismatch", name))
            reference = traces
            step = 2 // groups
            durations = [sum(x["rollout_s"] for x in rows[i:i+step])
                         for i in range(2*step, len(rows), step)]
            samples[name].extend(durations)
            print(name, durations, sha256("".join(traces).encode()).hexdigest(), flush=True)
        for name, times in samples.items():
            print(name, "median s/512", statistics.median(times),
                  "games/s", 512 / statistics.median(times), "n", len(times))
        return
    one_batch = None
    for old in (True, False):
        rows = execute(old, ["--eval", "--games", "256", "--workers", "4", "--updates", "6"])
        traces = [row["trace"] for row in rows]
        if len(rows) != 6 or (one_batch is not None and traces != one_batch):
            raise RuntimeError("256-lane traces changed")
        one_batch = traces
        seconds = [row["rollout_s"] for row in rows[1:]]
        print("before256" if old else "after256", seconds, statistics.median(seconds),
              "s/256", sha256("".join(traces).encode()).hexdigest(), flush=True)
    reference = None
    for label, workers, concurrency in [("before", 4, 0), ("serial", 4, 1),
                                         ("queue2", 4, 2), ("queue4", 4, 4),
                                         ("queue4-total4", 1, 4), ("fixed256-queue2", 4, 2),
                                         ("fixed256-queue4", 4, 4)]:
        old = concurrency == 0
        cmd = ["--eval", "--games", "64", "--workers", str(workers),
               "--updates", "24" if old else "6"]
        if not old:
            cmd.extend(["--groups", "4", "--inflight", str(concurrency)])
        if label.startswith("fixed256"):
            cmd.extend(["--inference-lanes", "256"])
        rows = execute(old, cmd)
        traces = [t for row in rows for t in row.get("group_traces", [row["trace"]])]
        if len(traces) != 24:
            raise RuntimeError("incomplete GPU benchmark")
        if reference is None:
            reference = traces
        if traces != reference:
            raise RuntimeError((label, [i for i in range(24) if reference[i] != traces[i]]))
        stride = 4 if old else 1
        seconds = [sum(x["rollout_s"] for x in rows[j:j+stride])
                   for j in range(stride, len(rows), stride)]
        print(label, seconds, statistics.median(seconds), "s/256",
              sha256("".join(traces).encode()).hexdigest(), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("before", type=Path)
    parser.add_argument("--after", type=Path, default=Path("rust/target/release"))
    parser.add_argument("--mode", choices=["trace","bench","gpu","gpu256","train","frames"], required=True)
    parser.add_argument("--workers", type=int, default=4)
    parser.add_argument("--reference", type=Path)
    args = parser.parse_args()
    if args.mode == "frames":
        gpu_frames(args.before, args.after)
    elif args.mode in ("gpu", "gpu256", "train"):
        gpu(args.before, args.after, args.mode)
    elif args.mode == "trace":
        if args.reference and args.reference.exists():
            ref = json.loads(args.reference.read_text())
        else:
            ref = trace(args.before, args.workers)
            if args.reference:
                with args.reference.open("x") as f:
                    json.dump(ref, f)
        new = trace(args.after, args.workers)
        if len(ref) != 392:
            raise RuntimeError("expected 392 baseline hashes")
        if ref!=new:
            raise RuntimeError([i for i in range(392) if ref[i]!=new[i]])
        print("392 identical", sha256("".join(ref).encode()).hexdigest())
    else:
        baseline = None
        times = [[],[]]
        subprocess.run(["cargo", "build", "--locked", "--release", "--manifest-path",
                        "rust/Cargo.toml", "--target-dir", "rust/target/native",
                        "--bin", "batch_check"], check=True)
        batches = [[],[]]
        for r in range(6):
            for i in ([0,1] if r%2==0 else [1,0]):
                data = bench([args.before,args.after][i], batches[i])
                duration = data.pop("tactics_s")
                if baseline is None:
                    baseline = data
                if baseline != data:
                    raise RuntimeError(data)
                print(i, r, duration, data, flush=True)
                if r:
                    times[i].append(duration)
        print("tactics median", *map(statistics.median,times))
        print("batch median", *(statistics.median(b[1:]) for b in batches))
