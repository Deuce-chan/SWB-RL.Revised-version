"""Check and time V1 collectors against a local snapshot. Run from SWB-RL."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import hashlib
import importlib.util
import json
from pathlib import Path
import statistics
import time

import numpy as np
import torch
import v1_env

LAB = Path("rust/target/transport")
N = 256


def load(name):
    folder = Path("rust") if name == "current" else LAB / name
    path = folder / "cuda_ppo.py"
    spec = importlib.util.spec_from_file_location(f"collector_{name}", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def prepare(names):
    if sha(v1_env.BIN) != sha(LAB / "before/v1_batch.exe"):
        raise RuntimeError("release worker changed")
    torch.manual_seed(0)
    torch.set_float32_matmul_precision("highest")
    modules = {name: load(name) for name in names}
    model = modules["before"].ActorCritic(128).cuda().eval()
    policies = {}
    for name, mod in modules.items():
        clone = mod.ActorCritic(128).cuda().eval()
        clone.load_state_dict(model.state_dict())
        policies[name] = mod.Inference(clone, N, True)
    return modules, policies


@torch.no_grad()
def check(names):
    _, policies = prepare(names)
    # Hold the actual captured log-softmax tensor. The hook executes during capture,
    # so the replay has no extra kernels or second evaluation of the model.
    captured = {}
    for name, policy in policies.items():
        def remember(module, inputs, output, label=name):
            captured[label] = output[0]
        with policy.model.register_forward_hook(remember):
            policies[name] = load(name).Inference(policy.model, N, True)
    digest = hashlib.sha256()
    steps = 0
    with v1_env.Batch(N, 4, 0, (1, 2)) as env:
        while True:
            frame = env.frame
            digest.update(frame)
            live = frame["status"] == 0
            if (frame["status"] == 3).any():
                raise RuntimeError("truncation")
            if not live.any():
                break
            obs = frame["obs"].copy()
            mask = frame["legal"].astype(bool)
            mask[~live, 0] = True
            for name, policy in policies.items():
                out = policy.step(obs, mask, None)
                columns = [x.cpu().numpy().tobytes() for x in (*out, captured[name])]
                if name != "before" and policy.ids.tobytes() != columns[0]:
                    raise RuntimeError(("host action copy", name, steps))
                if name == "before":
                    expected = columns
                    for buf in expected:
                        digest.update(buf)
                elif columns != expected:
                    raise RuntimeError(("GPU bits", name, steps,
                                        [i for i, pair in enumerate(zip(columns, expected)) if pair[0] != pair[1]]))
            ids = np.frombuffer(expected[0], np.uint8)
            env.step(np.where(live, ids, 254).astype(np.uint8))
            steps += int(live.sum())
    print("GPU exact", names, steps, digest.hexdigest(), flush=True)
    if steps != 22733 or digest.hexdigest() != "62e83c2efcbdd190fd4e2e0247df5a7388e64436e98a7dcbed7747fc014effe5":
        raise RuntimeError("reference output changed")


def order(names, i):
    start = (i // 2) % len(names)
    row = names[start:] + names[:start]
    return row if i % 2 == 0 else row[::-1]


@torch.no_grad()
def latency(names):
    """Wall time from prepared FP32 inputs to readable CPU action IDs."""
    _, policies = prepare(names)
    with v1_env.Batch(N, 4, 0, (1, 2)) as env:
        inputs = []
        for _ in range(32):
            x = env.frame["obs"].copy()
            legal = env.frame["legal"].astype(bool)
            live = env.frame["status"] == 0
            legal[~live, 0] = True
            ids = policies["before"].step(x, legal, None)[0].cpu().numpy()
            inputs.append((x, legal, ids.tobytes()))
            env.step(np.where(live, ids, np.uint8(254)))
    samples = {name: [] for name in names}
    for i in range(-4, 64):
        for name in order(names, i):
            policy = policies[name]
            for x, legal, expected in inputs:
                start = time.perf_counter_ns()
                actions = policy.step(x, legal, None)[0]
                ids = actions.cpu().numpy() if name == "before" else policy.ids
                elapsed = time.perf_counter_ns() - start
                if expected != ids.tobytes():
                    raise RuntimeError(("different host IDs", name, i))
                if i >= 0:
                    samples[name].append(elapsed)
    for name, values in samples.items():
        print(name, len(values), "batches p50/p95 us", np.percentile(values, [50, 95])/1000)
    (LAB / "latency_ns.json").write_text(json.dumps(samples), encoding="utf-8")


def report():
    """Summarize the five 20-trial blocks. Refuse to mix collector revisions."""
    import csv
    runs = [json.loads((LAB / f"timed{i}.json").read_text(encoding="utf-8")) for i in range(5)]
    names = list(runs[0]["samples"])
    files = {name: sha(LAB / name / "cuda_ppo.py") for name in names}
    worker = sha(v1_env.BIN)
    samples = {n: [] for n in names}
    rows = []
    for i, run in enumerate(runs):
        if (run["worker"] != worker or run["files"] != files or run["start"] != i * 40000
                or run["games"] != 512 or run["workers"] != 4 or len(run["traces"]) != 20
                or any(len(pair) != 2 for pair in run["traces"])):
            raise RuntimeError(("changed benchmark inputs", i))
        for name in names:
            values = run["samples"][name]
            if len(values) != 20 or not all(np.isfinite(t) and t > 0 for t in values):
                raise RuntimeError(("bad samples", i, name))
            samples[name].extend(values)
        for k, traces in enumerate(run["traces"]):
            rows.append([i, k+1, run["start"] + (k+2)*512,
                         *(run["samples"][n][k] for n in names), *traces])
    with (LAB / "trials.csv").open("w", encoding="utf-8", newline="") as f:
        out = csv.writer(f, lineterminator="\n")
        out.writerow(["block", "trial", "first_seed", *names, "group0", "group1"])
        out.writerows(rows)
    results = {}
    for name in sorted(samples, key=lambda k: statistics.median(samples[k])):
        times = samples[name]
        results[name] = dict(median_s=statistics.median(times), games_s=512/statistics.median(times),
                             aggregate=512/statistics.mean(times), p95_s=float(np.percentile(times, 95)),
                             wins_vs_before=sum(t < ref for t, ref in zip(times, samples["before"])))
        print(name, results[name])
    winner = next(iter(results))
    print("winner", winner, "active", sha(Path("rust/cuda_ppo.py")) == files[winner])
    data = dict(winner=winner, results=results, files=files, worker=worker)
    (LAB / "comparison.json").write_text(json.dumps(data, indent=2), encoding="utf-8")


def bench(names, rounds, start, label, groups, workers):
    modules, policies = prepare(names)
    total = N * groups
    samples = {name: [] for name in names}
    records = []
    with ExitStack() as stack:
        # Each client has its own seed progression. Only one collector runs at a time.
        envs = {name: [stack.enter_context(v1_env.Batch(N, workers, start + i*N, (1, 2),
                                                        seed_stride=total))
                       for i in range(groups)] for name in names}
        pool = stack.enter_context(ThreadPoolExecutor(max_workers=groups)) if groups > 1 else None
        for r in range(-2, rounds):
            expected = None
            for name in order(names, r):
                if r != -2:
                    for env in envs[name]:
                        env.reset()
                torch.cuda.synchronize()
                begin = time.perf_counter()
                rows = modules[name].collect(envs[name], policies[name], [None]*groups, pool, groups)
                torch.cuda.synchronize()
                elapsed = time.perf_counter() - begin
                actual = [(w.tolist(), trace) for _, w, trace in rows]
                if expected is None:
                    expected = actual
                if expected != actual:
                    raise RuntimeError(("outcome or trace changed", name, r))
                if r >= 0:
                    samples[name].append(elapsed)
            if r >= 0:
                records.append([trace for _, trace in expected])
            if (r+1) % 8 == 0:
                print(label, r+1, "identical", flush=True)
    data = dict(start=start, games=total, workers=workers, samples=samples, traces=records,
                worker=sha(v1_env.BIN), files={n: sha(Path(m.__file__)) for n, m in modules.items()})
    (LAB / f"{label}.json").write_text(json.dumps(data, indent=2), encoding="utf-8")
    for name, values in samples.items():
        print(name, "games/s", round(total/statistics.median(values), 2),
              "aggregate", round(total/statistics.mean(values), 2), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["check", "bench", "latency", "report"])
    parser.add_argument("candidates", nargs="*")
    parser.add_argument("--label", default="timing")
    parser.add_argument("--rounds", type=int, default=12)
    parser.add_argument("--start", type=int, default=0)
    parser.add_argument("--groups", type=int, default=2)
    parser.add_argument("--workers", type=int, default=4)
    args = parser.parse_args()
    names = ["before", *(args.candidates or ["current"])]
    if (len(set(names)) != len(names) or not all(n.isalnum() for n in [*names, args.label])
            or min(args.workers, args.groups, args.rounds) <= 0 or args.start < 0
            or args.groups * N > 4096 or args.workers * args.groups > 128):
        parser.error("invalid benchmark inputs")
    if args.command == "report":
        report()
    elif args.command == "latency":
        latency(names)
    elif args.command == "check":
        check(names)
    else:
        bench(names, args.rounds, args.start, args.label, args.groups, args.workers)


if __name__ == "__main__":
    main()
