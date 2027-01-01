# verify/ — 検証入口

Issue #1（基盤整備）ではこのREADMEと空のディレクトリのみを用意する。
中身の実装は後続Issue（#4: 描画コア移行, #6: 最適化）で行う。
対象・失敗分類・NOT_RUN基準は `docs/adr/0003-verification-plan.md` を参照。

## 構成

| path | 役割 | 実装Issue |
| --- | --- | --- |
| `golden/` | 固定入力と期待値（ref harness生成のraw dump + manifest.json） | #4 |
| `aexlo/` | 旧SHA版と候補版の .aex/.plugin を別プロセスでロードし同一入力描画・差分比較するドライバ（win x64 / mac arm64 の CI workflow_dispatch 専用） | #4/#6 |
| `ae-a8n/` | 実AE検証スクリプト（プロジェクト開き・値読戻し・変更・描画・固有条件確認）。AE入りの macOS/Windows host が必要 | #4 |
| `bench/` | 性能測定（criterion kernel bench と、SDK token更新後の実バイナリ旧vs新比較）。結果は `results-<date>.json` | #6 |

## 境界（重要）

- 実AE検証は `ae-a8n/` 経由のみ認定。未認定経路・fallbackは禁止。
- aexlo は Linux では稼働不可。CI (windows-latest / macos-14 arm64) で実行する設計。
- 実バイナリのビルド・aexlo比較は `AE_SDK_DOWNLOAD_TOKEN` 更新後のみ実施可能。
  更新までの未実施分は NOT_RUN として記録し、成功扱いしない。
