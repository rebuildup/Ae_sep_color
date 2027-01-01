# ADR-0001: aude-skills v0.21.0 採用（旧 project-init からの移行）

- Status: Accepted
- Date: 2027-01-01（作業日）
- Related: ADR-0002（skill選定）, ADR-0003（検証計画）, Issue #1, PR #2, PR #3

## Context

PR #2（branch `1`）は旧 `rebuildup/project-init` 0.3.0 によって `AGENTS.md` /
`constitution/CONSTITUTION.md` / `organization/profiles/release-driven-solo.md` /
`skills-lock.json` / `mise.toml` を導入した。`project-init` は同一GitHub repoの
改称（旧称 project-init → aude-skills）であり、別系統の後継ではない
（aude-skills v0.21.0 の CONSTITUTION.md 冒頭に「aude-skills（旧称 project-init）」
と明記されている）。旧lockは commit pin なし・skill実ファイル未復元の状態で、
新規checkoutからの再現性がなかった。

## Decision

1. 共通基盤として **aude-skills 最新正式版 v0.21.0**（tag `v0.21.0`,
   commit `1f0a4c5a33ad1a9d7294b98f1b15afc1de375df2`）を採用する。
2. 外部skill `writing-discipline` を **rebuildup/writing-skills**（pin commit
   `15b4c08344be401ef06472fea839079db13c0586`）から採用する。
3. `skills-lock.json` は上記11 skillのみを保持する。旧 project-init 由来の
   未pin・未採用12 entryは移行時に削除した（採否は ADR-0002 に記録）。
4. `constitution/CONSTITUTION.md` と `organization/profiles/release-driven-solo.md`
   は v0.21.0 からの写し（冒頭に出典 tag/SHA を明記）。単独編集しない。
5. Skill実ファイル（`.agents/skills/`）は commit せず、lock から復元する:
   `bunx skills install --frozen-lockfile`（= `mise run skills-bootstrap`）。

## 推移依存

- bun 1.4.5 / mise（`mise install` で bun を導入）
- skills CLI（`bunx skills` 経由。GitHub source から取得し lock に commit pin を記録）
- 更新経路: `mise run skills-update`（`bunx skills update -p -y`）→ 版の妥当性判断は
  skill-selection Skill に従う。更新後は必ず新規cloneでの復元検証を行う。

## 移行記録

- 旧: `rebuildup/project-init` 0.3.0（PR #2 の commit `a683168`〜`c1d9eb3`、履歴保全）
- 新: `rebuildup/aude-skills` tag `v0.21.0` commit `1f0a4c5a33ad1a9d7294b98f1b15afc1de375df2`
- 実行コマンド（採用時・実際に実行したもの）:
  - `bunx skills add rebuildup/aude-skills --skill code-naming system-quality github-delivery engineering-decisions correctness-assurance quality-gate agent-recovery debug-execution onboarding skill-selection --gitignore -y`
  - `bunx skills add rebuildup/writing-skills --skill writing-discipline --gitignore -y`
- 導入後、`.agents/skills/` の10 skill 実ファイルがローカルの v0.21.0 checkout と
  byte一致することを `diff` で確認済み。

## release branch 命名の根拠

- 現行 PiPL version は 1.1.0（意図値。符号化の誤りは PR #3 由来の修正で解消、
  詳細は Issue #1 の PR 本文参照）。
- 次のminor = 1.2.0 → release branchは **`release-1-2-0`**。
- ticket PR（本PR）では version bump を行わない。1.2.0 へのbumpは
  release統合時の別commitとする。
