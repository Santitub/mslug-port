#!/usr/bin/env bash
# Routines no game reaches: calls them on their own and compares them with the
# ROM (state and cycles). See "Single routines" in docs/CONTRIBUTING.md. Usage:
# tools/cycles/singles.sh FOLDER [check|update] [seed...]
set -u
cd "$(dirname "$0")/../.."
OUT=$1; what=${2:-check}; shift; [ $# -gt 0 ] && shift
BIN=${BIN:-target/release/mslug}
mkdir -p "$OUT"
[ $# -gt 0 ] || set -- 1
files=()
# pass_run NAME OPTIONS...
pass_run() {
    local n=$1; shift
    "$BIN" direct "$@" --out "$OUT/$n.ciclos" > "$OUT/$n.txt" 2> "$OUT/$n.err" || { tail -3 "$OUT/$n.err"; exit 1; }
    files+=("$OUT/$n.txt")
}
for s in "$@"; do
    pass_run "singles$s" --known tools/cycles/exact.txt --tries 60 --seed "$s"
done
# More attempts for those that have not had a valid state.
for s in 2 3; do
    left=$(python3 tools/cycles/singles.py missing "${files[@]}")
    [ -z "$left" ] && break
    pass_run "retry$s" $left --tries 300 --seed "$s"
done
python3 tools/cycles/singles.py "$what" "${files[@]}"
