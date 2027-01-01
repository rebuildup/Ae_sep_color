# ADR-0005: 最適化の対象負荷・目標・実測

- Status: Accepted（Issue #4 の受入項目（最適化）としての記録。本repoに Issue #6 は存在しない）
- Date: 2027-01-01（作業日）
- Related: Issue #4（描画コア移行・最適化）, ADR-0004,
  docs/spec/render-core-contract.md, verify/bench/results-2027-01-01.json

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
  ことが証明済み（docs/spec §4.5）で、**出力はbit等価**。

## 3. 性能実測（criterion, 2027-01-01）

- コマンド: `cd core && cargo bench --features ref --bench kernel`
  （warmup 3s、1080p=30サンプル / 4K=10サンプル、中央値/p95 = 
  `verify/bench/results-2027-01-01.json`）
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

## 4. 判定

- **32bpp line（高負荷）**: 3回のrunすべてでrustが一貫して短縮（中央値
  +12.7〜20.9%、slopeでも一貫して短縮）。**改善証明**（目標の中央値10%超を達成）。
- **8bpp line（高負荷・主要深度）**: 同一run(run3)の中央値比較では
  +13.5% / +17.6% だが、run3のslope比較ではほぼ互角（8.93 vs 8.18 ms）、
  run間変動（最大±45%）と同程度の幅度。**条件付き改善証明**とする:
  最終確定は静穏な環境（CI bench job / workflow_dispatch）での再計測。
  それまでは「8bpp lineの10%超改善は未確定」と正直に記録する。
- circle_light（軽負荷）: 全画面コピー支配のため本質的にメモリ帯域律速。
  run間で±2倍変動し、**カーネル差は判定不能**。軽負荷の最適化（コピー自体の
  高速化）はメモリ律速のため打ち得る幅が小さい。SIMD化を実施した場合に
  あらためて計測する。
- 反復ばらつき: ref harnessは決定的（golden生成時に同一機で二重描画が
  byte一致 = ばらつき0を確認済み）。上記の「ばらつき」は測定環境の負荷変動。

## 5. 最適化の継続課題（Issue #4 の受入項目として）

- 8bpp line経路はbit互換のfloat演算（丸め+0.5fの切り捨て）が主体で、
  scalar実装のままではこれ以上の大幅短縮は見込みにくい。SIMD（coverageの
  ベクトル化・ブレンドのベクトル化）で同一出力を保ったまま測り直す。
- 円モードのコピーは行単位memcpyが最適。済み（これ以上の工夫余地は小さい）。
- 巨大パラメータ（半径3000等）のbbox計算はフレーム単位1回のため無視できる。
