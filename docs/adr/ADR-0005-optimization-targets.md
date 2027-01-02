# ADR-0005: 最適化の対象負荷・目標・実測

- Status: Accepted（Issue #4 の受入項目（最適化）としての記録。§6 は性能是正 Issue #6 の追記）
- Date: 2027-01-01（作業日）
- Related: Issue #4（描画コア移行・最適化）, ADR-0004,
  docs/render-core-contract.md, verify/bench/results_2027_01_01.json,
  verify/bench/results_ci_53098169233.json

## 1. 対象負荷（事前指定）

Issue 固有仕様「幾何判定と色合成を分離。円内外の早期判定を基準に行単位処理と
境界帯の演算量を測る」より:

| 負荷 | 定義 | なぜ主要か |
| --- | --- | --- |
| **高負荷: line_heavy** | Line モード（angle 37°）全画面 per-pixel | Line モードは幾何早期判定が効かない全画素走査。旧実装のPF_Iterate callback-per-pixel間接呼び出しを毎画素払う経路 |
| **軽負荷: circle_light** | Circle モード、半径60（画面中心） | 円bbox早期判定+行単位spanが効く経路。ただし全体は全画面コピーが支配 |
| サイズ | 1080p (1920×1080) / 4K (3840×2160) | 受入3の指定 |
| 深度 | 8bpp（主要）+ 32bpp（line_heavyのみ） | 16bppは8bppと同じ制御フロー（ベンチ対象外と明記） |

比較対象: **ref harness**（旧カーネルをverbatim抽出、`make -C ref lib` で -O2
ビルド、FFI経由）。旧リリースビルドと同一の最適化水準。

## 2. 幾何・行単位処理の演算量（`cargo run --example opcounts` 実測）

```
circle_light r=60  1080p: frame=2073600 bbox=15129 (0.007x frame) row_span=12191 band=512 full=11049
circle_light r=60  4K   : frame=8294400 bbox=15129 (0.002x frame) row_span=12191 band=512 full=11049
circle_full  r=2000 1080p: frame=2073600 bbox=2073600 (1.000x frame) row_span=2073600 band=0 full=2073600
line mode: 全画素走査（1080p = 2,073,600 px / 4K = 8,294,400 px）
```

- 円モードはbboxで**0.7%**（r=60, 1080p）の画素のみ処理。さらに行単位spanで
  bbox 15,129 → 12,191 画素（**-19.5%**）に削減。AA境界帯（部分coverage）は512画素。
- 行単位spanの除外画素は旧実装のf32演算でも「coverage 0 = 入力コピー」になる
  ことが証明済み（docs/render-core-contract.md §4.5）で、**出力はbit等価**。

## 3. 性能実測（criterion, 2027-01-01）

- コマンド: `cd core && cargo bench --features ref --bench kernel`
  （warmup 3s、1080p=30サンプル / 4K=10サンプル、中央値/p95 = 
  `verify/bench/results_2027_01_01.json`）
- 環境: Linux x86_64, Intel Xeon E-2288G 3.70GHz, rustc 1.101.0,
  ref = g++ 14.2 -O2
- **重要な測定上の制約**: 開発機はマルチテナント（他製品エージェントのbenchが
  並走、load average 2.8〜8.5）。3回測定した。メモリ帯域に敏感な
  circle_lightの絶対値は2倍以上変動し、**カーネル差として判定できない**。

### 同一run内比較（最新: line_heavy_d8=run3、他=run2）

| 負荷/深度/サイズ | Rust中央値 | ref中央値 | 中央値短縮 |
| --- | ---: | ---: | ---: |
| line_heavy d8 1080p | 8.944 ms | 10.341 ms | **+13.5%** |
| line_heavy d8 4k | 34.179 ms | 41.462 ms | **+17.6%** |
| line_heavy d32 1080p | 17.417 ms | 22.023 ms | **+20.9%** |
| line_heavy d32 4k | 81.628 ms | 93.455 ms | **+12.7%** |
| circle_light d8 1080p | 3.801 ms | 3.261 ms | -16.6%（ノイズ判定） |
| circle_light d8 4k | 11.681 ms | 10.590 ms | -10.3%（ノイズ判定） |

### run間変動（正直な記録。run_log の数値は criterion の slope 推定値）

- line_heavy_d8/1080p（slope）: run1 = 14.289 vs 14.315（±0.2%）→ run2 = 6.297 vs
  14.199 → run3 = 8.931 vs 8.179。run1は並走benchの影響で両者が同時に劣化した。
  run3ではslope比較ではほぼ互角、中央値比較では rust +13.5% — **8bpp lineは
  改善の幅度が環境変動と同程度であり、確定判定には静穏環境の再計測が必要**。
- line_heavy_d32 は3回すべてでrustが一貫して短縮（中央値で +13〜21%）。

