# 学習の再開と旧データの扱い

自分が保存した信頼できるモデルを使う。互換性の検査はファイルの出所や改ざんの有無を保証しない。実行中の学習はそのまま続け、終了後に学習用の実行ファイルを再ビルドする。新旧の学習結果は別の場所に保存する。

## フォーL

観測版 `extended-v4.1-2` では、相手の融合済みカードをコピーしても非公開の素材名を渡さない。修正前の版が記録されたチェックポイントからの再開は拒否する。旧形式の取り込みを使って版の不一致を回避することはできない。

リポジトリのルートで実行する。EXE と DLL は一緒に更新する。組み合わせが違う場合は新しい保存・再開用関数を読み込めない。

```powershell
./rust/four_l/rebuild.ps1 -Weights rust/target/four_l_deterministic/four_l.bin -CudaInclude rust/target/cuda13/include
./rust/four_l/check_small.ps1
./rust/four_l/run.ps1 -Mode extended-learn -Batch 1 -Resume $checkpoint
```

学習時にカード DB、ルール JSON、共通仕様、語彙、9デッキと順序、初期モデル、観測幅、行動・観測・裁定・学習処理の版、探索の返信候補数を確認する。これらのハッシュを重みや Adam と一緒に保存する。探索設定は保存時と同じ `SWB_FOUR_L_REPLY_LIMIT` を使う。スレッド数は変更できる。評価時は従来どおりの重み専用の読み込みを許可する。

出所を確認した旧ファイルに限り、決定論設定の版が 1 で互換性情報がない場合は次のコマンドを一度だけ実行できる。旧ファイルに使われた裁定や DB は確認できない。この操作は現在の条件で新しい学習を1回行い、新しいフォルダーに保存する。以降は通常の再開コマンドを使う。決定論設定の版がないファイルは評価専用。新形式の不一致には例外を適用できない。

```powershell
./rust/four_l/run.ps1 -Mode extended-learn -Batch 1 -Resume $oldCheckpoint -ImportLegacy
```

## V1 CUDA

`rust/cuda_ppo.py` は形式 v3 を保存する。従来の実行ファイル・Rust ソース・DB・ルール・デッキの厳密な照合を維持し、共通仕様、SWB2 観測構成、行動、モデル、学習方式の版を加えた。再ビルドだけでも実行ファイルが異なる場合は再開できない。v2 は元のソースと設定の一致が確認できる場合のみ、別ディレクトリを指定して `--checkpoint` と `--import-legacy` で学習を再開できる。v1 は非対応。形式の確認には `python rust/v1_snapshot_check.py` を使う。

## 変更時の注意

フォーLのコード変更で意味が変わる場合は `rust/four_l/checkpoint.rs` の該当する版を上げる。V1 の Python 側の処理では `rust/v1_snapshot.py` の `training_contract` を更新する。テンソルの形が変わらない意味の変更も対象。戻り値の同じリファクタリングでこれらの版を上げる必要はない。保存したファイルの互換性は、GPU やライブラリが異なる環境での計算結果の完全一致を保証しない。
