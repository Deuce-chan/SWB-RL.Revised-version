# Rust performance benchmarks

[Back to README](../README.md) · [日本語版](rust-benchmarks.ja.md)

The Rust V1 simulator with GPU inference ran **50.9% more games per second, up from 2,484.45 to 3,749.07**. The adopted version beat the baseline in all 100 paired trials with identical seeds, outcomes, and game traces.

## Throughput by change

Each row includes the changes above it. Games per second is 512 divided by the median trial duration in seconds. All gains are relative to the baseline.

| Change | Median ms per 512 games | Games/s | Gain |
|---|---:|---:|---:|
| Baseline (`before`) | 206.08 | 2,484.45 | — |
| Batch input transfers using pinned memory (`packed`) | 171.01 | 2,994.02 | +20.5% |
| Overlap trace hashing with inference (`overlap`) | 149.33 | 3,428.74 | +38.0% |
| Reuse communication threads (`queue`) | 143.49 | 3,568.08 | +43.6% |
| Synchronize only the inference stream (adopted) (`stream`) | 136.57 | 3,749.07 | +50.9% |

Other CPU tests ran during part of the benchmark. Once they finished, we repeated the comparison with different seeds. Throughput rose **58.5%**, from 2,354.54 to 3,731.55 games per second. The adopted version won all 48 paired trials.

## Inference latency

We timed 2,048 batches of 256 rows per version, starting when the CPU inputs were ready and ending when the CPU could read the action IDs. This includes transfers and inference and excludes Rust game simulation.

| Metric | Baseline | Adopted version |
|---|---:|---:|
| Median | 163.0 µs | 134.1 µs |
| 95th percentile | 509.6 µs | 185.1 µs |

## Setup and correctness checks

- December 22, 2026. Windows x64, Core Ultra 7 265K, RTX 4070 Ti SUPER. All variants used the same profile-guided Rust build and identical initial V1 model weights.
- FP32, CUDA Graphs, two groups of 256 games with four workers each. We rotated the order of five variants across 100 trials per variant, totaling 256,000 games. Timings include simulation, communication, inference, legality checks, and trace hashing. They exclude initialization and PPO updates.
- All 92,836 frames across 392 standard seeds and 528 additional cases matched the reference based on the Japanese card text. Across 22,733 GPU decisions, action IDs, values, and log probabilities for the selected action and all 112 actions matched bit for bit. Losses, weights, and Adam state also matched after two PPO updates.
- These performance figures apply to V1 on this PC. The benchmark did not measure V4.1, Colab, or other GPUs.

[Main trials (CSV)](../rust/transfer_trials.csv) · [Independent repeat (CSV)](../rust/transfer_isolated.csv) · [Verification code](../rust/transfer_check.py) · [Detailed notes in Japanese](../rust/TRANSFERS.md)