### 3.5 CI静穏環境での再計測（最終条件の充足, 2027-01-01）

§4 の条件付き判定の最終条件として、CI bench job（GitHub Actions ubuntu-latest
4-core専有runner = 静穏環境、監督裁定2の条件）で再計測した。

- 実行: `gh workflow run core.yml --ref 4 -f bench=true`
  → run 53098169233（成功, bench 2m41s）
- コマンド・条件は同一（`cd core && cargo bench --features ref --bench kernel`、
  warmup 3s、1080p=30サンプル / 4K=10サンプル）
- 生データ: criterion artifact → `verify/bench/results_ci_53098169233.json`
  （中央値は criterion estimates.json と同一値であることを照合済み）

| 負荷/深度/サイズ | Rust中央値 | ref中央値 | 中央値短縮 | p95 (rust/ref) |
| --- | ---: | ---: | ---: | ---: |
| line_heavy d8 1080p | 3.771 ms | 4.376 ms | **+13.8%** | 3.790 / 4.452 ms |
| line_heavy d8 4k | 15.284 ms | 17.330 ms | **+11.8%** | 15.503 / 17.535 ms |
| line_heavy d32 1080p | 4.508 ms | 5.691 ms | **+20.8%** | 4.628 / 5.824 ms |
| line_heavy d32 4k | 19.888 ms | 22.924 ms | **+13.2%** | 20.296 / 23.375 ms |
| circle_light d8 1080p | 0.346 ms | 0.399 ms | +13.3% | 0.406 / 0.414 ms |
| circle_light d8 4k | 4.415 ms | 4.055 ms | **-8.9%** | 5.058 / 4.277 ms |

絶対値は開発機（§3）より小さくなった（負荷変動なし・CPU差）。line_heavy系は
開発機と同一傾向で改善幅度が安定して再現した。

## 4. 判定

- **32bpp line（高負荷）**: 開発機3run一貫 + CI静穏環境 +20.8% / +13.2%。
  **改善証明確定**（目標の中央値10%超を達成）。
- **8bpp line（高負荷・主要深度）**: CI静穏環境で **+13.8%（1080p） / +11.8%（4K）**
  （p95も同程度の短縮）。§3の条件付き判定の最終条件を充足し、**改善証明確定**
  （目標の中央値10%超を達成）。
- **circle_light（軽負荷・8bpp）**: CI静穏環境でも開発機と同傾向:
  1080pは +13.3% 改善、**4Kは -8.9% 悪化**（p95でも -18% 差）。4Kの悪化は
  静穏環境で再現性があり環境ノイズとは言えない。ただし1回のCI runのみで、
  絶対差は 0.36 ms/フレーム。
  **監督裁定（2027-01-01）: circle_light 4K d8 の -8.9% は性能是正Issueで追跡**
  （Issue本文の「他条件でばらつきを超える悪化は是正か判断待ち」の判断待ち側を採用。
  主要負荷 line_heavy は改善証明済みのため本PRの妨げとはしない。是正
  （SIMD化等）は本PRには含めず、監督が起票する性能是正Issueで実施する）。
- 反復ばらつき: ref harnessは決定的（golden生成時に同一機で二重描画が
  byte一致 = ばらつき0を確認済み）。開発機の「ばらつき」は測定環境の負荷変動
  （CIでは観測されず）。

## 5. 最適化の継続課題（Issue #4 の受入項目として）

- 8bpp line経路はbit互換のfloat演算（丸め+0.5fの切り捨て）が主体で、
  scalar実装のままではこれ以上の大幅短縮は見込みにくい。SIMD（coverageの
  ベクトル化・ブレンドのベクトル化）で同一出力を保ったまま測り直す。
- 円モードのコピーは行単位memcpyが最適。済み（これ以上の工夫余地は小さい）。
- 巨大パラメータ（半径3000等）のbbox計算はフレーム単位1回のため無視できる。
- **circle_light 4K d8 の -8.9%（§3.5）は性能是正Issueで追跡**（監督裁定
  2027-01-01。本PRのスコープ外とし、是正は追跡Issueで実施する）。

## 6. 性能是正 Issue #6: circle_light 4K d8 の -8.9% の分析（2027-01-01 追記）

Issue #6（性能是正）として §3.5 の circle_light 4K d8 -8.9% を分析した。

### 6.1 支配要因の分析（コードリーディング＋開発機実験）

- circle_light のフレーム時間は圏外コピーが支配する: 4K d8 では全
  8,294,400画素のコピーに対し、円のbbox処理は12,191画素（0.15%）。
- Rust実装（`kernel/mod.rs`）とref実装（`ref/ae_stub.h` の
  PF_COPY置換 `ref_pf_copy_world`）のコピーは**同一構造**: 行単位・
  画素領域のみの `memcpy`（4K d8: 2160回×15,360B）。パディング非書込の
  セマンティクスも同一。
