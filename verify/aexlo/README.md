# verify/aexlo/ — ホスト外バイナリ比較（旧SHA版 vs 候補版）

[potistudio/aexlo](https://github.com/potistudio/aexlo)（AEプラグインランタイムの
エミュレータ）で**旧SHA版と候補版のバイナリを別プロセスでロード**し、
同一入力・同一パラメータで描画して差分比較するドライバ。

- 実行環境: **win x64 / mac arm64 のみ**（Linuxでは描画実行不可）。
  CI（`.github/workflows/verify.yml` の workflow_dispatch matrix）で実行する。
- **compileはLinuxでも可能**（aexlo 0.2.0以降）。`.github/workflows/core.yml` の
  `aexlo-check` jobが `cargo check --locked` をpush/PRごとに実行する。
- 描画実行は本開発環境（Linux x86_64）では **NOT_RUN**（成功扱いにしない）。
  SDK token更新後にverify.yml dispatchで実施する。
- **aexlo pin（監督裁定 2027-01-01）**: crates.io **`=0.4.0`**（git tag v0.4.0 =
  d2cb2cf）に固定し、Cargo.lockをcommit、CIは`--locked`で実行。
  0.1.0のE0308（after-effects-sysのPF_Err_NONE型不一致）はLinux限定の問題で
  v0.2.0で解消済み。master HEAD fcb4437はlibソースv0.4.0と同一のため追従不要。
  0.4.0はbreaking変更あり（World Transform合成のAE 2026実機一致化、stub
  callbackの`PF_Err_INVALID_CALLBACK`化等）のためdriverは0.4.0 APIで書いている。
  **旧SHA版と候補版は同一aexlo版で比較する**（host差は混入しない）。
  金比較ファイルはaexlo版変更時に作り直すこと。

## 手順（CI / 手動）

```sh
# 1) 旧バイナリと候補バイナリを用意（SDK token更新後にビルド可能）
#    old: 比較元SHA（PR本文に記録）でビルドした .aex / .plugin
#    new: 候補SHAでビルドした .aex / .plugin

# 2) それぞれ別プロセスで描画（ラベル old / new）
cargo run --release -p aexlo-compare -- render --plugin <old.aex>   --label old --outdir out-old
cargo run --release -p aexlo-compare -- render --plugin <new.aex>   --label new --outdir out-new

# 3) 比較（8/16bppは完全一致、32bppは許容差 1e-6 = golden と同一）
cargo run --release -p aexlo-compare -- compare --old out-old --new out-new
```

対象ケースは `cases.json`（golden のサブセット: line_diag / circle_normal /
circle_r0、各深度 8/16/32、入力は golden と同じLCG系列）。

## 失敗分類

| 区分 | 検出方法 |
| --- | --- |
| 未実装suite | `render` 出力の `unimplemented-suite\|...` エラー、または `.error` ファイル |
| stub | 未実装host callbackは0.4.0では `PF_Err_INVALID_CALLBACK` を返す（0.1の黙示成功から変更）。エラー文字列にこのカテゴリを含めて記録する |
| timeout | GitHub Actions の step timeout（プロセスをCI側で打ち切り） |
| 描画差分 | `compare` の `RENDER-DIFF` 行（max_abs_err / diff_pixels 付き） |

「一致」と「判定できなかった」を混ぜないこと: `.error` ファイルがある場合は
比較結果にかかわらず失敗として記録する。

## 既知の未検証事項（正直な記録）

- **aexlo 0.1.0 は上流がcompile不能**（依存 `after-effects-sys` 0.4.0 の型不一致）。
  別agentがcompile可能なpin版を調査中で、**pin版は監督の横断通知に従う**。
  Cargo.lock をcommitする運用とし、通知後にlockごと更新する。

- ドライバは aexlo 0.1 の公開API（`Host::get().load` / `set_input_layer` /
  `set_param` / `render_frame` / `read_output`）を前提に書いたが、
  **本環境ではcompile・実行ともに未検証**（aexloはwin/mac専用）。
  初回の workflow_dispatch 実行時にAPI差分を整合すること。
- `ParamValue::Point/Int/Float/Color` の判別子が sep_color の
  パラメータ型（point/popup/angle/float slider/color）と対応するかは
  実機での値読戻し（ae-a8n）と合わせて確認する。
