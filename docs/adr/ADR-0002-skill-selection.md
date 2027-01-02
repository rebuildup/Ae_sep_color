# ADR-0002: Skill 選定（能力→担当・見送り理由）

- Status: Accepted
- Date: 2027-01-01（作業日）
- Related: ADR-0001（採用）, aude-skills v0.21.0 `skills/skill-selection/SKILL.md`

## 決定

7製品横断の基盤として aude-skills v0.21.0 から次の10 skill、および外部から
`writing-discipline` の計11 skill を採用する。選定は skill-selection Skill の判断基準に従い、
「このrepoの開発で実際に使う場面があるか」で判断した。

## 採用（能力→担当表）

| Skill | 担当する能力 | 使う場面 |
| --- | --- | --- |
| code-naming | コード命名 | 描写コア（Rust/C++）の追加・改名時 |
| system-quality | 設計品質 | 構造変更（crates/, ref/, verify/ の設計判断） |
| github-delivery | Issue/PR運用 | 正本運用・ticket PRの統合手順 |
| engineering-decisions | 判断返し・意思決定 | 仕様解釈の分岐・大規模変更のADR記録 |
| correctness-assurance | 正しさの保証 | 検証計画・証跡の妥当性確認（ADR-0003と連動） |
| quality-gate | 品質ゲート | ticket PR の land 条件判定 |
| agent-recovery | 復旧 | 破綻・停滞からの復旧手順 |
| debug-execution | 実行不整合の調査 | 計画と実行結果のずれの原因究明 |
| onboarding | 作業開出 | このrepoでの最初の手順（AGENTS.mdが入口） |
| skill-selection | Skill選定・更新 | aude-skills版確認・追加選定・更新判断 |
| writing-discipline（外部: rebuildup/writing-skills） | 文章規律 | docs/Issue/PR本文を書く前の確認 |

## 見送り（旧 project-init lock 残存分・削除理由）

| Skill | 見送り理由 |
| --- | --- |
| agent-delivery-estimation | 納期見積はsolo運用では当面使わない。必要時に追加する |
| design-refinement | 設計精緻化は system-quality + engineering-decisions で足りる |
| herdr-runtime | herdr host は本環境に存在しない（machine list 空） |
| interaction-discipline | 対話規律は writing-discipline で代替 |
| linear-release-control | release統合は release-driven-solo profile が規定 |
| parallel-orchestration | 並列編成は監督セッション側の責務で、repoには持たない |
| policy-evaluation | 評価policyは本repoの作業範囲外 |
| sandbox-runtime | sandbox環境は本環境で不使用 |
| secrets-management | secretはSDK tokenのみで、運用はuser操作。docsに手順を残す（ADR-0003） |
| security-audit / security-maintenance | 現時点で外部公開資産なし。公開承認時に別途検討する |
| worktree-workflow | worktree管理は未使用。必要時に追加する |

見送り分の復活は skill-selection Skill の手順で行い、その都度本ADRを更新する。
