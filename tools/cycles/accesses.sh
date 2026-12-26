#!/usr/bin/env bash
# Hardware accesses off their cycle: recordings, memory card and test mode, in
# parallel. Fails if there is any, a cycle that does not match or a failure.
# Usage: tools/cycles/accesses.sh FOLDER [recording...]
# Without recordings, those of the `access` lines of records/battery.list.
set -u
cd "$(dirname "$0")/../.."
OUT=$1; shift
BIN=${BIN:-target/release/mslug}
[ $# -gt 0 ] || set -- $(awk '$1 == "access" { print $2 }' records/battery.list 2>/dev/null)
mkdir -p "$OUT"
export MSLUG_VBLANK=vivo MSLUG_CHECK_CYCLES_TOP=all MSLUG_CHECK_CYCLES=all
names=(); pids=()
run() { local n=$1; shift; "$BIN" "$@" > "$OUT/$n.txt" 2>&1 & pids+=($!); names+=("$n"); }
for g in "$@"; do run "$(basename "$g" .txt)" verify-system --replay "$g"; done
run tarjeta verify-card --cases 1200
run modotest verify-test --cases 12
bad=0
for i in "${!pids[@]}"; do
    f="$OUT/${names[$i]}.txt"
    wait "${pids[$i]}" || { bad=1; echo "${names[$i]}: ended with an error"; }
    grep -q '^cycles: ' "$f" || { bad=1; echo "${names[$i]}: no measurement"; }
    echo "${names[$i]}: $(grep '^hardware accesses' "$f"); $(grep '^cycles: ' "$f")"
    if grep -E '^  hw \$|calls wrong' "$f"; then bad=1; fi
done
exit $bad
