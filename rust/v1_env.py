"""Binary client of the Rust V1 simulator. All requests and replies are in lane order."""
from pathlib import Path
import subprocess
import sys
import numpy as np

ROOT = Path(__file__).resolve().parent.parent
BIN = ROOT / "rust/target/native/release" / ("v1_batch.exe" if sys.platform == "win32" else "v1_batch")
BASE, CARD_SLOTS, OPTION_FEATURES = 304, 35, 64
OBS, ACTIONS = BASE + CARD_SLOTS + OPTION_FEATURES, 112
ROW = np.dtype([("seat", "u1"), ("status", "u1"), ("padding", "u2"),
                ("legal", "u1", ACTIONS), ("obs", "<f4", OBS)])


class Batch:
    def __init__(self, games, workers, seed, classes, limit=1200, decks=None, seed_stride=None):
        self.games = games
        cmd = [BIN, "--games", str(games), "--workers", str(workers), "--seed", str(seed),
               "--classes", *map(str, classes), "--limit", str(limit)]
        if seed_stride is not None:
            cmd.extend(["--seed-stride", str(seed_stride)])
        if decks:
            cmd.extend(["--decks", str(Path(decks).resolve())])
        self.pipe = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, cwd=ROOT)
        try:
            if self.pipe.stdout.read(4) != b"SWB2":
                raise RuntimeError("expected SWB2, rebuild v1_batch in rust/target/native")
            self._read()
        except BaseException:
            self.close()
            raise

    def _read(self):
        data = self.pipe.stdout.read(ROW.itemsize * self.games)
        if len(data) != ROW.itemsize * self.games:
            raise RuntimeError("incomplete Rust frame, discarding batch")
        self.frame = np.frombuffer(data, dtype=ROW)
        return self.frame

    def step(self, actions):
        if actions.dtype != np.uint8 or actions.shape != (self.games,):
            raise ValueError("one uint8 action required per lane")
        self.pipe.stdin.write(actions.tobytes())
        self.pipe.stdin.flush()
        return self._read()

    def reset(self):
        if not self.frame["status"].all():
            raise ValueError("cannot discard an active game")
        return self.step(np.full(self.games, 255, dtype=np.uint8))

    def close(self):
        try:
            self.pipe.stdin.close()
        finally:
            self.pipe.stdout.close()
            self.pipe.wait()

    def __enter__(self):
        return self

    def __exit__(self, exc_type, exc, traceback):
        self.close()
        if exc_type is None and self.pipe.returncode:
            raise RuntimeError(f"worker exited with {self.pipe.returncode}")
