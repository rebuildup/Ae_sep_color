# ref/ — 旧実装参照harness

旧 sep_color の描画カーネルを **改変なし** でAEホスト外でcompileし、
golden期待値の生成（`make golden`）と性能比較（`make lib` → bench FFI）に使う。

## 旧カーネルの調達（verbatim snapshot）

- 正本: `ref/old/sep_color.cpp` — 移行前（branch `1` HEAD `fb2c2a05c2f74070717b181436a151eb685abe99`）
  の `sep_color.cpp` の **バイト同一のsnapshot**。sha256
  `c22d715786106697b711fc107e2632aa044f0777bff1d55ca4a3061bb5dc35da`
  （`make check-snapshot` で検証）。
- ホスト層置換後も本snapshotは更新しない。旧カーネルの比較基準を固定する。
- `ref/extract.sh` が marker（正規表現）で関数ブロックを brace-counting で抽出し
  `build/old_kernel.inc` を生成する（空白行含め verbatim、手修正なし）。

### 抽出対象（`ref/Makefile` の MARKERS）

| ブロック | 旧ファイル内の位置 |
| --- | --- |
| `namespace Constants` | 数学定数・閾値・変換定数 |
| `FastBlend` / `FastBlend16` / `FastBlendFloat` | 色合成（丸め込み） |
| `struct IterateRefcon` | カーネル引数 |
| `IteratePix8` / `Render8Iterate` | 8bpp 経路 |
| `IteratePix16` / `Render16Iterate` | 16bpp 経路 |
| `IteratePix32` / `Render32Iterate` | 32bpp 経路 |
| `Render` | 深度ディスパッチ |

## suite呼び出しの stub 代替箇所（`ref/ae_stub/ae_stub.h`）

旧コードの **カーネル部分は未変更** のまま、以下のAE suite呼び出しのみを最小stubで代替する:

| # | 旧呼び出し | 代替内容 |
| --- | --- | --- |
| 1 | `AEGP_SuiteHandler suites(in_data->pica_basicP)` | 何も持たないstubクラス |
| 2 | `PF_Iterate{8,16,Float}Suite1()->iterate(in_data, y0, y1, src, &area, &rc, fn, output)` | 通常ループ。行 `y ∈ [max(y0, area.top), min(y1, area.bottom))`、`x ∈ [area.left, area.right)`。`fn(refcon, x, y, &in, &out)` を `src` から1ピクセル読み、`dst` へ書く。反転/空 area は無反復 |
| 3 | `PF_COPY(src, dst, e0, e1)` | 行ごとに **画素領域のみ**（`width * pixel_size` バイト）をmemcpy。行paddingは書かない |
| 4 | `PF_WORLD_IS_DEEP(w)` / `PF_WorldFlag_DEEP`/`_FLOAT` | stub macro/定数（`DEEP=1`, `FLOAT=2`。AE SDK値） |

補足:
- (2) の行範囲は、旧suiteが`area.top/bottom`をどう扱うかによらず出力が等価になる
  （bbox外の行の x 範囲は円外のみのため早期判定でcopyされる）ことを
  docs/spec/render-core-contract.md に記録した。
- (3) の「画素領域のみ」は、AEが同一ジオメトリのworldを割り当てるため
  実運用で差が出ない領域（行padding）の契約を本harnessが定義したもの。

## 生データ（raw dump）のバイト順

dumpは **AE world の物理メモリ順 = `PF_Pixel{alpha, red, green, blue}`** 
（8bpp u8、16bpp u16 LE、32bpp f32 LE）。行paddingを含む全行分。
共通契約（SUPERVISION §5.2）の「BGRA」は論理的なpremultiplied 4chを指すもので、
物理バイト順はAEネイティブ（A,R,G,B）とする（swizzle無しでbit等価を出すため）。
この解釈の逸脱は docs/spec/render-core-contract.md と ADR-0004 に記録し、
監督確認事項としてある。

## 参照契約の固定: `-ffp-contract=off`

CI実証（run 53095476279）で発見: Ubuntu 24.04 の GCC は x86-64-v3（FMA命令あり）
を既定ターゲットとし、C++の `-ffp-contract=fast` 既定により `a*b+c` 形
（`src + (dst-src)*cov`、`fx*cs + fy*sn`）がFMAに縮約され、32bppの丸めと
16bppのtrigケースの丸め結果が変わる（= 旧実装の**出力はコンパイタの縮約挙動に
依存して平台上変動する**）。ref harness は `-ffp-contract=off` を明示し、
縮約なしのIEEE演算を参照契約として固定する。

- Rustコアも暗黙の縮約を行わないため、goldenは **同一の非縮約契約** で一致する。
- 旧リリースバイナリアーキンテクチャ別の縮約挙動（例: arm64 macOS の clang は
  縮約する可能性が高い）は、プラットフォーム横断のbit一致が**元々保証されて
  いない**ことを意味する。aexlo比較は同一プラットフォーム上の旧/新バイナリ
  同士で行い、d32は許容差1e-6、d16の縮約起因差（±1/32768）は比較時に分類する。

## ビルド・生成

```sh
make -C ref check-snapshot   # snapshotのsha256検証
make -C ref all              # build/harness (golden generator, -O2)
make -C ref golden            # ../verify/golden/ を再生成（決定的）
make -C ref lib               # build/libref_kernel.a (bench FFI: ref_render_frame)
```

goldenの再現は完全に決定的（manifest は実行ごとにbyte同一。日時等は含まない）。
CI（core.yml release step）は `make -C ref golden && git diff --exit-code -- verify/golden`
で再現を確認する。

## bench FFI（`ref_render_frame`）

`AcParams`（カーネル単位）からパラメータ単位への逆変換は固定小数の丸めが
最大 1/65536 度の誤差を持つ。**性能測定専用** であり、等価性検証は
`make golden`（パラメータ単位の値を直接与える）経路で行う。
