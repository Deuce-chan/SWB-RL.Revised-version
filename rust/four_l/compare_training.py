"""Compare trusted Four L checkpoints by parameter order; archive keys contain process addresses."""
import hashlib
import sys
import torch


def inspect(path):
    model = torch.jit.load(str(path), map_location="cpu")
    if not hasattr(model, "deterministic_version") or int(model.deterministic_version.item()) != 1:
        raise ValueError(f"{path}: expected a deterministic Four L v1 checkpoint")
    result = {}
    def tensor(name, value):
        result[name] = (str(value.dtype), tuple(value.shape),
                        hashlib.sha256(value.contiguous().numpy().tobytes()).hexdigest())
    tensor("image", model.image)
    tensor("next", model.next)
    if hasattr(model, "training_contract_v1"):
        tensor("training_contract_v1", model.training_contract_v1)
    groups = model.adam.param_groups
    if int(getattr(groups, "param_groups/size")) != 1:
        raise ValueError("unexpected optimizer groups")
    group = getattr(groups, "param_groups/0")
    size = int(getattr(group, "params/size"))
    if size != 132:
        raise ValueError("unexpected Four L parameter count")
    for opt in ("lr", "betas", "eps", "weight_decay", "amsgrad"):
        result[opt] = getattr(group.options, opt)
    state = dict(model.adam.state.named_children())
    for i in range(size):
        key = getattr(group, f"params/{i}")
        row = state.pop(key, None)
        if row is not None:
            result[f"step/{i}"] = int(row.step)
            tensor(f"m/{i}", row.exp_avg)
            tensor(f"v/{i}", row.exp_avg_sq)
    if state or not any(k.startswith("step/") for k in result):
        raise ValueError("invalid Adam mapping")
    return result


def compare(paths):
    baseline = inspect(paths[0])
    for path in paths[1:]:
        candidate = inspect(path)
        changed = sorted(k for k in baseline.keys() | candidate.keys()
                         if baseline.get(k) != candidate.get(k))
        if changed:
            raise ValueError(f"{path}: {len(changed)} different entries including {changed[:5]}")
    print(f"matched {len(paths)} checkpoints, {len(baseline)} entries")


if __name__ == "__main__":
    if len(sys.argv) < 3:
        raise SystemExit("pass two or more checkpoints")
    compare(sys.argv[1:])
