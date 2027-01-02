# Rust 描画コアのビルドとリンク手順（Win / Mac）

- Status: Accepted（Issue #4）
- 対象: `crates/`（`render-core` 純粋lib + `render-ffi` C ABI）
- 本環境（Linux, AE SDKなし）では実SDKビルドは不可 = NOT_RUN。
  この文書は**レビュー済み・未compile検証**の手順書であり、SDK token更新後の
  CI/実機で最初に実行して確定させる。

## 0. 共通（Rustツールチェーン）

```sh
rustup default stable      # rustc 1.101.0 で検証
cargo build --release
```

- 成果物:
  - Win: `target/release/render_ffi.lib`（staticlib）+ `render_ffi.dll`（cdylib）
  - macOS: `target/release/librender_ffi.a`（staticlib）+ `librender_ffi.dylib`
- ホスト層がリンクするのは **staticlib のみ**（AEプラグインは単一バイナリ配布）。
- `cargo test --workspace`（+ `--release`）で SDK 不要の全試験
  （golden 49エントリ等価・契約・property・失敗注入・並行）が実行できる。

## 1. Windows（`Win/sep_color.sln` → `sep_color.vcxproj`）

`Win/sep_color.vcxproj` の全構成（Debug/Release × x64/ARM64）に以下を追加済み:

1. **PreBuildEvent**: `cargo build --release --manifest-dir "$(SolutionDir)..\Cargo.toml"`
   （メッセージ: Building the Rust render core (render_ffi staticlib)）
2. **Link > AdditionalDependencies**: `render_ffi.lib;delayimp.lib;...`
3. **Link > AdditionalLibraryDirectories**: `$(SolutionDir)..\target\release;...`
4. `sep_color_core_abi.h` を ClInclude に追加（IDE参照用）

手順:
```sh
# MSVC環境（x64 Native Tools 等）で:
cargo build --release --manifest-dir Cargo.toml
msbuild Win/sep_color.sln /p:Configuration=Release /p:Platform=x64
```
注意: ARM64構成では rustupの `aarch64-pc-windows-msvc` target
（`rustup target add aarch64-pc-windows-msvc`）が必要。
cargoの`--target`指定はPreBuildEventを環境に応じて編集すること（既定はhost target）。

## 2. macOS（XcodeGen `plugins/sep_color/project.yml` → `sep_color.xcodeproj`）

`plugins/sep_color/project.yml` に以下を追加済み:

1. `targets.sep_color.preBuildScripts`: **ユニバーサルビルド**。旧プロジェクトのRelease構成は
   `ARCHS: "arm64 x86_64"`（universal）のため、Rustコアもそれを鏡像する:
   ```sh
   rustup target add aarch64-apple-darwin x86_64-apple-darwin
   cargo build --release --target aarch64-apple-darwin
   cargo build --release --target x86_64-apple-darwin
   lipo -create -output target/release/librender_ffi.a \
     target/aarch64-apple-darwin/release/librender_ffi.a \
     target/x86_64-apple-darwin/release/librender_ffi.a
   ```
   （出力: `$(SRCROOT)/target/release/librender_ffi.a`。単一archのままリンクすると
   もう一方のスライスでシンボル未解決になるためlipoは必須）
2. `settings.base.LIBRARY_SEARCH_PATHS`: `$(SRCROOT)/target/release`
3. `settings.base.OTHER_LDFLAGS`: `-lrender_ffi`
4. sources に `sep_color_core_abi.h`（buildPhase: none）

手順:
```sh
mise install && mise run generate   # xcodegen 2.46.0 で plugins/sep_color/project.yml から生成
mise run build-release              # Mac/ae-macos.sh build Release
```
注意: `Mac/ae-macos.sh` は SDK 25.6 のパス解決を行う（docs/macos-sdk.md）。
Debug構成は `ONLY_ACTIVE_ARCH: YES` だが、preBuildScriptは両archをビルドして
lipoする（スクリプトを構成で分岐させない簡素化。universalでもDebugは問題ない）。

## 3. トラブルシューティング

- `render_ffi.lib が見つからない`: PreBuildEventが走ったか、
  `target/release` に成果物があるか確認（まず `cargo build --release` を手動で）。
- シンボル未解決 `sep_color_render_frame`: リンカーが staticlib を見ているか
  （AdditionalLibraryDirectories / LIBRARY_SEARCH_PATHS）。
- `static_assert` 失敗（`sep_color_core_abi.h`）: Rust側の `#[repr(C)]` 構造体と
  レイアウトがずれている（`crates/render-core/tests/failure.rs` の layout pin も参照）。

## 4. 証跡上の約束

- `cargo fmt --check` / `cargo clippy --workspace -- -D warnings` /
  `cargo test --workspace [--release]` が core.yml で常時実行される。
- 実SDKビルド（build.yml）と aexlo 比較は SDK token 更新後（ADR-0003）。
