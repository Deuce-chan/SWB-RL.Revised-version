# Rust setup and usage

[Back to README](../README.md) · [日本語版](rust-setup.ja.md)

These instructions use PowerShell on Windows x64. For CPU self-play, stop after step 2. Steps 3–5 connect the Rust simulator to PyTorch in Python to run the V1 model on an NVIDIA GPU.

## 1. Install prerequisites and build

Install [Git](https://git-scm.com/downloads/win), [stable Rust](https://rustup.rs/) with the MSVC toolchain, and [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with Desktop development with C++ and the Windows SDK. We tested with Rust 1.100.1.

~~~powershell
git clone https://github.com/Deuce-chan/SWB-RL.Revised-version.git
Set-Location SWB-RL.Revised-version
~~~

If you already have a checkout, skip the two commands above and open its root directory. Run all remaining commands there, alongside data, swb, and rust. The repository includes the card database and rules.

~~~powershell
cargo build --locked --release --manifest-path rust/Cargo.toml --bins
if ($LASTEXITCODE -ne 0) { throw "Rust build failed" }
~~~

The first build needs internet access to fetch missing dependencies. This standard release build writes to rust/target/release. Use a separate checkout if you need to preserve a profile-guided build in that directory.

## 2. Run 100 games on the CPU

~~~powershell
.\rust\target\release\basic_self_play.exe --games 100 --seed 0 --mulligan-policy curve --tactics
~~~

This smoke test uses only basic followers. Look for `games` equal to 100 and two `wins` counts that sum to 100. With `--tactics`, each player scores moves using the public board and their own hand. Omit it to sample legal moves randomly after the mulligan.

## 3. Prepare Python for GPU inference

Install an NVIDIA driver and Python 3.12. The example uses the versions from the test system, PyTorch 2.13.0 with CUDA 13.0 wheels and NumPy 2.5.5. For a different CUDA setup, choose a compatible command from the [PyTorch installation guide](https://pytorch.org/get-started/locally/).

~~~powershell
py -3.12 -m venv .venv-cuda
$py = '.\.venv-cuda\Scripts\python.exe'
& $py -m pip install numpy==2.5.5
& $py -m pip install torch==2.13.0 --index-url https://download.pytorch.org/whl/cu130
& $py -c "import torch; print(torch.__version__, torch.cuda.is_available())"
~~~

Look for `True` at the end of the output. If it says `False`, check your driver and whether the installed PyTorch build supports CUDA. In a new PowerShell session, repeat the line that sets `$py`.

## 4. Check parallel play and evaluate on the GPU

~~~powershell
& $py -B rust/batch_check.py --games 64 --rounds 2 --workers 1 4
& $py -B rust/cuda_ppo.py --eval --games 256 --workers 4 --groups 2 --inflight 2 --updates 2
~~~

The first command compares game traces with one and four workers. The second runs two groups of 256 games concurrently with four workers each, evaluating 512 games twice. Read `games_s` for games per second and `trace` for the game trace hash. This speed check uses initial weights and performs no training.

## 5. Save and resume PPO training

~~~powershell
New-Item -ItemType Directory -Force -Path runs | Out-Null
& $py -B rust/cuda_ppo.py --games 32 --updates 2 --save runs/v1-02.pt
& $py -B rust/cuda_ppo.py --games 32 --updates 2 --checkpoint runs/v1-02.pt --save runs/v1-04.pt
& $py -B rust/cuda_ppo.py --games 32 --eval --checkpoint runs/v1-04.pt
~~~

Save after two updates, resume for two more, then evaluate the resulting model. Give `--save` a new filename each time. When resuming, keep the game count, groups, inference lanes, seed, model settings, database, decks, and rules consistent with the saved run. V1 cannot load V4.1 checkpoints.

If the worker is missing, check that step 1 produced `rust/target/release/v1_batch.exe`. The published benchmarks used a profile-guided build. Throughput may differ with the standard build.

[Benchmarks](rust-benchmarks.md) · [Card fixes](rust-fixes.md)
