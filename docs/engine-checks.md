# Checking rule changes and training inputs

[日本語版](engine-checks.ja.md) · [Checkpoint instructions in Japanese](checkpoint-compatibility.ja.md)

## Adding a card

1. Check the original Japanese text and confirmed rulings. Add JSON under `data/rules` and tests for both an activation and a case where it must not activate. Keep the existing training pool until a separate rotation update.
2. When adding a new field or operation, update the [shared contract](../swb/engine/rule_contract.json) and [cross-language examples](../tests/fixtures/rule_contract.json). The loaders reject unknown fields, missing required keys, invalid types and enums, inverted bounds and excessive nesting. Use metadata such as `notes` only where the contract permits it. With the standard directory layout, both loaders check card references against a read-only `data/cards.sqlite3`. A standalone directory without the adjacent database cannot check reference existence. The demo exceptions apply to definition sources only.
3. Python exposes `RuleBook` through `swb/engine/card_rules.py`. Reading, validation, conditions, expressions and targets live in `rule_loader.py`, `rule_validation.py`, `rule_conditions.py`, `rule_expressions.py` and `rule_targets.py`. The effect parsers live in `rule_effects/`. Rust embeds the contract at build time in `rust/src/rulebook/validation.rs`. The engines still execute effects independently. Test the actual game behavior on both sides.
4. Run the following commands at the repository root. If a fixture diverges, check the first differing step against the accepted ruling before proposing any change to the reference data.

## Routine checks

```sh
python -m pip install -e ".[rl,train,qr]"
python -m scripts.run_ci_tests --without-release
python rust/v1_snapshot_check.py
python -m compileall -q swb scripts tests
cargo +stable test --locked --manifest-path rust/Cargo.toml --lib --bins --test native_cli
cargo +stable test --locked --manifest-path rust/Cargo.toml --lib --features four-l copied_fusion_privacy
cargo +stable clippy --locked --manifest-path rust/Cargo.toml --lib --bins --test native_cli -- -D warnings
cargo +stable build --locked --release --manifest-path rust/Cargo.toml --bin swb --bin v1_batch --bin batch_check
python rust/parity_check.py --bin-dir rust/target/release --workers 2
rust/target/release/batch_check --workers 1 2
```

Check out the full Git history for source audits. The portable CI job separates tests that require archived training and audit files. Run `python -m scripts.run_ci_tests --release-only` with those assets installed. Run `python -m unittest discover -s tests -v` for the entire suite. Missing league records and stale historical reports leave those checks unverified.

## Inspecting training inputs

The 920 cases include all 392 standard seeds and cover 92,863 frames. In addition to checking the recorded digest and game state, the replays emit the exact SWB2 row used by the learner. Python independently computes the expected bytes. Each row contains a four-byte header, a 112-byte legal action mask and 403 FP32 values. The 304 base features are followed by 35 card tokens and four features for each of 16 choices. Terminal rows contain zeros except for the result. Fusion uses the dedicated SWB2 action slots. This suite covers the recorded inputs. Untested card branches and reproducibility across different GPUs need separate checks.

The V1 CUDA check used eight games and three workers. CUDA Graphs and eager execution produced the same action trace, results, loss and 20 bit-identical checkpoint tensors. Resuming for another eight games completed the second update.

`ShadowverseEnv` now separates the action codec, mask, observation and cache in `environment_*.py`. Use `env.observation_view()` and `env.action_mask_view()` for read-only access. V3 and later reuse immutable buffers for the same transition. Use `observation()` and `action_mask()` for writable copies. Call `env.invalidate_cache()` after direct state changes in a debugger.

## Resuming training

V1 CUDA v3 checks the contract, observation and action layouts, optimizer, model, Rust sources, worker executable, DB, rules and deck inputs. A different binary can invalidate a checkpoint even after a rebuild of identical sources. V2 training requires a trusted checkpoint, an exact match of the original inputs and configuration, and explicit `--checkpoint` and `--import-legacy` with a fresh output directory. V1 format is unsupported.

