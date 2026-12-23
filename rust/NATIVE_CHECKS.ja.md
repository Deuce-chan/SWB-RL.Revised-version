# Pythonを使わないRust版の動作確認

WindowsのPowerShell 7でリポジトリ直下から実行します。Rust、Cargo、MSVCビルド環境が必要です。生成先は `rust/target/native` で、育成用の `rust/target/release` を置き換えません。

~~~powershell
# 現ソースのテストとワーカー間の一致確認
pwsh -NoProfile -File scripts/check_rust.ps1 -Quick

# 上記に加え、現ソースで固定リプレイを照合
pwsh -NoProfile -File scripts/check_rust.ps1

# テスト自体は現ソースでビルドし、対戦・リプレイ対象だけを既存版に指定
pwsh -NoProfile -File scripts/check_rust.ps1 -Legacy -EngineDir rust/target/release
~~~

- ライブラリと並列対戦テスト、[CLI統合テスト](../tests/native_cli.rs)を実行します。DBとQRのテストは一時フォルダーだけに書き込みます。過去にウイルス対策ソフトの警告があった contracts テストは実行しません。
- 並列対戦は現行のSWB2（旧版指定時はSWB1）の応答を検査し、1・4・8ワーカーで512戦のハッシュを比較します。旧テストのNumPyシード132と同じ乱数列を使用します。ゲーム側の開始シードは33です。[V1の学習と評価](V1_TRAINING.ja.md)ではSWB2を使用します。
- [固定リプレイ](../tests/fixtures/rust_replay)は通常392シード、専用76、相互作用104、旧弾348の入力を共有します。旧弾の有効化はSQLiteの一時コピーに限ります。応答全体のSHA-256を比較し、差分があればJSONに記録して失敗します。フレーム数は参照側の合計です。
- `-Legacy`（直接実行では `--legacy`）は旧版92,836フレームの基準です。既定では[変更した540件](../tests/fixtures/rust_replay/spellboost-v2/deltas.json)に旧ダイジェストを照合してから新しい期待値を適用します。各行はスイート、0始まりのケース番号、旧SHA-256、新フレーム数、新SHA-256です。現行基準は92,863フレームです。テスト実行時には更新しません。
- この手順はCPU版の動作確認です。フォーLのGPU学習、PyTorchモデル、PythonとRustの相互検証は別の対象です。

## Python版との直接照合

上記のRustビルド後に、リポジトリ直下で次を実行します。Pythonのアサーションを有効にしてください。

~~~powershell
.venv/Scripts/python.exe rust/parity_check.py --workers 8
~~~

既定の実行ファイルは `rust/target/native/release/swb.exe` です。別のビルドを調べる場合は `--bin-dir` でフォルダーを指定します。920ケースすべてでRustの応答ハッシュとフレーム数を固定記録に照合し、同じ行動を通常のPython対戦エンジンで再生します。手札のスペルブースト、盤面、勝者、合法手の順序、304要素の観測、112行動のマスク、行動番号と報酬を比較します。成功時は `cases=920 frames=92863 failures=0` と表示します。

比較時の `--jp` と専用エンジンは廃止しました。日本語原文に基づく既存定義の解釈は通常のカード読み込みとルール構築に適用します。旧弾を使えるようにする変更は検証用DBの一時コピーだけに加えます。この照合は固定入力で観測できた範囲を対象とし、全カードの全分岐や学習モデルの出力までは検査しません。

## 旧版からの差分調査

旧版と対象限定前のRustで[134件の差分](replay-differences.csv)（通常123、相互作用7、旧弾4）がありました。うち103件はコピーやデッキへの戻しで引き継いだスペルブーストの記録だけです。残り31件を、その記録以外で最初に異なる項目で分類しました。CSVのケース番号とフレーム番号は0始まりです。回数欄以外に差がない場合は first_non_counter の2列が空欄です。

| 項目 | 件数 | 確認した処理 |
| --- | ---: | --- |
| 盤面 | 11 | 消滅した対象や自身のコピーが進化、ダメージ、能力を継承 |
| コスト軽減・手札強化・ラストワード無効 | 8 | 手札のコピーやデッキに戻った個体の変更を維持 |
| 融合 | 2 | アーティファクトのコピーが素材を継承 |
| 観測・合法手 | 7 | コピーや「オーバーディメンション」などで変化した実コスト |
| 誘発 | 3 | 「太古の妖精・ルフレ」「エターナルクリスタリア・ティア」は進化・超進化でも誘発。シード388は「尽小花・イマリ」のファンファーレ完了後に「大遊戯世界」のラストワード |

通常戦で勝者が変わった2件は次の裁定を採用しました。フレーム番号は0始まりです。

- 115では「救世の勇姿」で「ブレイズデストロイヤー」をコピー。累積回数を引き継ぎ、さらにコストを1下げます。フレーム28でプレイ可能になります。
- 298ではフレーム25の「氷界の鹿王」の回数は不要です。フレーム38で「『最強』の魅惑」のコピーが進化と4ダメージを引き継ぐため7/3となり、再進化できません。

対象限定前後は920件をフレーム単位で比較しました。日本語原文で自身のコスト・効果が変わる18種だけを数え、手札超過で墓場に送った個体の回数も破棄します。回数欄以外が変化したのは「虹の奇跡」（10001の51）と「キースピリット」（seedsの19）だけです。自身が【スペルブースト時】を持たず選択条件に言及するだけのカードは対象外です。両ケースとも勝者は同じで、合計7フレーム短縮しました。通常392シードは35,937フレームで回数欄以外が同一です。フォーLは手札特徴量やイベント履歴を利用するため、既存モデルでの推論一致は保証しません。

## 個別実行

最初に上記のQuickを実行してください。下のDB出力先はテスト用です。QRの例は保存しません。

~~~powershell
$bin = 'rust/target/native/release'
& "$bin/import_cards.exe" --source shadowverse_cards.json --database rust/target/native/sample.sqlite3
& "$bin/import_deck_qr.exe" tests/fixtures/official_deck_qr_international_forest.png --dry-run
& "$bin/batch_check.exe" --games 17 --rounds 3 --workers 1 4
& "$bin/replay_check.exe" --workers 7
~~~

旧 `scripts/build_database.py`、`scripts/import_deck_qr.py`、`rust/batch_check.py` に相当する処理はそれぞれ最初の3コマンドです。旧版を比較する場合は `batch_check` に `--worker rust/target/release/v1_batch.exe`、`replay_check` に `--legacy --engine rust/target/release/swb.exe` を指定します。
