#!/bin/bash
# BIOS test mode and fault screen against the ROM: random batches in parallel
# (`mslug verify-test`), with failures, cycles, untested routines and how much
# code has been run.
#   tools/port/test_mode.sh [OUTPUT] [BATCHES] [CASES]
cd "$(dirname "$0")/../.." || exit 1
M=${MSLUG_BIN:-${MSLUG:-target/release/mslug}}
OUT=${1:-build/st/modotest}; N=${2:-20}; CASES=${3:-8}; FIRST=${4:-0}
mkdir -p "$OUT"
export MSLUG_CHECK_CYCLES=${MSLUG_CHECK_CYCLES:-all}
for ((s = FIRST; s < FIRST + N; s++)); do
    MSLUG_TEST_PCS="$OUT/pcs$s.txt" timeout 900 "$M" verify-test --cases "$CASES" --seed "$s" > "$OUT/r$s.txt" 2>&1 &
done
wait
for ((s = FIRST; s < FIRST + N; s++)); do grep -q '^total:' "$OUT/r$s.txt" || { echo "run $s does not finish:"; tail -3 "$OUT/r$s.txt"; }; done
echo "--- failures"; cat "$OUT"/r*.txt | grep -B1 "first failure" | cut -c1-330 | sort | uniq -c | sort -rn | awk '!v[$3 $4]++' | head -${SHOW:-40}
echo "--- totals"; cat "$OUT"/r*.txt | grep '^total:' | sort | uniq -c | head -8
echo "--- cycles"; cat "$OUT"/r*.txt | grep 'calls wrong' | awk '!v[$1]++' | head -${SHOW:-40}
echo "--- instructions reached: $(cat "$OUT"/pcs*.txt | sort -u | wc -l)"