Rebuild the Four L executable and DLL together after active runs finish. The training identity covers the initial weights, nine ordered decks, vocabulary, schema, DB, rules, observation width, semantic versions and reply limit. Increment the relevant revision in `rust/four_l/checkpoint.rs` or `rust/v1_snapshot.py` if behavior changes without a shape change. A trusted legacy Four L file carrying deterministic version 1 and no compatibility record can start a separate run via `run.ps1 -Mode extended-learn -Batch 1 -Resume $oldCheckpoint -ImportLegacy`. That command trains once with the current rules and saves in a new directory. The original rules cannot be verified from this file. Import cannot override a mismatch in a current checkpoint.

## Measuring performance

Keep a copy of the previous `v1_batch.exe` built with the same settings. The PowerShell script below alternates five pairs of runs, each with 256 games over six rounds at one and eight workers. It stops if the step counts or output hashes differ.

```powershell
./rust/compare_workers.ps1 -Before $oldWorker -After rust/target/release/v1_batch.exe
```

Four L now transfers training row indices asynchronously from pinned memory. Fusing selection across 112 actions is optional. Install matching CUDA Toolkit headers, nvcc and the x64 shared runtime, then add `-FusedSample` to the [rebuild command](checkpoint-compatibility.ja.md) after training stops. Check the build with `python rust/four_l/check_sample.py rust/target/four_l_deterministic/gpu41.dll`. Random number generation and the cumulative probability reduction order stay unchanged.

## Scope and local measurements

- At seed 533, copying an already fused “万術の咎人・セフィー” with “救世の勇姿” retains its materials for subsequent fusion. Private slots stay zero while new materials supplied by the recipient remain visible. Four L substitutes candidates from the simulated deck for hidden materials during search. The observation revision is now `extended-v4.1-2`. Existing runs and prior results remain unchanged.
- The local clean-copy test suite ran 3,175 tests with 16 skips and no failures or errors. The archived league lacks checkpoints and payoff tables. The historical full-pool training and sampling records also differ from the current source, rules and catalog. These records remain unchanged.
- Over seven trials of 3,000 cached reads, median V4.1 `observation()` time fell from 33.16 to 14.01 microseconds. Retrieving `observation_view()` took 0.37 microseconds, excluding traversal or construction of a new state.
- For Four L, three pairs of 18 games at four workers and a reply limit of ten took a median of 4.726 seconds before and 4.683 seconds with asynchronous transfer and fused sampling. The small difference leaves fusion opt-in. A further run with the privacy fix compared the original transfer, asynchronous transfer and asynchronous transfer plus fusion. The three variants matched on all 1,889 actions, outcomes and 398 checkpoint entries. The local CUDA 13 and MSVC combination required nvcc's `-allow-unsupported-compiler` for this test. Prefer a supported compiler for regular builds.
- Rust V1 reuses the legal commands sent for the current decision and streams worker buffers in game order. Over five paired runs the median rose from 780.19 to 858.98 games/s (+10.1%) with one worker and from 1,701.48 to 1,775.26 games/s (+4.3%) with eight. All 20 runs matched over 139,867 steps. The eight-worker ranges overlapped (1,631–1,821 before and 1,770–1,803 after). This measures the simulator independently of GPU training.
- After a warm-up, median rule loading time over seven alternating pairs rose from 197.5 to 311.3 milliseconds. All 1,283 parsed definitions matched the pre-split result with the new validation enabled. This cost occurs at load time.

## Archived evidence

The [redaction manifest](archive-redactions.json) maps the historical hashes of 29 reports to their public copies. Only the Windows profile name in 59 recorded commands was replaced with `REDACTED`. The measurements and byte lengths are unchanged. The manifest records both the file SHA-256 and the SHA-256 of UTF-8 JSON with sorted keys, compact separators and unescaped Unicode. Check the public copies with `python -m unittest discover -s tests -p test_archive_redactions.py`.

Historical manifests and release checksums describe the original inputs. A byte-for-byte reconstruction of those runs requires the original evidence. The public copies have different hashes. The old Python database and QR commands have moved to the [Rust CLI](../rust/NATIVE_CHECKS.ja.md). Historical stage 2 speed scripts and tests are no longer part of the current suite.
