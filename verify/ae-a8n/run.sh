#!/bin/sh
# verify/ae-a8n/run.sh — 実AE検証（ae-a8n）の手順スクリプト。
#
# 要件: After Effects が入った macOS / Windows ホスト + ae-a8n (ido-bata/ae-a8n)。
# 本開発環境（Linux x86_64, AEなし）では実行不可 = NOT_RUN。成功扱いにしない。
#
# 目的: 候補ビルドを隔離した実AEに読み込み、旧版で作成したプロジェクトの
# コピーを開き、(1) 値の読戻し、(2) 値の変更、(3) 描画結果を確認する。
# 利用者の既存プロジェクトは変更しない（必ずコピーで行う）。
#
# 使い方（AE入りホスト上）:
#   sh run.sh <path-to-old-project.aep> <path-to-candidate.plugin-or-aex> <outdir>
#
# 期待結果は expected-results.md を参照。

set -eu

OLD_PROJECT="${1:?usage: run.sh <old-project.aep> <candidate-binary> <outdir>}"
CANDIDATE="${2:?candidate binary (.aex / .plugin)}"
OUTDIR="${3:?output dir}"

mkdir -p "$OUTDIR"

# 0) 候補バイナルのSHA256を記録（証跡）
sha256sum "$CANDIDATE" | tee "$OUTDIR/candidate.sha256"

# 1) 旧プロジェクトをコピー（元は絶対に変更しない）
WORK_PROJECT="$OUTDIR/verify-copy.aep"
cp "$OLD_PROJECT" "$WORK_PROJECT"

# 2) 候補を隔離環境のプラグインフォルダへ配置
#    (ae-a8n の隔離プロファイル運用に従う。AE_PLUGIN_DIR は ae-a8n の設定に依存)
echo "install candidate: $CANDIDATE"
echo "open project copy: $WORK_PROJECT"

# 3) ae-a8n で実AEを駆動:
#    a) 候補エフェクトの適用と値読戻し（既定値の照合 — contract.md §2）
#    b) パラメータ変更（Mode: Line/Circle, Angle 37, Radius 18, Color 変更）
#    c) 深度 8/16/32bpp で描画してフレームを書き出し
#    d) 旧版バイナリでも同一手順で書き出し（比較用）
#    ※ ae-a8n の実際のCLI引数はホスト側の ae-a8n バージョンに合わせること。
#       本スクリプトは手順の正本（実行可能な形は初回実行時に確定させる）。
echo "run ae-a8n steps (a)-(d); see expected-results.md"

# 4) 結果は expected-results.md の判定基準で目視/自動比較し、
#    "$OUTDIR/report.md" に記録する。
