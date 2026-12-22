# Rust版のセットアップと使い方

[READMEに戻る](../README.md) · [English](rust-setup.md)

Windows x64のPowerShell用です。CPUで対戦を試す場合は手順2までで完了します。手順3以降はRustの対戦エンジンにPythonのPyTorchを接続し、NVIDIA GPUでV1モデルを実行します。

## 1. 準備とビルド

[Git](https://git-scm.com/downloads/win)、[Rust](https://rustup.rs/) のstable MSVC版、[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) を用意します。Build Toolsでは「C++ によるデスクトップ開発」とWindows SDKを選びます。検証にはRust 1.100.1を使いました。

~~~powershell
git clone https://github.com/Deuce-chan/SWB-RL.Revised-version.git
Set-Location SWB-RL.Revised-version
~~~

既に取得済みなら、上の2行を省いてリポジトリ直下へ移動してください。以降はすべて、data・swb・rustが並ぶこの場所で実行します。カードDBとルールは同梱されています。

~~~powershell
cargo build --locked --release --manifest-path rust/Cargo.toml --bins
if ($LASTEXITCODE -ne 0) { throw "Rust build failed" }
~~~

初回は依存パッケージの取得にネット接続が必要です。通常のreleaseビルドは rust/target/release に出力します。既存のPGO版も同じ場所にある場合は上書きされるため、別の作業コピーを使ってください。

## 2. CPUで100戦を試す

~~~powershell
.\rust\target\release\basic_self_play.exe --games 100 --seed 0 --mulligan-policy curve --tactics
~~~

基本フォロワーだけを使った動作確認です。出力の `games` が100で、`wins` の合計が100なら完走です。`--tactics` は公開盤面と自分の手札で行動を評価します。省略するとマリガン後は合法手からランダムに選びます。

## 3. GPU用のPython環境を準備する

NVIDIAドライバーとPython 3.12を用意します。以下は検証環境のPyTorch 2.13.0、CUDA 13.0用ホイール、NumPy 2.5.5を使う例です。別のCUDA構成では[PyTorchのインストール案内](https://pytorch.org/get-started/locally/)で適合するインストールコマンドを選んでください。

~~~powershell
py -3.12 -m venv .venv-cuda
$py = '.\.venv-cuda\Scripts\python.exe'
& $py -m pip install numpy==2.5.5
& $py -m pip install torch==2.13.0 --index-url https://download.pytorch.org/whl/cu130
& $py -c "import torch; print(torch.__version__, torch.cuda.is_available())"
~~~

末尾に `True` と出れば準備完了です。`False` の場合はドライバーとPyTorchのCUDA対応を確認してください。PowerShellを開き直した場合は `$py` の代入行を再実行します。

## 4. 並列対戦とGPU評価

~~~powershell
& $py -B rust/batch_check.py --games 64 --rounds 2 --workers 1 4
& $py -B rust/cuda_ppo.py --eval --games 256 --workers 4 --groups 2 --inflight 2 --updates 2
~~~

最初のコマンドは1ワーカーと4ワーカーの対戦記録が一致するか調べます。次のコマンドは256戦ずつの2グループを各4ワーカーで並行処理し、512戦の評価を2回行います。`games_s` は毎秒の対戦数、`trace` は対戦記録のハッシュです。初期重みを使う速度確認で、学習は行いません。

## 5. PPO学習を保存・再開する

~~~powershell
New-Item -ItemType Directory -Force -Path runs | Out-Null
& $py -B rust/cuda_ppo.py --games 32 --updates 2 --save runs/v1-02.pt
& $py -B rust/cuda_ppo.py --games 32 --updates 2 --checkpoint runs/v1-02.pt --save runs/v1-04.pt
& $py -B rust/cuda_ppo.py --games 32 --eval --checkpoint runs/v1-04.pt
~~~

2更新後に保存し、さらに2更新してから評価します。`--save` には毎回新しいファイル名を指定してください。再開時は対戦数、グループ数、推論行数、シード、モデル設定、DB、デッキ、ルールを保存時とそろえます。V1の保存形式はV4.1のチェックポイントと互換性がありません。

実行ファイルが見つからない場合は手順1で `rust/target/release/v1_batch.exe` が生成されたか確認してください。公開ベンチマークではPGO版を使用しています。通常ビルドでの速度は異なる場合があります。

[ベンチマーク](rust-benchmarks.ja.md) · [修正済みのカード不具合](rust-fixes.ja.md)
