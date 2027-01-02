# sep_color 描画コア契約（render-core contract）

- Status: Accepted（Issue #4 実装に伴い確定。将来の変更はADRで記録してから本書を更新）
- 遢移元: SUPERVISION.md §5（横断共通契約）の製品版
- 比較元（旧実装）: `ref/snapshot/sep_color.cpp`（branch `1` HEAD `fb2c2a05c2f74070717b181436a151eb685abe99` 時点の
  `sep_color.cpp` のverbatim snapshot。sha256 `c22d715786106697b711fc107e2632aa044f0777bff1d55ca4a3061bb5dc35da`）
- 本書の内容は `crates/render-core/tests/contract.rs` + `fixtures/contract.json`（ソース照合）と
  `verify/golden/`（出力照合）で固定されている。**ここに書かれた値を変える場合は旧AEP互換の影響をADRに記録すること。**

## 1. 登録情報（変更禁止）

| 項目 | 値 | 正本 |
| --- | --- | --- |
| PiPL Name | `sep_color` | sep_colorPiPL.r |
| Category | `361do_plugins` | sep_colorPiPL.r / PluginDataEntryFunction2 |
| PiPL Match Name | `361do_sep_color` | sep_colorPiPL.r |
| 登録 Match Name（PF_REGISTER_EFFECT_EXT2） | `361do sep_color` | sep_color.cpp |
| Entry point | `EffectMain` | sep_colorPiPL.r |
| AE_Effect_Version | `0x00088001` = `PF_VERSION(1,1,0,PF_Stage_DEVELOP,1)` | sep_colorPiPL.r |
| Global OutFlags | `0x02000000`（PF_OutFlag_DEEP_COLOR_AWARE） | sep_colorPiPL.r / GlobalSetup |
| Global OutFlags2 | `0x08000001`（SUPPORTS_THREADED_RENDERING \| FLOAT_COLOR_AWARE） | 同上 |
| Support URL | `https://x.com/361do_sleep` | sep_colorPiPL.r |

**既知の不一致（保存・修正しない）**: PiPL match name `361do_sep_color` と登録時 match name
`361do sep_color`（アンダースコア/空白）が異なる。旧実装からの一貫した状態であり、
本移行では保存する。修正する場合は別Issueで期待値を定義する。

## 2. パラメータ（disk ID順、変更禁止）

旧AEPはパラメータをこのID順で保存する。順序・型・既定値・範囲は一切変更しない。

| disk ID | enum | 名前 | 型 | 既定値 | 範囲/備考 |
| --- | --- | --- | --- | --- | --- |
| 0 | ID_INPUT | Input | layer | — | 入力レイヤ |
| 1 | ID_ANCHOR_POINT | Anchor Point | point | (50, 50) | 16.16固定小数で格納 |
| 2 | ID_MODE | Mode | popup | 1 (Line) | 2項目 `Line\|Circle` |
| 3 | ID_ANGLE | Angle | angle | 0° | 固定小数（deg<<16） |
| 4 | ID_RADIUS | Radius | float slider | 0 | valid 0..3000 / slider 0..500 / step 100 / precision integer |
| 5 | ID_COLOR | Color | color | (255, 0, 0) | 8bit PF_Color |

- `out_data->num_params = SKELETON_NUM_PARAMS = 6`。

## 3. 深度対応とディスパッチ（変更禁止）

- 対応深度: 8bpp / 16bpp / 32bpp float（premultiplied）。
- ディスパッチ（旧 `Render()` のまま）:
  1. `!PF_WORLD_IS_DEEP(output)` かつ `world_flags & PF_WorldFlag_FLOAT(0x2)` → 32bpp
  2. `PF_WORLD_IS_DEEP`（`world_flags & PF_WorldFlag_DEEP=0x1`） → 16bpp
  3. それ以外 → 8bpp

## 4. 描画経路（カーネル契約）

幾何判定（coverage）と色合成（blend）は分離実装（`crates/render-core/src/geom.rs`, `blend.rs`）。
すべての浮動小数演算は旧カーネルの式・順序をそのまま再現する。

### 4.1 共通

- `edge_width = 1/sqrt(2) = 0.70710678118654752440f`（AA帯幅）
- `coverage_epsilon = 0.0001f`（以下→入力を保持）
- `coverage_full = 0.9999f`（以上→効果色で塗り）
- `alpha` は**常に 入力のalphaをそのまま出力**する（全モード・全深度）
- カーネル単位への変換（ホスト層 `Render()` が実施）:
  - `anchor = td.x_value >> 16`
  - `angle_rad = (ad.value >> 16) * (PI/180)`、`PI = 3.14159265358979323846f`
  - `downsample = den / num`（float）
  - `fx = (x - anchor_x) * downsample_x`、`fy = (y - anchor_y) * downsample_y`

### 4.2 Line モード（mode == 1）

