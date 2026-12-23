"""Identity and crash-safe persistence for Rust V1 CUDA runs."""
import hashlib
import os
from pathlib import Path
import tempfile

import torch
import v1_env

FORMAT = "swb-rust-v1-cuda-2"


def source_hash(decks):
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


def read_checkpoint(path, config, *, evaluation=False):
    state = torch.load(path, map_location="cpu", weights_only=True)
    if state.get("format") != FORMAT:
        raise ValueError("incompatible checkpoint: expected V1 CUDA v2 (SWB2)")
    saved = state["config"]
    keys = ("source", "hidden") if evaluation else config.keys() | saved.keys()
    mismatch = sorted(k for k in keys if saved.get(k) != config.get(k))
    if mismatch:
        raise ValueError("incompatible checkpoint: " + ", ".join(mismatch))
    return state


def write_checkpoint(path, model, optimizer, config, rounds, updates):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = dict(format=FORMAT, config=config, model=model.state_dict(),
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
