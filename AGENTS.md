# AGENTS.md — Ae_sep_color dispatcher

## プロジェクト目的と境界
- 対象: After Effects effect plugin **sep_color**（match name `361do_sep_color`）。Windows + macOS 両対応。
- AE SDK は 25.6（`rebuildup/my-ae-sdk-storage` release `sdk` の `AfterEffectsSDK_25.6_61_{win,mac}.zip`）。SDK本体・資格情報はリポジトリにコミットしない。
- 描画コアのRust移行と最適化は **Issue #4** で扱う（本repoに Issue #6 は存在しない。最適化は Issue #4 の受入項目の一部）。基盤整備だけでそれらを閉じない。

## 正本
- 正本は GitHub（Issues/PR）。released state = 既定ブランチ `main`。
- active release branch: `release-1-2-0`（次minor。命名根拠は docs/adr/ADR-0001）。
- ticket branch は Issue番号のみ（`1`, `4`, `6`）。ticket PR の向き先は releaseブランチ。

## bootstrap
```sh
mise install
mise run skills-bootstrap   # skills-lock.json からSkill実ファイルを復元
mise run test:core          # SDK不要のRustコア試験（fmt/clippy/test debug+release）
mise run golden:check       # golden期待値が旧カーネル再生成とbyte一致するか確認
mise run bench:core         # kernel bench（Rust core vs 旧カーネルref harness, make+g++必要）
```

描画コアの契約は `docs/render-core-contract.md`、C ABI は
`sep_color_core_abi.h`（ホスト層）/ `crates/render-ffi`（実装）。

## 作業開始の流れ
1. Issue番号と同じ名前のbranchを作る（例: `4`）
2. meaningful な単位で commit（英語・`<prefix>: <title>` 形式）
3. push して releaseブランチ向けに PR（本文は日本語・証跡必須）
4. 一時出力は `.tmp/` 配下のみ

## 実機・GUI検証の境界
- 実AE検証は `verify/ae-a8n/`（ae-a8n）経由のみ認定。未認定経路・fallback は禁止。
- ホスト外比較は `verify/aexlo/`（aexlo。win x64 / mac arm64 専用）。
- NOT_RUN は成功扱いしない。未実施は必ず理由とともに記録する（docs/adr/ADR-0003-verification-plan.md）。

## Skill routing
- aude-skills の版確認・更新・追加選定 → `skill-selection`
- 判断返し・意思決定の記録 → `engineering-decisions`
- 文章（docs/PR/Issue）を残す前 → `writing-discipline`
- コード変更前 → `code-naming` + `system-quality`
- 品質ゲート通過判定 → `quality-gate`

## 能力ごとの担当表
| Skill | 使う場面 | 手動起動path |
| --- | --- | --- |
| code-naming | コード追加・改名時の命名判断 | `.agents/skills/code-naming/SKILL.md` |
| system-quality | 設計・構造変更の品質評価 | `.agents/skills/system-quality/SKILL.md` |
| github-delivery | Issue/PR運用・統合手順 | `.agents/skills/github-delivery/SKILL.md` |
| engineering-decisions | 判断返し・ADR記録 | `.agents/skills/engineering-decisions/SKILL.md` |
| correctness-assurance | 検証計画・証跡の妥当性確認 | `.agents/skills/correctness-assurance/SKILL.md` |
| quality-gate | ticket PRのland条件判定 | `.agents/skills/quality-gate/SKILL.md` |
| agent-recovery | 破綻・停滞からの復旧 | `.agents/skills/agent-recovery/SKILL.md` |
| debug-execution | 計画に対する実行不整合の調査 | `.agents/skills/debug-execution/SKILL.md` |
| onboarding | このrepoでの作業開出手順 | `.agents/skills/onboarding/SKILL.md` |
| skill-selection | Skillの選定・更新・版確認 | `.agents/skills/skill-selection/SKILL.md` |
| writing-discipline | 文章記述前の規律確認 | `.agents/skills/writing-discipline/SKILL.md` |

採用根拠・見送り理由は `docs/adr/ADR-0002-skill-selection.md`。