- 全画面を走査（bboxなし）。
- `rot_x = fx*cos(angle) + fy*sin(angle)`
- `rot_x <= -edge_width` → 入力コピー / `rot_x >= edge_width` → 効果色 / それ以外は
  `coverage = (rot_x/edge_width + 1) * 0.5`
- 8/16bpp: coverage閾値判定→ブレンド。32bpp: coverageを `[0,1]` にクランプ（旧
  `std::max(0.0f, std::min(1.0f, ...))` のNaN意味を保存: `0.0f.max(1.0f32.min(x))`）。

### 4.3 Circle モード（mode != 1 — 1以外はすべてCircle）

1. 入力→出力へ**画素領域のみ**全行コピー（旧 `PF_COPY` 相当。行paddingは書かない）
2. bbox: `ex = (radius + edge_width) / max(downsample, 1e-6f)` として
   `x0 = max(0, floor(anchor_x - ex))`、`x1 = min(width, ceil(anchor_x + ex) + 1)`（y同様）。
   反転/空bboxは無処理（純コピー）。
3. bbox内: `dist2 = fx² + fy²`
   - `dist2 >= (radius+edge_width)²` → 入力コピー（32bppはcoverageクランプ=0で同一結果）
   - `dist2 <= (radius-edge_width)²` → 効果色
   - それ以外 `coverage = ((radius - sqrt(dist2))/edge_width + 1) * 0.5` → ブレンド

### 4.4 色合成

- 8bpp: `out = (u8)(src + (dst - src)*coverage + 0.5f)`（src=入力, dst=効果色, C型切り捨て）
- 16bpp: 同式（u16）。効果色は `r16 = (u16)(color8 * 32768/255 + 127)` で変換
  — **color=255 のとき r16=32895 となり AE の 0..32768 範囲を超えるが旧実装の既存挙動のため保存する**
- 32bpp: `out = src + (dst - src)*coverage`（丸めなし）。効果色は `color8 / 255.0f`

### 4.5 幾何帯の早期判定（行単位処理）

Rustコアは円モードで行単位のx範囲（`Ctx::circle_row_span`）を計算する。
除外した画素は旧実装のf32演算でも幾何判定が「外側」（coverage 0/入力コピー）に
なることが証明済みの保守的な範囲（余白2.0 fx単位）であり、出力は旧実装と同一。
演算量の計測（`cargo run --example opcounts`）は ADR-0005 に記録。

**余白2.0（fx単位）の導出**: `Ctx::circle_row_span` は f64 で `dy2 = r_plus2 − fy²`
（`fy` は旧実装と同一のf32値。f32×f32 の積はf64で厳密）を計算し、除外画素は
`|fx| ≥ sqrt(dy2) + 2.0` を満たすよう範囲を切る。2.0 は (a) `fx = round_f32((x−ax)·dsx)`
の丸め誤差（相対 2⁻²⁴）、(b) sqrtの丸め、(c) 範囲端のfloor/ceil の1px未満の切り詰め、
を合わせて吸収する余白であり、契約範囲（半径 ≤ 3000、AE downsample）では
合計誤差が 1 未満（≪ 2.0）。よって除外画素の真の `fx² + fy² ≥ r_plus2 + 2·sqrt(dy2) + 1`
であり、旧実装の `dist2 = round_f32(round_f32(fx²) + fy²)` は最近接丸め（各段階で真値に
最も近いf32へ丸める。`r_plus2` 自体はf32表現可能値）のため結果も `≥ r_plus2` が保証される。
`dist2 ≥ r_plus2` は幾何判定 `Outside`（coverage 0 = 入力コピー）と一致するため、
除外は出力にbit等価。この不変条件は
`crates/render-core/tests/props.rs::circle_row_span_exclusions_are_all_outside`
がパラメータ掃引（半径0/極小/3000超、コーナー/画面外anchor、downsample 1/0.5/2/0.125、
歪んだフレーム）で恒久検証する。

### 4.6 既知のUB代替（記録済み逸脱）

旧C++の `static_cast<int>` は範囲外で未定義動作。Rustは飽和変換+クランプを行う。
**パラメータが契約範囲内（anchor は画面座標程度、radius 0..3000）のときは両者は同一**。
範囲外（例: 極端なanchor/radius）では旧はUB、新は飽和後のbbox（=全域）として動作する。
NaNパラメータの挙動も同様に「UBではなく定義済み動作」に置き換わる（`tests/failure.rs`）。

## 5. C ABI（`sep_color_render_frame`）

```c
AcStatus sep_color_render_frame(const AcParams *params,
                                const AcBuffer *input,
                                AcBuffer *output,
                                AcBuffer *temp,   /* 未使用。NULLを渡す（非NULLは無視） */
                                AcStatus *err);   /* 常に戻り値と同一値を書く */
```

