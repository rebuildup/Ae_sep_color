# verify/ — 検証入口

<<<<<<< HEAD
検証レイヤ・入口・対象・失敗分類・NOT_RUN基準は
`docs/adr/0003-verification-plan.md` を参照。Issue #4 で中身を実装した。
=======
Issue #1（基盤整備）ではこのREADMEと空のディレクトリのみを用意する。
中身の実装は後続Issue（#4: 描画コア移行・最適化）で行う。
対象・失敗分類・NOT_RUN基準は `docs/adr/0003-verification-plan.md` を参照。
>>>>>>> origin/1

## 構成

| path | 役割 | 状態 |
| --- | --- | --- |
<<<<<<< HEAD
| `golden/` | 旧カーネル（ref harness, -O2）が生成した固定入力と期待値のraw dump + manifest.json。**43エントリ全深度でRustコアとバイト完全一致**（`core/render-core/tests/golden.rs`、CIで再生成照合） | 実装済み |
| `aexlo/` | 旧SHA版と候補版のバイナリを別プロセスでロードし同一入力描画・差分比較するドライバ（aexlo使用、win x64 / mac arm64 専用） | 実装済み（win/macでのみcompile・実行可 = 本環境ではNOT_RUN。API最終確認は初回CI実行時） |
| `ae-a8n/` | 実AE手順スクリプト（`run.sh`）と期待結果（`expected-results.md`） | 実装済み（AE入りホスト必要 = 本環境ではNOT_RUN） |
| `bench/` | criterion kernel bench（`core/render-core/benches/kernel.rs`）の結果集計（`aggregate.ts`）と保存済み結果（`results-*.json`） | 実装済み |

## 使い方

```sh
mise run test:core     # fmt/clippy/test(debug+release) — SDK不要
mise run golden:check  # golden再生成がコミット済みfixturesとbyte一致することを確認
mise run bench:core    # Rust core vs ref harness (make+g++が必要)
bun verify/bench/aggregate.ts core/target/criterion verify/bench/results-<date>.json
```
=======
| `golden/` | 固定入力と期待値（ref harness生成のraw dump + manifest.json） | #4 |
| `aexlo/` | 旧SHA版と候補版の .aex/.plugin を別プロセスでロードし同一入力描画・差分比較するドライバ（win x64 / mac arm64 の CI workflow_dispatch 専用） | #4 |
| `ae-a8n/` | 実AE検証スクリプト（プロジェクト開き・値読戻し・変更・描画・固有条件確認）。AE入りの macOS/Windows host が必要 | #4 |
| `bench/` | 性能測定（criterion kernel bench と、SDK token更新後の実バイナリ旧vs新比較）。結果は `results-<date>.json` | #4 |
>>>>>>> origin/1

## 境界（重要）

- 実AE検証は `ae-a8n/` 経由のみ認定。未認定経路・fallbackは禁止。
<<<<<<< HEAD
- aexlo は Linux では稼働不可。CI (windows-latest / macos-26 arm64 matrix) の
  workflow_dispatch（`.github/workflows/verify.yml`）で実行する設計。
- 実バイナルのビルド・aexlo比較は `AE_SDK_DOWNLOAD_TOKEN` 更新後のみ実施可能。
  更新までの未実施分は NOT_RUN として記録し、成功扱いにしない。
- 実AE検証の失敗分類（登録失敗/パラメータ構築失敗/描画失敗/値読戻し不一致）は
  `ae-a8n/expected-results.md` を参照。
=======
- aexlo は Linux では稼働不可。CI (windows-latest / macos-26 arm64) で実行する設計。
- 実バイナリのビルド・aexlo比較は `AE_SDK_DOWNLOAD_TOKEN` 更新後のみ実施可能。
  更新までの未実施分は NOT_RUN として記録し、成功扱いしない。
>>>>>>> origin/1
