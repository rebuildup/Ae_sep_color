# verify/ — 検証入口

検証レイヤ・入口・対象・失敗分類・NOT_RUN基準は
`docs/adr/ADR-0003-verification-plan.md` を参照。Issue #1 では入口雛形のみだった
中身を、Issue #4（描画コア移行・最適化）で実装した。

## 構成

| path | 役割 | 状態 |
| --- | --- | --- |
| `golden/` | 旧カーネル（ref harness, -O2）が生成した固定入力と期待値のraw dump + manifest.json。**49エントリ全深度でRustコアとバイト完全一致**（`crates/render-core/tests/golden.rs`、CIで再生成照合） | 実装済み |
| `aexlo/` | 旧SHA版と候補版のバイナリを別プロセスでロードし同一入力描画・差分比較するドライバ（aexlo使用、win x64 / mac arm64 専用） | 実装済み（aexlo `=0.4.0` pin、監督裁定2027-01-01。**compileはCI aexlo-check jobでgreen**、描画実行はwin/macのみ = 本環境ではNOT_RUN） |
| `ae-a8n/` | 実AE手順スクリプト（`run.sh`）と期待結果（`expected-results.md`） | 実装済み（AE入りホスト必要 = 本環境ではNOT_RUN） |
| `bench/` | criterion kernel bench（`crates/render-core/benches/kernel.rs`）の結果集計（`aggregate.ts`）と保存済み結果（`results_*.json`） | 実装済み |

## 使い方

```sh
mise run test:core     # fmt/clippy/test(debug+release) — SDK不要
mise run golden:check  # golden再生成がコミット済みfixturesとbyte一致することを確認
mise run bench:core    # Rust core vs ref harness (make+g++が必要)
bun verify/bench/aggregate.ts target/criterion verify/bench/results_<date>.json
```

## 境界（重要）

- 実AE検証は `ae-a8n/` 経由のみ認定。未認定経路・fallbackは禁止。
- aexlo の描画実行は Linux では不可（compileは可能 = core.yml aexlo-checkで実施済み）。CI (windows-latest / macos-26 arm64 matrix) の
  workflow_dispatch（`.github/workflows/verify.yml`）で実行する設計。
- 実バイナルのビルド・aexlo比較は `AE_SDK_DOWNLOAD_TOKEN` 更新後のみ実施可能。
  更新までの未実施分は NOT_RUN として記録し、成功扱いにしない。
- 実AE検証の失敗分類（登録失敗/パラメータ構築失敗/描画失敗/値読戻し不一致）は
  `ae-a8n/expected-results.md` を参照。