- 構造体: `sep_color_core_abi.h`（host用）/ `crates/render-ffi/src/lib.rs`（実装）/
  `ref/kernel_abi.h`（参照harness）。レイアウトは `tests/failure.rs` の layout pin と
  C 側 `static_assert` の双方で固定（`AcParams` 32B / `AcBuffer` 32B / `AcGeometry` 16B）。
- 検査（全呼び出し）: null引数、幅/高さ0、`row_bytes < width*pixel_size`、
  `row_bytes*height` オーバーフロー、深度コード（8/16/32以外・入出力不一致）、
  アライメント（16bpp:2 / 32bpp:4）、入出力同一バッファ（別名検出）。
- panic は `catch_unwind` で捕捉し `AcStatus_Panic`（境界をまたぐunwindingなし、abortなし）。
- グローバル可変状態なし・フレーム間状態共有なし（並行実行試験 `tests/concurrency.rs`）。
- `AcParams` はカーネル単位（§4.1の変換済み）。SDK型への依存なし。

### 5.1 ピープレイアウト（SUPERVISION §5.2「BGRA」の解釈）

`AcBuffer` の物理バイト順は **AE world のメモリ順 `A, R, G, B`** とする
（`PF_Pixel{alpha, red, green, blue}` の構造体順）。共通契約の「BGRA」は
premultiplied 4chという論理指定と解釈し、ホスト層でのswizzleは行わない。
理由: (1) 旧カーネルは `PF_Pixel*` で直接worldへアクセスしており、swizzleを挟むと
bit互換と性能目標の両方が損なわれる。(2) 本カーネルではRGB対称であり実装上も
alpha位置(先頭)の特定のみが意味を持つ。本解釈の逸脱は監督確認事項として記録した
（他製品にも共通する解釈）。

## 6. 等価性検証（golden）

- `verify/golden/`: 17ケース×深度（49エントリ。`float_extremes` は32bppのみ）。旧カーネル（ref harness が
  `ref/snapshot/sep_color.cpp` から抽出・`-O2` ビルド）が出力した期待値と、Rustコアの出力を比較。
- 入力: 固定LCG入力 + 水平/斜線(0°/37°/90°)、半径0/極小(0.05)/画面外/全域/コーナー/
  負anchor+半径3000、半透明、余白付きstride（in+8/out+16）、downsample 0.5、
  ブレンド方向検証用ユニフォーム入力、効果色緑/青（`circle_normal_green`/
  `line_diag_blue` — 深度16bppの32895超過保存にも関与）、32bpp負値・白超え
  （`float_extremes`）。
- 8/16bpp: **全バイト完全一致**（行padding含む — paddingは出力初期化ストリームの
  まま保存されることも検証）。32bpp: 許容差 max_abs_err ≤ 1e-6（事前定義）。
  2027-01-01時点の実測は**全深度で完全一致（誤差0、差分画素0）**。
- ref harness の反復ばらつき = 0（同一機で二重描画がbyte同一）を生成時に確認済み。
- 再生成: `make -C ref golden`（決定的。`git diff --exit-code -- verify/golden` でCI確認）。
  参照契約は `-ffp-contract=off` 固定（FMA縮約するツールチェーン上で旧カーネルの
  32bpp丸めが変わることをCI実証済み → 縮約なしを契約とする。詳細は ref/README.md
  「参照契約の固定」）。Rustコアも暗黙縮約なしのため同一契約で比較する。
  旧リリースバイナリ自体はアーキテクチャにより縮約挙動が異なり得る
  （プラットフォーム横断のbit一致は旧実装の性質として保証外）。

## 7. ホスト層（C++）とビルド

- `sep_color.cpp` の `Render()` は薄いホスト層（深度検出→`AcParams` 変換→
  `sep_color_render_frame` 呼び出し）。SDK呼び出し（ParamsSetup、suite、リソース寿命）
  はホストに残す。旧カーネルコード（IteratePix8/16/32, FastBlend, Render*Iterate）は
  **削除済み**（Rust側に一元化、重複実装なし）。
- Win: `Win/sep_color.vcxproj` の全構成に `cargo build --release` のPreBuildEventと
  `render_ffi.lib` リンクを追加。Mac: `plugins/sep_color/project.yml`（XcodeGen）に `preBuildScripts` と
  `-lrender_ffi` を追加。手順詳細は `docs/build-rust-core.md`。
- 本環境（Linux, SDKなし）ではC++は**レビュー済み・未compile検証**。
  compile検証はSDK token更新後のCI（build.yml）で実施。実行はNOT_RUNとして記録する。

## 8. 品質ゲート（本PR）

1. `cargo fmt --check` / `cargo clippy --workspace -- -D warnings` / `cargo test --workspace`
   / `cargo test --workspace --release` — 全green
2. golden等価試験 green（反例含む49エントリ）
3. 契約試験 green（§1〜§4の固定）
4. 並行・失敗注入試験 green
5. bench結果保存（`verify/bench/results_*.json`）と主要負荷での改善証明（ADR-0005）