- Rustは行span反復（12,191画素）でrefのbbox反復（15,129画素）より
  処理量が少ない。すなわちcircleモードのカーネル仕事量は Rust ≦ ref。
- 開発機（E-2288G, load avg 0.6台）での検証:
  - マイクロベンチ: 行単位コピー2160回と単一memcpy(33MB)は同等
    （min 2.03 vs 2.18 ms）。コピー戦略の差ではない。
  - **paired計測**（rust/refをサンプル毎に交互測定）:
    4K d8 = 2.603 vs 2.594 ms（差 +0.009 ms = 0.35%、ばらつき以内）、
    1080p = 0.607 vs 0.608 ms。**カーネル性能は同等**。
  - 同じ開発機で通常のcriterion bench（unpaired）を流すと劣化が再現
    （rust 10.06 vs ref 8.69 ms, -13.6%）。

### 6.2 判定: 計測アーティファクト

`benches/kernel.rs` は kernel_rust グループ全ケースを測ってから
kernel_ref グループを測る。circle_light 4K は各グループの最後尾で、
両グループの測定は数分離れている。メモリ帯域律速ケース（66MB/frame）
は負荷変動で絶対時間が2倍以上動く（§3 既記録）ため、**グループ間の
機械ドリフトが実装差と区別できない**。paired計測で差が消えることから、
§3.5 の -8.9% はカーネル差ではなくグループ分離測定のドリフトである。

### 6.3 計測器の是正（Issue #6 の実施内容）

- `crates/render-core/benches/paired.rs` を追加: ADR-0005 の全6ケースを
  rust/ref交互に測定し、**ペア毎の rust/ref 比率の中央値**を報告する
  （乗法的ドリフトは分子分母に同乗するため消去される）。
  `PAIRED_RESULTS` JSON行を `verify/bench/results_ci_<run>_paired.json`
  として保存する。criterion bench（`kernel.rs`）は継続互換用として維持。
- `core.yml` の bench job に paired bench を追加（artifact: paired-bench.txt）。
- カーネル本体（`render-core`/`render-ffi`）は**変更なし**: circleモードの
  仕事量がref以下である以上、カーネル側に是正対象がないため（§6.1）。
  golden 49エントリ byte一致は変更なしで維持される。

### 6.4 CI静穏環境での最終判定（2027-01-01、run 53130504156）

- 実行: `gh workflow run core.yml --ref 6 -f bench=true`
  → [run 53130504156](https://github.com/rebuildup/Ae_sep_color/actions/runs/53130504156)
  （全job成功。生データ: `verify/bench/results_ci_53130504156_paired.json`）

**paired（交互測定、ペア毎比率の中央値。rust < 1.0 = rustが速い）:**

| ケース | rust中央値 | ref中央値 | paired ratio | 短縮 |
| --- | ---: | ---: | ---: | ---: |
| line_heavy d8 1080p | 3.768 ms | 4.250 ms | 0.8876 | **+11.2%** |
| line_heavy d8 4k | 15.001 ms | 16.930 ms | 0.8863 | **+11.4%** |
| line_heavy d32 1080p | 4.244 ms | 5.428 ms | 0.7833 | **+21.7%** |
| line_heavy d32 4k | 16.829 ms | 21.523 ms | 0.7826 | **+21.7%** |
| circle_light d8 1080p | 0.361 ms | 0.372 ms | 0.9676 | +3.2% |
| **circle_light d8 4k** | **3.286 ms** | **3.310 ms** | **0.9928** | **+0.7%** |

**criterion継続測定（同run、旧計測器での比較）:**

- circle_light d8 4k: rust 3.108 vs ref 3.070 ms（**-1.2%**）。
  同一カーネル・同一計測器でも run 53098169233 では -8.9% だった。
  つまり「静穏CI」のrunner間でもメモリ律速ケースの絶対値はrun毎に
  大きくドリフトし（rust中央値 4.415→3.108 ms = 30%変動）、旧計測器の
  グループ分離比較はこのドリフトを実装差として拾っていた。
- line_heavy系: +10.4〜+20.3% 短縮（§3.5 と同一傾向、改善維持）。

**判定（Issue #6 受入条件に対して）:**

1. circle_light 4K d8 の劣化解消: paired ratio 0.9928（rustが0.7%速い）
   で旧実装の反復ばらつき以内 = **劣化は計測アーティファクトと確定し解消**。
2. 主要負荷（line_heavy）の改善証明は維持（paired +11.2〜+21.7%、
   criterion +10.4〜+20.3%）。目標の中央値10%超も維持。
3. golden 49エントリ byte一致はカーネル変更なしで維持。

性能是正の結論: カーネル側の是正対象は存在せず（§6.1）、計測器の是正
（paired A/B bench の導入）をもって本件は完了とする。
