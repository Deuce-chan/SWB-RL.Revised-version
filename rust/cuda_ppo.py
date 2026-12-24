"""CUDA Graph inference and PPO updates on Rust V1 self-play, never V4.1 data."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from queue import SimpleQueue
import hashlib
import json
import os
import uuid
import math
from pathlib import Path
import time

os.environ.setdefault("CUBLAS_WORKSPACE_CONFIG", ":4096:8")

import numpy as np
import torch
from torch import nn
from v1_env import Batch, ACTIONS, OBS, BASE, CARD_SLOTS, ROOT
from native_gae import seat_gae

from v1_snapshot import source_hash, read_checkpoint, write_checkpoint, intermediate, training_contract
from v1_evaluation import Matchup, Score


class ActorCritic(nn.Module):
    def __init__(self, hidden):
        super().__init__()
        self.embedding = nn.Embedding(4096, 16, padding_idx=0)
        self.encoder = nn.Linear(OBS - CARD_SLOTS + CARD_SLOTS * 16, hidden)
        self.heads = nn.Linear(hidden, ACTIONS + 1)

    def forward(self, x, mask):
        indices = x[:, BASE:BASE + CARD_SLOTS].long()
        vectors = self.embedding(indices).flatten(1)
        features = torch.cat((x[:, :BASE], vectors, x[:, BASE + CARD_SLOTS:]), dim=1)
        scores = self.heads(torch.tanh(self.encoder(features)))
        logits = scores[:, :ACTIONS].masked_fill(~mask, -torch.inf)
        return torch.log_softmax(logits, -1), scores[:, ACTIONS]


class Inference:
    """Single GPU, fixed lanes. Only the input buffers and model parameters change."""
    @torch.no_grad()
    def __init__(self, model, games, graph, inference_lanes=None):
        self.model = model
        lanes = games if inference_lanes is None else inference_lanes
        if not 1 <= games <= lanes <= 4096:
            raise ValueError("invalid inference size")
        self.games = games
        # A fixed GEMM shape can reproduce a larger reference batch. Padding is
        # constant, never consumes game RNG and never enters a trajectory.
        # Packed input, with aligned FP32 observations followed by byte masks.
        # Pin once. Graph capture keeps the same CPU and GPU addresses across turns.
        split = lanes * OBS * 4
        self.host = torch.zeros(split + lanes * ACTIONS, dtype=torch.uint8, pin_memory=True)
        self.host[split:].fill_(1)
        self.device = self.host.to("cuda")
        self.obs = self.host[:split].view(torch.float32).view(lanes, OBS)[:games].numpy()
        self.legal = self.host[split:].view(torch.bool).view(lanes, ACTIONS)[:games].numpy()
        self.x = self.device[:split].view(torch.float32).view(lanes, OBS)
        self.mask = self.device[split:].view(torch.bool).view(lanes, ACTIONS)
        self.host_actions = torch.empty(games, dtype=torch.uint8, pin_memory=True)
        self.ids = self.host_actions.numpy()
        self.noise = torch.zeros_like(self.mask, dtype=torch.float32)
        self.live_noise = self.noise[:games]
        self.sampled = False
        self.graph = None
        stream = torch.cuda.Stream()
        stream.wait_stream(torch.cuda.current_stream())
        with torch.cuda.stream(stream):
            for _ in range(3):
                self.forward()
            if graph:
                self.graph = torch.cuda.CUDAGraph()
                with torch.cuda.graph(self.graph, stream=stream):
                    self.outputs = self.forward()
        # Warmup also uses the pinned buffers. Finish before their first CPU write.
        stream.synchronize()

    @torch.no_grad()
    def forward(self):
        if self.games == self.x.size(0):
            self.device.copy_(self.host, non_blocking=True)
        else:
            # Padded rows stay resident. Moving them would dominate small groups.
            split = self.x.numel() * self.x.element_size()
            end = split + self.games * ACTIONS
            self.device[:self.games * OBS * 4].copy_(self.host[:self.games * OBS * 4], non_blocking=True)
            self.device[split:end].copy_(self.host[split:end], non_blocking=True)
        logp, values = self.model(self.x, self.mask)
        actions = (logp + self.noise).argmax(-1)
        chosen = logp.gather(1, actions[:, None]).squeeze(1)
        valid = torch.isfinite(chosen) & torch.isfinite(values)
        ids = torch.where(valid, actions, 253).byte()
        self.host_actions.copy_(ids[:self.games], non_blocking=True)
        return ids, chosen, values

    def step(self, obs, mask, generator):
        self.obs[:] = obs
        self.legal[:] = mask
        outputs = self.submit(generator)
        torch.cuda.current_stream().synchronize()
        return outputs

    def submit(self, generator):
        """Wait for the submitting stream before reading IDs or reusing pinned inputs."""
        if generator is None:
            if self.sampled:
                self.live_noise.zero_()
                self.sampled = False
        else:
            # Gumbel-max. Sampling stays outside capture with its own CUDA generator.
            self.live_noise.exponential_(generator=generator).log_().neg_()
            self.sampled = True
        if self.graph is None:
            outputs = self.forward()
        else:
            self.graph.replay()
            outputs = self.outputs  # storage is overwritten on replay
        if self.games == self.x.size(0):
            return outputs
        return tuple(value[:self.games] for value in outputs)


def rollout(env, policy, generator, match):
    """One generator owns a group. Inference and graph output copies stay on one thread."""
    frame = env.frame
    records = []
    digest = hashlib.sha256()
    lanes = np.arange(policy.games)
    stream = torch.cuda.current_stream()
    while True:
        live = frame["status"] == 0
        if not live.any():
            digest.update(frame)
            break
        policy.obs[:] = frame["obs"]
        policy.legal[:] = frame["legal"]
        policy.legal[~live, 0] = True  # dummy rows stay out of the loss
        _, logp, values = policy.submit(generator)
        # Hash the immutable Rust frame while CUDA copies, evaluates and returns IDs.
        digest.update(frame)
        if generator is not None:
            obs, mask = policy.obs.copy(), policy.legal.copy()
        stream.synchronize()
        ids = policy.ids if generator is None else policy.ids.copy()
        if match is not None:
            ids = match.select(frame, policy)
        if (ids >= ACTIONS).any() or not policy.legal[lanes, ids].all():
            raise RuntimeError("invalid GPU action")
        digest.update(ids)
        if generator is not None:
            # Clone before the next graph replay. Keep only active rows during update.
            records.append((live, frame["seat"].copy(), obs, mask, ids,
                            torch.stack((logp, values))))
        frame = yield np.where(live, ids, np.uint8(254))
    return records, frame["status"].astype(int) - 1, digest.hexdigest()


def collect(envs, policy, generators, pool, inflight, matchups=None):
    """One outstanding step per group. Drain one model version before any update."""
    streams = [rollout(env, policy, gen, matchups[j] if matchups else None)
               for j, (env, gen) in enumerate(zip(envs, generators, strict=True))]
    results = [None] * len(streams)
    if pool is None:
        for j, stream in enumerate(streams):
            frame = None
            while True:
                try:
                    actions = stream.send(frame)
                except StopIteration as done:
                    results[j] = done.value
                    break
                frame = envs[j].step(actions)
        return results

    # One token per active group moves between requests, I/O and ready.
    # The number of queued frames cannot exceed inflight, even on early exit.
    ready = SimpleQueue()
    requests = SimpleQueue()

    def exchange():
        while (job := requests.get()) is not None:
            j, actions = job
            try:
                ready.put((j, envs[j].step(actions)))
            except BaseException as exc:
                ready.put((j, exc))
                return

    waiting = iter(range(len(streams)))
    tasks = []
    try:
        for _ in range(inflight):
            tasks.append(pool.submit(exchange))
            ready.put((next(waiting), None))
        remaining = len(streams)
        while remaining:
            j, frame = ready.get()
            if isinstance(frame, BaseException):
                raise frame
            try:
                actions = streams[j].send(frame)
            except StopIteration as done:
                results[j] = done.value
                remaining -= 1
                other = next(waiting, None)
                if other is not None:
                    ready.put((other, None))
            else:
                requests.put((j, actions))
    finally:
        for _ in tasks:
            requests.put(None)
        for task in tasks:
            task.result()
    return results


def examples(records, winners, _trace):
    live, seats, obs, masks, actions, outputs = zip(*records)
    # Discard the entire history of each truncated game, including earlier live steps.
    done = winners < 2
    live = np.stack(live) & done[None, :]
    old, values = torch.stack(outputs, dim=1).cpu().numpy()
    adv, returns = seat_gae(live[:, done], np.stack(seats)[:, done], values[:, done], winners[done])
    return (np.stack(obs)[live], np.stack(masks)[live], np.stack(actions)[live].astype(np.int64),
            old[live], adv, returns)


def update(model, optimizer, groups, generator, args):
    # GAE is local to a game. Normalize and shuffle only after restoring group order.
    columns = list(zip(*(examples(*group) for group in groups if (group[1] < 2).any())))
    arrays = [c[0] if len(c) == 1 else np.concatenate(c) for c in columns]
    adv = arrays[4]
    arrays[4] = (adv - adv.mean()) / (adv.std() + 1e-8)
    x, mask, ids, old, adv, target = [torch.as_tensor(v, device="cuda") for v in arrays]
    losses = []
    for _ in range(args.epochs):
        order = torch.randperm(len(x), device="cuda", generator=generator)
        for i in order.split(args.minibatch):
            logp, value = model(x[i], mask[i])
            selected = logp.gather(1, ids[i, None]).squeeze(1)
            ratio = (selected - old[i]).exp()
            clipped = torch.minimum(ratio * adv[i], ratio.clamp(0.8, 1.2) * adv[i])
            entropy = -(logp.exp() * logp.masked_fill(~mask[i], 0)).sum(1)
            loss = (-clipped + 0.5 * (value - target[i]).square() - 0.01 * entropy).mean()
            optimizer.zero_grad(set_to_none=True)
            loss.backward()
            nn.utils.clip_grad_norm_(model.parameters(), 0.5, error_if_nonfinite=True)
            optimizer.step()
            losses.append(loss.detach())
    result = torch.stack(losses).mean().item()
    if not math.isfinite(result) or not all(torch.isfinite(p).all() for p in model.parameters()):
        raise ValueError("nonfinite update")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--games", type=int, default=32)
    parser.add_argument("--workers", type=int, default=4, help="Rust workers per group")
    parser.add_argument("--groups", type=int, default=1, help="groups of --games lanes per update")
    parser.add_argument("--inflight", type=int, default=1, help="maximum concurrent groups")
    parser.add_argument("--inference-lanes", type=int, help="fixed forward pass size, at least --games")
    parser.add_argument("--seed", type=int, default=0)
    parser.add_argument("--hidden", type=int, default=128)
    parser.add_argument("--classes", type=int, nargs=2, default=[1, 2])
    parser.add_argument("--decks", type=Path)
    parser.add_argument("--updates", type=int, default=1)
    parser.add_argument("--epochs", type=int, default=2)
    parser.add_argument("--minibatch", type=int, default=512)
    parser.add_argument("--limit", type=int, default=1200)
    parser.add_argument("--eager", action="store_true")
    parser.add_argument("--eval", action="store_true", help="greedy evaluation without updates")
    parser.add_argument("--opponent", default="self", help="self, random or a compatible checkpoint path")
    parser.add_argument("--save-every", type=int, default=5, help="checkpoint interval in successful updates")
    parser.add_argument("--no-save", action="store_true", help="explicitly disable automatic snapshots for benchmarks")
    parser.add_argument("--checkpoint", type=Path)
    parser.add_argument("--import-legacy", action="store_true",
                        help="resume a trusted V1 CUDA v2 run with identical source and config")
    parser.add_argument("--save", type=Path, help="new path, never overwrites a checkpoint")
    args = parser.parse_args()
    if min(args.games, args.workers, args.hidden, args.limit, args.epochs, args.updates,
           args.minibatch) <= 0 or args.seed < 0 or args.games > 4096 or args.workers > 128:
        parser.error("invalid sizes or seed")
    if not 1 <= args.inflight <= args.groups or args.groups * args.games > 4096 or args.groups * args.workers > 128:
        parser.error("expected 1 <= inflight <= groups, up to 4096 lanes and 128 total workers")
    if args.inference_lanes is None:
        args.inference_lanes = args.games
    if not args.games <= args.inference_lanes <= 4096:
        parser.error("expected games <= inference-lanes <= 4096")
    if args.save_every < 1 or (args.no_save and args.save):
        parser.error("expected positive --save-every and at most one of --save and --no-save")
    if args.opponent != "self" and not args.eval:
        parser.error("--opponent requires --eval")
    if not args.eval and not args.no_save and not args.save:
        args.save = ROOT / "rust/target/v1_runs" / uuid.uuid4().hex / "final.pt"
    if args.save and (args.eval or args.save.exists() or intermediate(args.save, 1).parent.exists()):
        parser.error("training needs a new output path")
    if args.import_legacy and (args.eval or not args.checkpoint or not args.save or
                               args.checkpoint.resolve().parent == args.save.resolve().parent):
        parser.error("--import-legacy requires training from --checkpoint in a separate output directory")
    if not torch.cuda.is_available():
        parser.error("PyTorch CUDA required")
    torch.use_deterministic_algorithms(True)
    torch.manual_seed(args.seed)
    torch.set_float32_matmul_precision("highest")
    model = ActorCritic(args.hidden).cuda()
    optimizer = torch.optim.Adam(model.parameters(), lr=3e-4)
    contract = training_contract()
    config = dict(games=args.games, classes=args.classes, hidden=args.hidden, seed=args.seed,
                  source=source_hash(args.decks), limit=args.limit, epochs=args.epochs, minibatch=args.minibatch)
    if args.groups > 1:
        config["groups"] = args.groups
    if args.inference_lanes != args.games:
        config["inference_lanes"] = args.inference_lanes
    start = updates = 0
    if args.checkpoint:
        state = read_checkpoint(args.checkpoint, config, evaluation=args.eval, import_legacy=args.import_legacy)
        model.load_state_dict(state["model"])
        if not args.eval:
            optimizer.load_state_dict(state["optimizer"])
            start, updates = state["rounds"], state["updates"]
    model.eval()
    policy = Inference(model, args.games, not args.eager, args.inference_lanes)
    prior_updates = updates
    score = Score()
    opponent = None
    if args.opponent not in ("self", "random"):
        rival = ActorCritic(args.hidden)
        rival.load_state_dict(read_checkpoint(Path(args.opponent), config, evaluation=True)["model"])
        opponent = Inference(rival.cuda().eval(), args.games, not args.eager, args.inference_lanes)
    total = args.games * args.groups
    with ExitStack() as stack:
        envs = [stack.enter_context(Batch(
            args.games, args.workers, args.seed + start * total + j * args.games,
            args.classes, args.limit, args.decks, total if args.groups > 1 else None))
            for j in range(args.groups)]
        pool = (stack.enter_context(ThreadPoolExecutor(max_workers=args.inflight))
                if args.inflight > 1 else None)
        for i in range(start, start + args.updates):
            if i != start:
                for env in envs:
                    env.reset()
            offset = args.seed + i * args.groups
            generators = [None if args.eval else torch.Generator(device="cuda").manual_seed(offset+j)
                          for j in range(args.groups)]
            t = time.perf_counter()
            matches = None
            if args.eval and args.opponent != "self":
                matches = [Matchup(args.games, i * total + j * args.games, args.seed, opponent)
                           for j in range(args.groups)]
            groups = collect(envs, policy, generators, pool, args.inflight, matches)
            elapsed = time.perf_counter() - t
            winners = np.concatenate([g[1] for g in groups])
            completed = winners[winners < 2]
            traces = [g[2] for g in groups]
            digest = traces[0] if len(traces) == 1 else hashlib.sha256("".join(traces).encode()).hexdigest()
            stats = dict(index=i, graphs=not args.eager, trace=digest, games=total,
                         completed=len(completed), truncated=total-len(completed),
                         wins=np.bincount(completed, minlength=2).tolist(),
                         rollout_s=elapsed, games_s=total/elapsed)
            if args.groups > 1:
                stats.update(group_traces=traces, inflight=args.inflight)
            if args.inference_lanes != args.games:
                stats["inference_lanes"] = args.inference_lanes
            if matches:
                stats["opponent"] = args.opponent
                stats["evaluation"] = score.record(groups, matches)
            if not args.eval and len(completed):
                model.train()
                t = time.perf_counter()
                stats["loss"] = update(model, optimizer, groups, generators[0], args)
                stats["training_s"] = time.perf_counter()-t
                model.eval()
                updates += 1
            if not args.eval:
                stats["updates"] = updates
                stats["skipped"] = not len(completed)
                if args.save and updates > prior_updates:
                    final = i + 1 == start + args.updates
                    if final or (len(completed) and (updates == prior_updates + 1 or updates % args.save_every == 0)):
                        path = args.save if final else intermediate(args.save, i+1)
                        write_checkpoint(path, model, optimizer, config, i+1, updates, contract=contract)
                        stats["saved"] = str(path)
            print(json.dumps(stats), flush=True)


if __name__ == "__main__":
    main()
