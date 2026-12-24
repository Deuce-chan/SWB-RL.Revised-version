"""Identity and crash-safe persistence for Rust V1 CUDA runs."""
import hashlib
import json
import os
from pathlib import Path
import tempfile

import torch
import v1_env

FORMAT = "swb-rust-v1-cuda-3"
LEGACY = "swb-rust-v1-cuda-2"


def training_contract() -> dict[str, str | int]:
    """Bump semantic revisions for changes that keep tensor shapes intact."""
    schema = v1_env.ROOT / "swb/engine/rule_contract.json"
    canonical = json.dumps(json.loads(schema.read_bytes()), sort_keys=True, separators=(",", ":"))
    return {
        "schema": hashlib.sha256(canonical.encode()).hexdigest(),
        "model": "swb2-embedding-4096x16-tanh-1",
        "observation": "swb2-fp32-1",
        "base": v1_env.BASE,
        "card_slots": v1_env.CARD_SLOTS,
        "option_features": v1_env.OPTION_FEATURES,
        "observation_width": v1_env.OBS,
        "action": "swb2-mask-1",
        "actions": v1_env.ACTIONS,
        "optimizer": "ppo-seat-gae-adam-1",
    }


def source_hash(decks: Path | None) -> str:
    root = v1_env.ROOT
    rust = root / "rust"
    digest = hashlib.sha256()
    paths = [root / "data/cards.sqlite3", *sorted((root / "data/rules").rglob("*.json")),
             rust / "Cargo.toml", rust / "Cargo.lock", rust / "seat_gae.rs",
             *sorted((rust / "src").rglob("*.rs"))]
    # A rebuilt worker can differ even if its checkout hasn't changed.
    sources = [(path.relative_to(root).as_posix(), path) for path in paths]
    sources.append(("worker", v1_env.BIN))
    if decks:
        sources.append(("decks", decks))
    for name, path in sources:
        with path.open("rb") as stream:
            digest.update(name.encode("utf-8") + b"\0")
            digest.update(hashlib.file_digest(stream, "sha256").digest())
    return digest.hexdigest()


def read_checkpoint(path, config, *, evaluation=False, import_legacy=False):
    state = torch.load(path, map_location="cpu", weights_only=True)
    if not isinstance(state, dict) or state.get("format") not in (FORMAT, LEGACY):
        raise ValueError("incompatible checkpoint: expected V1 CUDA v3 (SWB2)")
    if state["format"] == LEGACY:
        if not evaluation and not import_legacy:
            raise ValueError("incompatible checkpoint: V1 CUDA v2 training requires --import-legacy")
    else:
        if import_legacy:
            raise ValueError("incompatible checkpoint: --import-legacy requires V1 CUDA v2")
        expected = training_contract()
        actual = state.get("contract")
        if not isinstance(actual, dict):
            raise ValueError("incompatible checkpoint: missing contract")
        changed = sorted(k for k in actual.keys() | expected.keys()
                         if k not in actual or k not in expected or actual[k] != expected[k])
        if changed:
            raise ValueError("incompatible checkpoint contract: " + ", ".join(changed))
    saved = state.get("config")
    if not isinstance(saved, dict) or not {"source", "hidden"} <= saved.keys() & config.keys():
        raise ValueError("incompatible checkpoint: missing source or hidden")
    if not evaluation:
        rounds, updates = state.get("rounds"), state.get("updates")
        if (type(rounds) is not int or type(updates) is not int
                or not 0 <= updates <= rounds or not isinstance(state.get("optimizer"), dict)):
            raise ValueError("incompatible checkpoint: optimizer or update counters")
    keys = ("source", "hidden") if evaluation else config.keys() | saved.keys()
    mismatch = sorted(k for k in keys if k not in saved or k not in config or saved[k] != config[k])
    if mismatch:
        raise ValueError("incompatible checkpoint: " + ", ".join(mismatch))
    return state


def write_checkpoint(path, model, optimizer, config, rounds, updates, *, contract):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = dict(format=FORMAT, contract=contract, config=config, model=model.state_dict(),
                   optimizer=optimizer.state_dict(), rounds=rounds, updates=updates)
    tmp = tempfile.NamedTemporaryFile(dir=path.parent, suffix=".partial", delete=False)
    try:
        with tmp:
            torch.save(payload, tmp)
            tmp.flush()
            os.fsync(tmp.fileno())
        # Publish the completed file atomically, never replacing an earlier result.
        os.link(tmp.name, path)
    finally:
        Path(tmp.name).unlink(missing_ok=True)


def intermediate(final, rounds):
    return final.parent / (final.name + ".steps") / f"round-{rounds:08d}.pt"
