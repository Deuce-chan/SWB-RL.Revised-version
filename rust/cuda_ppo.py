"""CUDA Graph inference and PPO updates on Rust V1 self-play, never V4.1 data."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from queue import SimpleQueue
import hashlib
import json
import math
from pathlib import Path
import time

import numpy as np
import torch
from torch import nn
from v1_env import Batch, ACTIONS, OBS, ROOT

FORMAT = "swb-rust-v1-cuda-1"


class ActorCritic(nn.Module):
    def __init__(self, hidden):
        super().__init__()
        self.encoder = nn.Linear(OBS, hidden)
        self.heads = nn.Linear(hidden, ACTIONS + 1)

    def forward(self, x, mask):
        scores = self.heads(torch.tanh(self.encoder(x)))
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


def rollout(env, policy, generator):
    """One generator owns a group. Inference and graph output copies stay on one thread."""
    frame = env.frame
    records = []
    digest = hashlib.sha256()
    lanes = np.arange(policy.games)
    stream = torch.cuda.current_stream()
    while True:
        if (frame["status"] == 3).any():
            raise RuntimeError("truncated lane: no update or checkpoint for this batch")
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
        if (ids >= ACTIONS).any() or not policy.legal[lanes, ids].all():
            raise RuntimeError("invalid GPU action")
        digest.update(ids)
        if generator is not None:
            # Clone before the next graph replay. Keep only active rows during update.
            records.append((live, frame["seat"].copy(), obs, mask, ids,
                            torch.stack((logp, values))))
        frame = yield np.where(live, ids, np.uint8(254))
    return records, frame["status"].astype(int) - 1, digest.hexdigest()


def collect(envs, policy, generators, pool, inflight):
    """One outstanding step per group. Drain one model version before any update."""
    streams = [rollout(env, policy, gen) for env, gen in zip(envs, generators)]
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


def seat_gae(live, seats, values, winners, gamma=0.99, lam=0.95):
    """A terminal +1/-1 is paid at each seat's own last decision."""
    state = np.zeros((2, len(winners)), dtype=np.float32)
    trace = np.zeros_like(state)
    seen = np.zeros_like(state, dtype=bool)
    advantages = np.zeros_like(values)
    for t in reversed(range(len(live))):
        lanes = np.flatnonzero(live[t])
        seat = seats[t, lanes]
        key = (seat, lanes)
        reward = np.where(seen[key], 0, np.where(winners[lanes] == seat, 1, -1))
        delta = reward + gamma * state[key] - values[t, lanes]
        trace[key] = delta + gamma * lam * trace[key]
        state[key] = values[t, lanes]
        seen[key] = True
        advantages[t, lanes] = trace[key]
    return advantages[live], (advantages + values)[live]


def examples(records, winners, _trace):
    live, seats, obs, masks, actions, outputs = zip(*records)
    live = np.stack(live)
    old, values = torch.stack(outputs, dim=1).cpu().numpy()
    adv, returns = seat_gae(live, np.stack(seats), values, winners)
    return (np.stack(obs)[live], np.stack(masks)[live], np.stack(actions)[live].astype(np.int64),
            old[live], adv, returns)


def update(model, optimizer, groups, generator, args):
    # GAE is local to a game. Normalize and shuffle only after restoring group order.
    columns = list(zip(*(examples(*group) for group in groups)))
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


def source_hash(decks):
    digest = hashlib.sha256()
    for path in [ROOT/"data/cards.sqlite3", *sorted((ROOT/"data/rules").rglob("*.json")),
                 *([decks] if decks else [])]:
        digest.update(hashlib.sha256(path.read_bytes()).digest())
    return digest.hexdigest()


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
    parser.add_argument("--eval", action="store_true", help="greedy self-play only")
    parser.add_argument("--checkpoint", type=Path)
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
    if args.save and (args.eval or args.save.exists()):
        parser.error("training needs a new output path")
    if not torch.cuda.is_available():
        parser.error("PyTorch CUDA required")
    torch.manual_seed(args.seed)
    torch.set_float32_matmul_precision("highest")
    model = ActorCritic(args.hidden).cuda()
    optimizer = torch.optim.Adam(model.parameters(), lr=3e-4)
    config = dict(games=args.games, classes=args.classes, hidden=args.hidden, seed=args.seed,
                  source=source_hash(args.decks), epochs=args.epochs, minibatch=args.minibatch)
    if args.groups > 1:
        config["groups"] = args.groups
    if args.inference_lanes != args.games:
        config["inference_lanes"] = args.inference_lanes
    start = 0
    if args.checkpoint:
        state = torch.load(args.checkpoint, map_location="cpu", weights_only=True)
        if state["format"] != FORMAT or state["config"] != config:
            raise ValueError("expected a matching Rust V1 CUDA snapshot and configuration")
        model.load_state_dict(state["model"])
        optimizer.load_state_dict(state["optimizer"])
        start = state["updates"]
    model.eval()
    policy = Inference(model, args.games, not args.eager, args.inference_lanes)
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
            groups = collect(envs, policy, generators, pool, args.inflight)
            elapsed = time.perf_counter() - t
            winners = np.concatenate([g[1] for g in groups])
            traces = [g[2] for g in groups]
            digest = traces[0] if len(traces) == 1 else hashlib.sha256("".join(traces).encode()).hexdigest()
            stats = dict(index=i, graphs=not args.eager, trace=digest, games=total,
                         wins=np.bincount(winners, minlength=2).tolist(),
                         rollout_s=elapsed, games_s=total/elapsed)
            if args.groups > 1:
                stats.update(group_traces=traces, inflight=args.inflight)
            if args.inference_lanes != args.games:
                stats["inference_lanes"] = args.inference_lanes
            if not args.eval:
                model.train()
                t = time.perf_counter()
                stats["loss"] = update(model, optimizer, groups, generators[0], args)
                stats["training_s"] = time.perf_counter()-t
                model.eval()
            print(json.dumps(stats), flush=True)
    if args.save:
        with args.save.open("xb") as f:
            torch.save(dict(format=FORMAT, config=config, model=model.state_dict(),
                            optimizer=optimizer.state_dict(), updates=start+args.updates), f)


if __name__ == "__main__":
    main()
