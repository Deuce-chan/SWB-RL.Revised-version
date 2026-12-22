"""Check release variants from SWB-RL. Store only fixture inputs and output hashes."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, ExitStack
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import time

LAB = Path(os.environ.get("SWB_COMPILER_LAB", "rust/target/compare6"))
TARGET = "x86_64-pc-windows-msvc"
BASE = Path("rust/target/release")
SUITES = {"seeds": ["392", "--effect-fixtures"], "interactions": ["0", "--interaction-fixtures"],
          **{str(k): ["0", f"--historical-set={k}"] for k in range(10001, 10005)}}
MODES = ("llvm", "native", "lto", "pgo", "forge_std_strict", "forge_fast_strict")


def binary(name):
    return BASE if name == "installed" else LAB / name / TARGET / "release"


def capture(suite):
    import verify
    verify.BIN = BASE
    import battles
    if not __debug__:
        raise RuntimeError("Python assertions must be enabled")
    records = []

    def record(request, raw, count, db):
        records.append(dict(request=request, historical=Path(db).resolve() != Path("data/cards.sqlite3").resolve(),
                            frames=count, digest=hashlib.sha256(raw).hexdigest()))

    battles.record_verified = record
    sys.argv = ["rust/effect_check.py", *SUITES[suite], "--jp"]
    runpy.run_path(sys.argv[0], run_name="__main__")
    if suite == "seeds":
        if [r["request"]["seed"] for r in records[76:]] != list(range(392)):
            raise RuntimeError("incomplete seed coverage")
    print(suite, len(records), sum(r["frames"] for r in records), flush=True)
    path = LAB / f"{suite}.json"
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(records), encoding="utf-8")
    os.replace(tmp, path)


def profile():
    """Generate counts from different seeds, with no model updates and no replay fixtures."""
    import random
    import v1_env
    import cuda_ppo
    directory = binary("train")
    v1_env.BIN = directory / "v1_batch.exe"
    sys.argv = ["cuda_ppo.py", "--eval", "--games", "256", "--groups", "2",
                "--inflight", "2", "--workers", "4", "--seed", "190000", "--updates", "4"]
    cuda_ppo.main()
    subprocess.run([directory / "basic_self_play.exe", "--games", "150", "--seed", "200000",
                    "--tactics", "--mulligan-policy", "curve"], check=True)
    cmd = [directory / "swb.exe", "data/cards.sqlite3"]
    pool = json.loads(subprocess.check_output([*cmd, "rules"]))["enabled"]
    with sqlite3.connect("file:data/cards.sqlite3?mode=ro", uri=True) as db:
        classes = dict(db.execute("select card_id, class_id from cards"))
    for i in range(21):
        leaders = [1+i%7, 1+(i+2)%7]
        rng = random.Random(210000+i)
        decks = []
        for leader in leaders:
            ids = [cid for cid in pool if classes[cid] in (0, leader)]
            rng.shuffle(ids)
            decks.append((ids*40)[:40])
        request = dict(seed=210000+i, classes=leaders, decks=decks, actions=[], structured=True,
                       mulligan=True, autoplay=True, advice={"hand": {}})
        subprocess.check_output([*cmd, "battle"], input=json.dumps(request).encode(), timeout=60)
    print("Instrumented 2048 GPU evaluation games, 150 tactical games and 21 structured replays")


def replay(names):
    fixtures = []
    for suite in SUITES:
        rows = json.loads((LAB / f"{suite}.json").read_text(encoding="utf-8"))
        if suite == "seeds" and [r["request"]["seed"] for r in rows[76:]] != list(range(392)):
            raise RuntimeError("missing seed")
        fixtures.extend((suite, i, row) for i, row in enumerate(rows))
    total = sum(row["frames"] for _, _, row in fixtures)
    if (len(fixtures), total) != (920, 92836):
        raise RuntimeError(("incomplete baseline", len(fixtures), total))
    digest = hashlib.sha256("".join(row["digest"] for _, _, row in fixtures).encode()).hexdigest()
    print("reference", len(fixtures), total, digest, flush=True)
    with tempfile.TemporaryDirectory() as folder:
        historical = Path(folder) / "cards.sqlite3"
        with closing(sqlite3.connect("file:data/cards.sqlite3?mode=ro", uri=True)) as src:
            with closing(sqlite3.connect(historical)) as dst:
                src.backup(dst)
                dst.execute("UPDATE card_sets SET is_collectible=1 WHERE id BETWEEN 10001 AND 10004")
                dst.commit()

        def check(item):
            suite, i, row = item
            db = historical if row["historical"] else "data/cards.sqlite3"
            proc = subprocess.run([binary(name)/"swb.exe", db, "battle"], capture_output=True,
                                  input=json.dumps(row["request"]).encode(), timeout=90)
            result = hashlib.sha256(proc.stdout).hexdigest()
            if proc.returncode or result != row["digest"]:
                return dict(suite=suite, case=i, seed=row["request"]["seed"], status=proc.returncode,
                            stderr=proc.stderr[:200].decode(errors="replace"), digest=result)
            return None

        failed = []
        with ThreadPoolExecutor(max_workers=7) as pool:
            for name in names:
                errors = []
                for n, error in enumerate(pool.map(check, fixtures), 1):
                    if error:
                        errors.append(error)
                    if n % 200 == 0:
                        print(name, n, "mismatches", len(errors), flush=True)
                if errors:
                    failed.append(name)
                result = dict(name=name, cases=len(fixtures), frames=total, reference=digest, errors=errors,
                              exe=hashlib.sha256((binary(name)/"swb.exe").read_bytes()).hexdigest())
                (LAB / f"replay-{name}.json").write_text(json.dumps(result), encoding="utf-8")
                print(name, len(fixtures), total, len(errors), errors[:1], flush=True)
        if failed:
            raise RuntimeError(("replay failure", failed))


def gpu(names):
    import numpy as np
    import torch
    import v1_env
    from cuda_ppo import ActorCritic, Inference
    torch.manual_seed(0)
    torch.set_float32_matmul_precision("highest")
    model = ActorCritic(128).cuda().eval()
    graph = Inference(model, 256, True)
    with ExitStack() as stack, torch.no_grad():
        def start(name):
            v1_env.BIN = binary(name) / "v1_batch.exe"
            return stack.enter_context(v1_env.Batch(256, 4, 0, (1, 2)))
        reference = start("installed")
        envs = {name: start(name) for name in names}

        def outputs(frame):
            mask = frame["legal"].astype(bool)
            mask[frame["status"] != 0, 0] = True
            ids, logp, values = graph.step(frame["obs"].copy(), mask, None)
            all_logp, _ = model(graph.x, graph.mask)
            return tuple(x.cpu().numpy().tobytes() for x in (ids, logp, values, all_logp))

        digest = hashlib.sha256()
        errors = {}
        steps = 0
        while True:
            frame = reference.frame
            if (frame["status"] == 3).any():
                raise RuntimeError("truncated")
            live = frame["status"] == 0
            payload = frame.tobytes()
            expected = outputs(frame) if live.any() else ()
            digest.update(payload)
            for column in expected:
                digest.update(column)
            for name, env in envs.items():
                if name in errors:
                    continue
                if env.frame.tobytes() != payload:
                    errors[name] = ["rust frame", steps]
                elif expected and outputs(env.frame) != expected:
                    errors[name] = ["GPU outputs", steps]
            if not expected:
                break
            action = np.where(live, np.frombuffer(expected[0], dtype=np.uint8), 254).astype(np.uint8)
            reference.step(action)
            for name, env in envs.items():
                if name not in errors:
                    env.step(action)
            steps += int(live.sum())
    print("GPU", names, steps, digest.hexdigest(), errors, flush=True)
    for name in names:
        result = dict(name=name, steps=steps, digest=digest.hexdigest(), error=errors.get(name),
                      exe=hashlib.sha256((binary(name)/"v1_batch.exe").read_bytes()).hexdigest())
        (LAB / f"gpu-{name}.json").write_text(json.dumps(result), encoding="utf-8")
    if steps != 22733 or errors:
        raise RuntimeError("GPU parity failed")


def order(names, n):
    idx = (n // 2) % len(names)
    seq = names[idx:] + names[:idx]
    return seq if n % 2 == 0 else seq[::-1]


def cpu(names):
    results = {k: [] for k in names}
    check = None
    for r in range(6):
        for name in order(names, r):
            folder = binary(name)
            lines = subprocess.check_output([folder / "examples/v1_phases.exe"], timeout=180).decode().splitlines()
            start = time.perf_counter()
            tactics = subprocess.check_output([folder / "basic_self_play.exe", "--games", "100",
                                               "--tactics", "--mulligan-policy", "curve"], timeout=120)
            elapsed = time.perf_counter() - start
            if check is None:
                check = (lines[0], tactics)
            if check != (lines[0], tactics):
                raise RuntimeError(("CPU output mismatch", name))
            item = {k: int(v) for k, v in (word.split("=") for word in lines[-1].split()[1:])}
            item["tactics_ms"] = elapsed * 1000
            if r:
                results[name].append(item)
        print("cpu round", r, flush=True)
    print(check[0], check[1].decode().strip())
    for name, rows in results.items():
        print(name, {k: statistics.median(row[k] for row in rows) for k in rows[0]})
    (LAB / "cpu.json").write_text(json.dumps(results, indent=2), encoding="utf-8")


def bench(names, rounds, start, label):
    import torch
    import cuda_ppo
    import v1_env
    if rounds < 1 or start < 0 or not label.isalnum():
        raise ValueError("invalid benchmark options")
    torch.manual_seed(0)
    torch.set_float32_matmul_precision("highest")
    policy = cuda_ppo.Inference(cuda_ppo.ActorCritic(128).cuda().eval(), 256, True)
    timings = {k: [] for k in names}
    hashes = []
    with ExitStack() as stack:
        envs = {}
        for name in names:
            v1_env.BIN = binary(name) / "v1_batch.exe"
            envs[name] = [stack.enter_context(v1_env.Batch(256, 4, start + j*256, (1, 2),
                                                          seed_stride=512)) for j in range(2)]
        pool = stack.enter_context(ThreadPoolExecutor(max_workers=2))
        for r in range(-2, rounds):
            reference = None
            for name in order(names, r):
                if r != -2:
                    for env in envs[name]:
                        env.reset()
                torch.cuda.synchronize()
                begin = time.perf_counter()
                rows = cuda_ppo.collect(envs[name], policy, [None, None], pool, 2)
                torch.cuda.synchronize()
                elapsed = time.perf_counter() - begin
                pair = [row[2] for row in rows]
                if reference is None:
                    reference = pair
                if reference != pair:
                    raise RuntimeError(("game mismatch", name, r))
                if r >= 0:
                    timings[name].append(elapsed)
            hashes.extend(reference)
            print(label, "round", r, "identical", flush=True)
    data = dict(start=start, samples=timings, traces=hashes, binaries={
        name: hashlib.sha256((binary(name) / "v1_batch.exe").read_bytes()).hexdigest()
        for name in names})
    (LAB / f"bench-{label}.json").write_text(json.dumps(data, indent=2), encoding="utf-8")
    for name, values in timings.items():
        print(name, "median", statistics.median(values), "games/s", 512/statistics.median(values),
              "mean s", statistics.mean(values), flush=True)


def report():
    """Rank only the six checked executables, combining four balanced seed blocks."""
    def read(name):
        return json.loads((LAB / f"{name}.json").read_text(encoding="utf-8"))

    runs = [read("bench-" + label) for label in ("main", "repeat", "third", "fourth")]
    cpu_rows = read("cpu")
    if [run["start"] for run in runs] != [0, 40000, 80000, 120000]:
        raise RuntimeError("expected disjoint seed blocks")
    rows = {}
    references = set()
    for name in MODES:
        checked, gpu_check = read(f"replay-{name}"), read(f"gpu-{name}")
        if (checked["errors"] or checked["cases"] != 920 or checked["frames"] != 92836
                or gpu_check["steps"] != 22733 or gpu_check["error"]):
            raise RuntimeError(("parity failure", name))
        references.add((checked["reference"], gpu_check["digest"]))
        files = {key: hashlib.sha256((binary(name) / (key + ".exe")).read_bytes()).hexdigest()
                 for key in ("swb", "v1_batch", "basic_self_play")}
        if files["swb"] != checked["exe"] or files["v1_batch"] != gpu_check["exe"]:
            raise RuntimeError(("replay binary changed", name))
        times = []
        blocks = []
        for run in runs:
            values = run["samples"][name]
            if (run["binaries"][name] != files["v1_batch"] or len(values) != 24
                    or len(run["traces"]) != 52 or min(values) <= 0):
                raise RuntimeError(("benchmark inputs changed", name))
            times.extend(values)
            blocks.append(512 / statistics.median(values))
        cpu_stats = cpu_rows[name]
        if len(cpu_stats) != 5:
            raise RuntimeError(("missing CPU data", name))
        rows[name] = dict(games_s=512/statistics.median(times), seconds=statistics.median(times),
                          aggregate_games_s=512/statistics.mean(times),
                          blocks=blocks, files=files, cpu={k: statistics.median(r[k] for r in cpu_stats)
                                                        for k in cpu_stats[0]})
    if len(references) != 1:
        raise RuntimeError("reference mismatch")
    winner = min(rows, key=lambda name: rows[name]["seconds"])
    print("ranked by median seconds per 512 games, 96 samples")
    for name in sorted(rows, key=lambda key: rows[key]["seconds"]):
        row = rows[name]
        print(name, round(row["games_s"], 2), [round(n, 2) for n in row["blocks"]], row["cpu"])
    result = dict(winner=winner, references=references.pop(), variants=rows)
    (LAB / "comparison.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print("winner", winner)
    return result


def training(names):
    import io
    from contextlib import redirect_stdout
    import torch
    import v1_env
    from cuda_check import same
    import cuda_ppo

    baseline = None
    with tempfile.TemporaryDirectory() as folder:
        for name in ("installed", *names):
            output = io.StringIO()
            v1_env.BIN = binary(name) / "v1_batch.exe"
            save = Path(folder) / f"{name}.pt"
            sys.argv = ["cuda_ppo.py", "--updates", "2", "--save", str(save)]
            with redirect_stdout(output):
                cuda_ppo.main()
            stats = [json.loads(line) for line in output.getvalue().splitlines()]
            values = [(row["trace"], row["loss"], row["wins"]) for row in stats]
            state = torch.load(save, map_location="cpu", weights_only=True)
            if baseline is None:
                baseline = values, state
            if len(values) != 2 or values != baseline[0] or not same(state, baseline[1]):
                raise RuntimeError(("training mismatch", name))
            print(name, [r[1] for r in values], "identical traces, weights, optimizer and config", flush=True)


def publish(name, expected):
    """Publish the measured local binaries, preserving the preceding release for rollback."""
    directory = binary(name)
    files = [key + ext for key in expected for ext in (".pdb", ".exe")]
    if all((BASE / file).read_bytes() == (directory / file).read_bytes() for file in files):
        print("Already active", name, flush=True)
        return
    backup = Path(tempfile.mkdtemp(prefix="previous-", dir=LAB))
    print("Previous release", backup, flush=True)
    with tempfile.TemporaryDirectory(dir=LAB) as tmp:
        staged = Path(tmp)
        for file in files:
            shutil.copy2(BASE / file, backup / file)
            shutil.copy2(directory / file, staged / file)
        for key, checksum in expected.items():
            if hashlib.sha256((staged / (key + ".exe")).read_bytes()).hexdigest() != checksum:
                raise RuntimeError("staged file changed")
        changed = []
        try:
            for file in files:
                os.replace(staged / file, BASE / file)
                changed.append(file)
            for key, checksum in expected.items():
                if hashlib.sha256((BASE / (key + ".exe")).read_bytes()).hexdigest() != checksum:
                    raise RuntimeError("deployed file changed")
        except BaseException:
            for file in reversed(changed):
                shutil.copy2(backup / file, staged / file)
                os.replace(staged / file, BASE / file)
            raise
    print("Active release", name, flush=True)


def release():
    """Verify a new PGO build independently of the original timing files."""
    name = "pgo"
    expected = {key: hashlib.sha256((binary(name) / (key + ".exe")).read_bytes()).hexdigest()
                for key in ("swb", "v1_batch", "basic_self_play")}
    replay([name])
    gpu([name])
    training([name])
    args = ["--games", "100", "--tactics", "--mulligan-policy", "curve"]
    def tactics(folder):
        return subprocess.check_output([folder / "basic_self_play.exe", *args], timeout=120)
    if tactics(BASE) != tactics(binary(name)):
        raise RuntimeError("tactical self-play mismatch")
    publish(name, expected)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["capture", "profile", "replay", "gpu", "bench", "cpu",
                                            "report", "train", "adopt", "release"])
    parser.add_argument("names", nargs="*")
    parser.add_argument("--rounds", type=int, default=24)
    parser.add_argument("--start", type=int, default=0)
    parser.add_argument("--label", default="main")
    args = parser.parse_args()
    names = args.names or MODES
    if args.command not in ("profile", "capture") and not set(names) <= {*MODES, "installed"}:
        parser.error("invalid variant")
    if args.command == "adopt":
        result = report()
        name = result["winner"]
        publish(name, result["variants"][name]["files"])
    elif args.command == "release":
        release()
    elif args.command == "train":
        training(names)
    elif args.command == "report":
        report()
    elif args.command == "bench":
        bench(tuple(names), args.rounds, args.start, args.label)
    elif args.command == "cpu":
        cpu(tuple(names))
    elif args.command == "replay":
        replay(names)
    elif args.command == "gpu":
        gpu(names)
    elif args.command == "profile":
        profile()
    elif args.command == "capture":
        if len(args.names) != 1:
            parser.error("one suite per process")
        capture(args.names[0])


if __name__ == "__main__":
    main()
