#!/bin/sh
# Extract named top-level blocks from an AE plugin source file without
# modification (verbatim, including original blank-line formatting).
#
# Each block starts at the first line matching an ERE marker and ends at the
# first line where brace depth returns to zero. Markers must avoid unescaped
# parentheses (use "[(]" to match a literal open paren in ERE).
#
# Usage: extract.sh <src.cpp> <dst.inc> <marker1> [marker2 ...]
set -eu

src=$1
dst=$2
shift 2

: >"$dst"

for marker in "$@"; do
    awk -v m="$marker" '
        BEGIN { printing = 0; depth = 0; seen_brace = 0 }
        !printing && $0 ~ m { printing = 1 }
        printing {
            print
            line = $0
            o = gsub(/{/, "", line)
            c = gsub(/}/, "", line)
            depth += o - c
            if (o + c > 0) { seen_brace = 1 }
            if (seen_brace && depth <= 0) { exit }
        }
    ' "$src" >>"$dst"
    # Blank separator between extracted blocks.
    echo >>"$dst"
done
