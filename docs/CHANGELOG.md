# Changelog

All notable changes to this project are documented in this file.
Format is based on [Keep a Changelog](https://keepachangelog.com/); this project
does not use semantic versioning for the plugin (versioning follows the AE
`PF_VERSION` scheme: major.minor.bugfix + stage + build).

## [1.2.0] - 2027-01-01

Release branch: `release-1-2-0` (ticket PRs merged into it; the release PR to
`main` is created separately and stays open until user approval).

### Added

- aude-skills v0.21.0 基盤への移行（constitution / profiles / skills-lock.json /
  AGENTS.md dispatcher / mise タスク / SDK不要の core.yml CI）(#2, Issue #1)
- 描画コアを Rust (`crates/render-core` + `crates/render-ffi` C ABI) へ移行。
  C++ホスト層 (`sep_color.cpp`) はSDK呼び出しとFFI呼び出しの薄い層に (#5, Issue #4)
- 受入検証基盤:
  - golden 等価試験: 旧実装 ref harness 生成の49エントリ固定入力に対し
    全深度 (8/16/32bpp) で **byte完全一致** (5)
  - 契約試験: PiPL・パラメータ順序/既定値/範囲・深度対応の固定 (5)
  - property / 失敗注入 / 並行実行試験 (5)
  - verify/ エントリ: golden / aexlo / ae-a8n / bench (5)
  - paired A/B bench (`benches/paired.rs`) と CI bench job (#9, Issue #6)
- ADR: 0004 (Rust採用・Blood不採用の根拠), 0005 (最適化対象負荷・目標・実測)

### Changed

- 性能: 主要負荷 (line_heavy) で旧実装比 **+11.2〜+21.7% 短縮** (paired, CI静穏環境,
  run 53130504156)。circle_light 4K d8 の -8.9% は計測アーティファクトと確定
  (paired ratio 0.9928) (#5, #9, ADR-0005)
- runner: 廃止済み `macos-14` から `macos-26` (arm64) + Xcode 26.6 pin へ移行 (2)
- Mac ビルド: XcodeGen 環境を SDK 25.6 に整合 (#2, PR #3 折込み)

### Fixed

- PiPL `AE_Effect_Version` literal をコード側 version (1.1.0 → 1.2.0) と整合
  (本リリースPR)

### Known issues (open)

- Issue #7: PiPL match name 不一致 (`361do_sep_color` vs 登録名 `361do sep_color`)、
  16bpp 色変換 wrap 期待値定義 — 既存挙動のまま維持・golden固定済み
- Issue #8: SDK token 更新後の検証 (実ビルド・aexlo旧新比較・実AE検証) — NOT_RUN
