# Rust V1 CUDA 学習・評価ガイド

## 準備

PowerShell 7でリポジトリ直下から実行する。Rust 2024、MSVC、CUDA対応PyTorchとNumPyが必要。従来の実行ファイルを保全するため、現在の学習ワーカーは `rust/target/native/release` に出力する。フォーLは別の実行経路を使う。

```powershell
cargo build --locked --release --manifest-path rust/Cargo.toml --target-dir rust/target/native --bin v1_batch
$python = '.venv-cuda/Scripts/python.exe'
& $python -B rust/cuda_check.py
```

## 学習・途中保存

```powershell
$run = "rust/target/v1_runs/$([guid]::NewGuid().ToString('N'))"
& $python -B rust/cuda_ppo.py --games 32 --updates 10 --save-every 5 --save "$run/final.pt"
```

- 学習は指定がなくても一意な実行フォルダーに自動保存する。計測などで保存を止める場合のみ `--no-save` を指定する。保存先は結果JSONの `saved` に出る。
- 初回成功時、既定では以後5更新ごと、最終時に保存する。中間保存は `final.pt.steps/round-00000005.pt` など。モデル、Adam、処理済みラウンド数、更新回数、構成を含む。一時ファイルを同期してから同一ディレクトリでハードリンクにより公開するため、保存先にはNTFSなどハードリンク対応のファイルシステムを使う。既存結果は上書きしない。
- `--updates` は追加で試行するラウンド数。1ラウンドは `--games × --groups` 戦。途中で打ち切った試合はその開始時点から全データを除外し、完走した試合だけでGAEとPPOを計算する。全試合が打ち切られた場合は `skipped=true` を記録し、その回の更新は行わない。全ラウンドで更新がゼロなら新しい重みは保存されない。打ち切り率が高いと短い試合に偏るため、`completed` と `truncated` を確認し、必要なら次の実験で `--limit` を増やす。

5ラウンド目の保存から、別の出力先に続きの5ラウンドを実行する例。

```powershell
& $python -B rust/cuda_ppo.py --games 32 --checkpoint "$run/final.pt.steps/round-00000005.pt" --updates 5 --save "$run/resumed.pt"
```

再開位置は処理済みラウンドから決まる。並列ワーカー数と同時処理グループ数を変更できる。シード、クラス、対戦数、グループ数、推論サイズ、手数上限などの学習条件は一致させる。中断から戻れるのは最後に書き終えた保存時点まで。

## 評価

```powershell
& $python -B rust/cuda_ppo.py --eval --checkpoint "$run/final.pt" --opponent random --seed 410000000 --games 64 --groups 2 --inflight 2
& $python -B rust/cuda_ppo.py --eval --checkpoint "$run/final.pt" --opponent "$run/final.pt.steps/round-00000001.pt" --seed 410000000 --games 64 --groups 2 --inflight 2
```

`--opponent` は `self`（既定）、`random`、同じ入力仕様・隠れ層幅の保存ファイルのいずれか。学習済みモデルは合法手の最高得点を選ぶ。ランダム側は合法手から一様に選び、試合ごとの乱数を使う。相手指定時は対戦番号ごとに評価対象の席を交替する。先攻・後攻はエンジンのシードで決まる。対戦シードは学習進捗と独立して `--seed` から始める。評価時に重みは更新しない。

行ごとの `wins` は各席の勝数。相手指定時は最終行の `evaluation` が評価対象の累計となる。勝率の分母は完走戦のみで、完走ゼロなら `null`。各席の戦数と勝数、打ち切り数も記録する。比較には同じデッキ・シード・条件を使う。

## 入力と互換性

- 新しいV1ワーカーは `SWB2`。従来の304数値にカード35枠と選択肢別の64数値を加え、計403要素を送る。カード枠は自分の手札9、双方の場各5、選択肢16。DBのカードID昇順で1から番号を振り、0は空欄。各番号を16次元の学習可能なベクトルに変換する。相手の非公開手札・山札順・生のエンティティIDは含めない。モードはラベルと順番を使い、未解決の選択肢はゼロ埋めする。
- 行動数は112のまま。手札位置を0始まりの k として、新ワーカーはモードを 79 + 3k、融合を 80 + 3k に割り当てる。従来のリプレイとフォーLでは既存の単一能力カードの番号を維持し、両能力を持つカードの融合に2番目の枠を使う。
- 保存形式は `swb-rust-v1-cuda-2`。DB、ルール、指定デッキ、Rustソース、Cargo定義とロックファイル、GAEソース、実行ワーカーのハッシュを照合する。再ビルドで実行ファイルが変わった場合も拒否する。ソース変更後は必ず再ビルドする。旧V1・フォーLの重みは新しいV1に読み込めない。信頼できるファイルだけを使用する。
- 通常のRust検証は [検証手順](NATIVE_CHECKS.ja.md) を参照。GitHub Actions ではRustのライブラリ、各バイナリ、存在する場合は `native_cli` とClippyを検査する。CUDA実機検証は上記の `cuda_check.py` で行う。
