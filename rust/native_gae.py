"""Numpy boundary for the Rust V1 seat-wise GAE calculation."""
import ctypes as ct
from functools import lru_cache
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile

import numpy as np


@lru_cache(maxsize=1)
def _kernel():
    source = Path(__file__).resolve().with_name("seat_gae.rs")
    suffix = ".dll" if sys.platform == "win32" else ".dylib" if sys.platform == "darwin" else ".so"
    key = hashlib.sha256(source.read_bytes()).hexdigest()[:24]
    dest = source.parent / "target" / "gae" / ("seat_" + key + suffix)
    if not dest.is_file():
        dest.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=dest.parent) as folder:
            temp = Path(folder) / dest.name
            subprocess.run(["rustc", "--edition=2024", "--crate-type=cdylib",
                            "-O", str(source), "-o", str(temp)], check=True)
            try:
                temp.replace(dest)
            except PermissionError:
                # A concurrent process may have already loaded this exact DLL on Windows.
                if not dest.is_file():
                    raise
    func = ct.CDLL(str(dest)).swb_gae_v1
    def array(dtype, rank, output=False):
        flags = ("C_CONTIGUOUS", "ALIGNED") + (("WRITEABLE",) if output else ())
        return np.ctypeslib.ndpointer(dtype=dtype, ndim=rank, flags=flags)
    func.argtypes = [ct.c_size_t] * 3 + [ct.c_float] * 2 + [
        array(np.bool_, 2), array(np.uint8, 2), array(np.float32, 2),
        array(np.uint8, 1), array(np.float32, 1, True), array(np.float32, 1, True)]
    func.restype = ct.c_int
    return func


def seat_gae(live, seats, values, winners, gamma=0.99, lam=0.95):
    """Return compact time-major arrays, retaining only live decisions."""
    if (live.ndim != 2 or live.shape != seats.shape or live.shape != values.shape
            or winners.shape != (live.shape[1],) or live.dtype != np.bool_
            or values.dtype != np.float32):
        raise ValueError("invalid V1 rollout shape or dtype")
    if not np.isin(winners, (0, 1)).all():
        raise ValueError("unfinished V1 games")
    if seats.dtype != np.uint8 and not np.isin(seats[live], (0, 1)).all():
        raise ValueError("invalid V1 seat")
    n = np.count_nonzero(live)
    adv = np.empty(n, dtype=np.float32)
    returns = np.empty_like(adv)
    rc = _kernel()(*live.shape, n, gamma, gamma * lam,
                   np.require(live, requirements=["C", "A"]),
                   np.require(seats, dtype=np.uint8, requirements=["C", "A"]),
                   np.require(values, requirements=["C", "A"]),
                   np.require(winners, dtype=np.uint8, requirements=["C", "A"]),
                   adv, returns)
    if rc:
        raise ValueError(f"invalid Rust GAE input ({rc})")
    return adv, returns
