"""Compare Rust V1 advantages and returns to the frozen NumPy formula."""
import time
import statistics
import numpy as np
from native_gae import seat_gae


def reference(live, seats, values, winners, gamma=0.99, lam=0.95):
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


def check():
    # Exercise validation at the Python/Rust boundary, including an empty output.
    live = np.array([[False]])
    seats = np.array([[255]], dtype=np.uint8)
    values = np.array([[np.nan]], dtype=np.float32)
    winners = np.array([1])
    for empty in seat_gae(live, seats, values, winners):
        np.testing.assert_equal(empty.shape, (0,))
    for args in ((~live, seats, values, winners), (live, seats, values, -winners),
                 (live, seats, values.astype("d"), winners), (live, seats[:, :0], values, winners),
                 (live, seats, values, winners, np.inf)):
        with np.testing.assert_raises(ValueError):
            seat_gae(*args)
    rng = np.random.default_rng(41)
    for steps, lanes in ((1, 1), (256, 32), (256, 256), (127, 257), (9, 4096)):
        values = rng.uniform(-2, 2, (steps, lanes)).astype("f")
        live = np.arange(steps)[:, None] < rng.integers(1, steps+1, size=lanes)
        seats = rng.integers(2, size=live.shape, dtype=np.uint8)
        seats[~live] = 255
        values[~live] = np.nan
        winners = rng.integers(2, size=lanes)
        args = live, seats, values, winners
        for gamma, lam in ((0.99, 0.95), (0, 1), (1, 1), (0.33333, 0.713)):
            for data in (args, tuple(v[..., ::-1] for v in args)):
                old = reference(*data, gamma, lam)
                new = seat_gae(*data, gamma, lam)
                for a, b in zip(old, new, strict=True):
                    np.testing.assert_array_equal(a.view("u4"), b.view("u4"))
        timings = {reference: [], seat_gae: []}
        for trial in range(51):
            for f in (list(timings) if trial % 2 else reversed(timings)):
                start = time.perf_counter_ns()
                f(*args)
                timings[f].append((time.perf_counter_ns() - start)/1e6)
        before, after = (statistics.median(t) for t in timings.values())
        print(f"{steps}x{lanes} live={live.sum()} numpy_ms={before:.6f} rust_ms={after:.6f} speedup={before/after:.3f}")


if __name__ == "__main__":
    check()
