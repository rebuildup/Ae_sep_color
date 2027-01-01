# ADR-0004: 描画コアをRustで実装する（Bloodは不採用）

- Status: Accepted
- Date: 2027-01-01（作業日）
- Related: Issue #4（描画コア移行）, SUPERVISION.md §5, docs/spec/render-core-contract.md

## 決定

sep_color の描画カーネル（幾何判定と色合成）を **Rust**（`core/render-core` 純粋lib +
`core/render-ffi` C ABI）として実装し、C++ホスト層（`sep_color.cpp`）は
SDK呼び出し・パラメータ単位変換・リソース寿命のみを持つ薄い層とする。
旧カーネルコード（`IteratePix8/16/32`, `FastBlend*`, `Render*Iterate`）はC++側から
**削除**し、Rust側に一元化する（重複実装による挙動分岐を防ぐ）。

## 根拠

1. **AEなしでの試験可能性**: 旧実装はPF_Iterate suite callback経由でしか動かず、
   期待値生成も差分計測もAE依存だった。Rust化により golden（49エントリ）、
   契約、property、失敗注入、並行実行の全試験が `cargo test` でSDK不要に実行できる。
   実際にこのPRで全49エントリが（32bppの`float_extremes`を含む全深度で）**バイト完全一致**した。
2. **メモリ・並行性の保証**: FFI境界での借用・別名・整列・overflow検査、
   `catch_unwind` によるpanic封じ込め、グローバル可変状態なし（Send/Sync安全・
   並行実行試験 green）を言語レベルで強制できる。旧C++はこれらを規約のみで
   保証していた。
3. **分布・再現ビルド**: cargo + rustc 1.101 stable で Win/Mac 両OSの配布物を
   同一ソースから再現ビルドできる（cargo build --release の staticlib を各OSの
   ビルド定義からリンク）。
4. **性能**: 主要負荷（line full-frame）で旧実装の反復ばらつきを超える改善を
   criterion で測定できた（ADR-0005参照）。旧実装はPF_Iterateの
   callback-per-pixel間接呼び出しを毎ピクセル払っており、Rust化でこれが
   消えることを測定で確認した。

## Blood の不採用（未確認のため）

Issue本文は「Bloodへの置換は、所有権と解放後アクセス防止の保証、FFI、対象OSでの
再現ビルド・配布、出力と性能をRust案と比較し、保証を弱めず採用理由をADRで示せる
場合に限る。**未確認ならRustで進める**」と定める。本環境ではBloodの実体・
ビルド経路・保証内容を確認できなかったため、**不採用**とする。
比較表は作成できない（未確認の対象について虚の比較は書かない）。
Bloodを再検討する場合は別ADRで (a) 所有権/解放後アクセス防止の保証、
(b) C ABI形状、(c) Win/Mac再現ビルド、(d) golden出力、(e) 性能 をRust案と
同一基準で比較すること。

## SUPERVISION §5.2「BGRA」表記の解釈（逸脱の記録）

共通契約の`AcBuffer`コメントは「BGRA u8x4」と書くが、AE worldの物理メモリ順は
`PF_Pixel{alpha, red, green, blue}` の**A,R,G,B**である。旧カーネルは
`PF_Pixel*` で直接アクセスしており、swizzleを挟むとbit互換と性能目標の両方が
損なわれる。よって本製品は「**物理バイト順 = AE world順 (A,R,G,B)**、
BGRAはpremultiplied 4chという論理指定」と解釈した。この解釈は
docs/spec/render-core-contract.md §5.1に明記し、横断契約の明文化を監督に
確認依頼した（他製品にも共通する決定）。

## 既知の非適用（正直な記録）

- 本環境（Linux x86_64・AE SDKなし・SDK token失効）では、C++ホスト層と
  実バイナリのcompile検証は実施できない = **NOT_RUN**。
  「レビュー済み・未compile検証」として証跡化し、compile検証は
  token更新後のCI（build.yml）で行う。
- aexlo（win/mac限定）/ ae-a8n（AEホスト必須）の実行も NOT_RUN。
  入口・手順・期待結果・失敗分類は本PRで整備した。
