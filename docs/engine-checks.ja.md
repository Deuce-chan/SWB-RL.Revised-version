# ルール追加と学習前の検証

[English](engine-checks.md) · [チェックポイントの扱い](checkpoint-compatibility.ja.md)

## カードを追加する

1. 日本語原文と確認済みの裁定を確認し、`data/rules` の JSON と、発動する場合・発動しない場合のテストを追加する。既存のカードプールは明示的な更新まで維持する。
2. 新しいキーや効果を導入するときは [共通仕様](../swb/engine/rule_contract.json) と [両言語のテストデータ](../tests/fixtures/rule_contract.json) を更新する。未知のキー、必須項目の欠落、型や列挙値の誤り、上限と下限の逆転、過度な入れ子を拒否する。説明は該当する階層で許可された `notes` などに書く。通常は `data/cards.sqlite3` を読み取り専用で開き、カード参照を確認する。親ディレクトリに DB がない外部ルール集では参照先の存在を検査できない。デモ用番号の例外は定義元に限る。
3. Python は `swb/engine/card_rules.py` が公開窓口。入出力は `rule_loader.py`、構造検証は `rule_validation.py`、条件・式・対象はそれぞれ `rule_conditions.py`、`rule_expressions.py`、`rule_targets.py`、効果の解釈は `rule_effects/` に置く。Rust は `rust/src/rulebook/validation.rs` が同じ仕様をビルド時に取り込む。両言語の実行処理は独立しているため、構造検査後に両方で実際の対戦を検証する。
4. 下のコマンドをリポジトリ直下から実行する。既存の期待値が変わったら、最初に異なるシードと手順を調べてから裁定を確認する。差分を消すためだけに期待値を上書きしない。

## 通常の検査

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

Git の履歴を参照するテストがあるので全履歴を取得する。通常 CI は過去のモデルや大規模な監査資料に依存するテストを分けている。資料をそろえた環境では `python -m scripts.run_ci_tests --release-only` も実行する。全件は `python -m unittest discover -s tests -v`。旧リーグの資料不足や、現在と異なる裁定の記録は未検証として扱う。

## 学習入力の確認

全392シードを含む920ケース、92,863フレームを照合する。対戦状態と従来の記録に加え、学習用ワーカーと同じ Rust 関数で SWB2 の行を出力し、Python で独立に作ったバイト列と比較する。各行はヘッダー4バイト、合法手112バイト、FP32観測403要素。観測は従来の304要素、カード識別情報35要素、選択肢16件×4要素で構成される。終局時は結果以外がゼロになる。融合操作は SWB2 専用の行動番号で検査する。この検査は未登場の全効果や異なる GPU 間の再現性までは保証しない。

V1のCUDA実機検査では、8戦・3ワーカーで CUDA Graphs と通常推論の行動履歴、勝敗、損失、保存した20テンソルが一致した。再開後も8戦を完走し、2回目の更新を確認した。

`ShadowverseEnv` の行動変換、マスク、観測、キャッシュは `environment_*.py` に分割した。書き換えが不要な呼び出しでは `env.observation_view()` と `env.action_mask_view()` を使える。V3 以降は同じ状態の読み取り専用バッファを再利用する。書き換える側は従来の `observation()` と `action_mask()` を使う。デバッグ目的で状態を直接操作したら `env.invalidate_cache()` を呼ぶ。

## 速度の比較

同じ設定で作った変更前の `v1_batch.exe` を別の場所に保管する。以下の PowerShell は256戦×6ラウンドを1・8ワーカーで交互に5回比較し、手順数や出力のハッシュが異なる場合に停止する。

```powershell
./rust/compare_workers.ps1 -Before $oldWorker -After rust/target/release/v1_batch.exe
```

フォーLは履歴に残す行番号を固定メモリから非同期転送する。CUDA による112行動の選択処理の統合は任意。対応する CUDA Toolkit の nvcc と x64 の共有ランタイムを用意し、学習停止後に [再ビルド手順](checkpoint-compatibility.ja.md) に `-FusedSample` を追加する。検査は `python rust/four_l/check_sample.py rust/target/four_l_deterministic/gpu41.dll`。乱数生成と累積確率の計算順は維持する。

## 検証範囲と実測値

- シード533では「救世の勇姿」で相手の融合済み「万術の咎人・セフィー」をコピーして再融合できる。相手の非公開素材は観測上の元の位置が0になり、後から自分で融合した素材は見える。フォーLの先読みには、相手の素材名の代わりに仮想デッキから選んだ候補を使う。観測の版を `extended-v4.1-2` に更新した。実行中の旧版や過去の学習結果には遡及しない。
- 今回の新規作業コピーで通常テストは3,175件中16件スキップ、失敗とエラーは0件。旧リーグのモデル・対戦表が不足しており、過去の全カード監査の学習記録とサンプルも現行のソース、ルール、カタログとは一致しなかった。過去の証拠は保存した。
- 同じ状態を3,000回読む試行を7回行った中央値で、V4.1 の `observation()` は33.16から14.01マイクロ秒に短縮。`observation_view()` は取得だけで0.37マイクロ秒。全要素の読み出しや新しい状態の構築は含まない。
- フォーLは4ワーカー、返信候補10、18戦の3組の中央値で、非同期転送と CUDA 統合を合わせて学習全体が4.726秒から4.683秒になった。差が小さいため CUDA 統合は任意のままとした。観測修正後の再試験でも、従来方式、非同期転送、非同期転送と統合の3方式で1,889手、勝敗、チェックポイント398項目が一致した。検証時はローカルの CUDA 13 と MSVC の組み合わせで nvcc の `-allow-unsupported-compiler` が必要だった。通常は対応するコンパイラを使う。
- Rust の V1 ワーカーは同じ判断で送信した合法手を再利用し、各ワーカーの出力を対戦順に直接送る。変更前後それぞれ5回の中央値は1ワーカーで780.19から858.98戦/秒（+10.1%）、8ワーカーで1,701.48から1,775.26戦/秒（+4.3%）。20回すべて139,867手の出力ハッシュが一致した。8ワーカーの測定範囲は変更前1,631～1,821、変更後1,770～1,803戦/秒と重なる。GPU 学習の速度とは別の計測。
- ルール読み込みは、ウォームアップ後に旧版と交互に7回測った中央値が197.5ミリ秒から311.3ミリ秒に増えた。共通検証を含めて1,283定義の解析結果は分割前と一致した。起動コストと対戦中の速度は分けて評価する。

## 過去の監査資料

[匿名化の対応表](archive-redactions.json) に、29件の元資料と公開用資料のハッシュを記録した。変更箇所は保存されたコマンド59か所の Windows ユーザー名のみ。該当部分を `REDACTED` に置き換え、測定値とファイルのバイト数は維持した。各資料について、ファイル全体と、キーを整列して空白を詰めた UTF-8 JSON の SHA-256 を併記している。公開用資料は `python -m unittest discover -s tests -p test_archive_redactions.py` で検証できる。

旧版の監査記録と配布物のチェックサムは当時の入力に対応する。バイト単位での再現には元資料が必要になる。DB 生成と QR 取込は [Rust CLI](../rust/NATIVE_CHECKS.ja.md) に移行し、旧版の第2段階の速度検証スクリプトとテストは現行の検査対象から外した。
