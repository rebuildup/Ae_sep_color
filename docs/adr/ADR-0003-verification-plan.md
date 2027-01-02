# ADR-0003: 検証計画（局所試験 / aexlo / ae-a8n・NOT_RUN基準）

- Status: Accepted
- Date: 2027-01-01（作業日）
- Related: ADR-0001, Issue #1（基盤）, Issue #4（描画コア・最適化）

## 目的

基盤段階で、検証の**入口・対象・失敗分類・NOT_RUN基準**を先に確定し、
Issue #4 の実装PRで即座に埋められる状態にする。「対応外や未実施を成功扱いしない」
ため、実行できない検証は必ず NOT_RUN として分離記録する。

## 検証レイヤと入口

| 層 | 入口 | 対象 | 実行環境 | 本Issue時点の状態 |
| --- | --- | --- | --- | --- |
| 局所試験 | `mise run test:core` / `.github/workflows/core.yml` | crates/ Rust workspace（fmt/clippy/test, golden等価・契約・並行・失敗注入） | ubuntu-latest（SDK不要） | 雛形のみ。crates/ は Issue #4 で追加されるため cargo 実行は skip 条件付き |
| ホスト外比較 | `verify/aexlo/` | 旧SHA版と候補版の .aex/.plugin を別プロセスでロードし同一入力描画・差分比較 | win x64 / mac arm64（CI workflow_dispatch。Linuxでは稼働不可） | Issue #4 でdriver実装済み（**aexlo 0.4.0 API**、監督裁定 2027-01-01 で crates.io `=0.4.0` にpin、Cargo.lock commit・CI `--locked`）。Linuxではcompile可能（core.yml `aexlo-check` jobでpush/PRごとに`cargo check --locked` green）。描画実行はwin/macのみ = 本環境ではNOT_RUN |
| 実AE検証 | `verify/ae-a8n/` | 実AEでプロジェクト開き・値読戻し・変更・描画・固有条件確認 | AE入りの macOS/Windows host | 入口雛形のみ。本環境にhostなし |
| 性能 | `verify/bench/` | criterion（kernel）+ 実バイナリ旧vs新 | 局所=ubuntu CI / 全体=SDKtoken更新後 | 雛形のみ |

## 失敗分類

- 局所試験: `fmt差異` / `clippy警告` / `テスト失敗`（golden不一致・契約違反・並行性・失敗注入を区別）
- aexlo: `未実装suite` / `stub` / `timeout` / `描画差分` を区別して報告する
  （「一致」と「判定できなかった」を混ぜない）
- ae-a8n: `登録失敗` / `パラメータ構築失敗` / `描画失敗` / `値読戻し不一致` を区別する

## NOT_RUN 基準と本環境の確定事実

1. **本環境は Linux x86_64**。AE・macOS・Windows host なし（herdr machine list 空、
   wine無し）。よって ae-a8n による実AE検証は実行不可 = NOT_RUN。
2. **SDK入手**: 許諾済みSDKは `rebuildup/my-ae-sdk-storage` release `sdk`
   （`AfterEffectsSDK_25.6_61_{win,mac}.zip`）のみ。**SDK 26.5 は入手経路に存在しない**
   （PR #3 のSDK 26.5要求は、25.6整合で解消した旨を本ADRで記録する）。
3. **CIのSDK取得は secret `AE_SDK_DOWNLOAD_TOKEN` 無効化により失敗する**。
   参照証跡: Ae_Stretch run 53090647126 で「入手失敗」と「コンパイル失敗」を分離確認済み
   （release自体は存在し、入手失敗はtoken失効が原因。token更新はuser操作のみ）。
   → **SDK入手失敗と compile 失敗は別物として記録する**。既存 build.yml は SDK 25.6
   前提のまま維持し、token更新手順は docs（PR本文）に残す。
4. **C++変更は本環境で compile 検証不可** = 「レビュー済み・未compile検証」として明記し、
   Rust側検証（core.yml）と分けて証跡化する。compile検証はtoken更新後のCIで行う。
5. NOT_RUN は成功扱いしない。全PR/Issueで「実施した検査」「NOT_RUNと理由」を列挙する。

## SDK 25.6 整合

- build.yml のSDK取得は `AfterEffectsSDK_25.6_61_{win,mac}.zip` を前提とし、変更しない。
- macOS局所build（PR #3由来の plugins/sep_color/project.yml / Mac/ae-macos.sh）も SDKパス解決は
  利用者が用意したSDK 25.6 を指す。ドキュメントのSDK版表記は 25.6 に修正する。

## 後続Issueへの引き継ぎ

- verify/golden/, verify/aexlo/, verify/ae-a8n/, verify/bench/ の中身は
  Issue #4（描画コア・最適化）で実装する。基盤整備だけで閉じない。
- core.yml の cargo 実行は crates/ 検出guard付き（Issue #4 で crates/ が追加された時点で全ステップが実行される）。
  → **2027-01-01 追記（Issue #4 実装PR）**: crates/ 追加に伴いguardを撤去し、cargo各stepは
  無条件で実行される。あわせて golden 再生成（`make -C ref golden` + `git diff --exit-code`）
  が恒久stepとして追加された。CI実行は run 53096292558 以降 success。
## runner 移行記録（macos-14 → macos-26）

- GitHub Actions の `macos-14` runner label は **2026-11-02 に retire 済み**。
  `build.yml` は `macos-26`（arm64）+ Xcode **26.6** pin に移行済み
  （移行commit: `fb2c2a05c2f74070717b181436a151eb685abe99`）。
- 情報源（2027-01-01 確認）:
  - https://github.com/actions/runner-images/issues/13518
  - https://github.com/actions/runner-images/issues/15456
- 本ADR・AGENTS.md・verify/README.md の runner 表記も `macos-26` に統一した。
