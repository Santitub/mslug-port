#!/bin/bash
# BIOS memory card against the ROM: 20 batches of `verify-card` in parallel (~1
# min) and which code of the original has not been run. Usage:
# tools/port/card.sh FOLDER [COMMANDS] (MSLUG_BIN = executable)
cd "$(dirname "$0")/../.." || exit 1
D=${1:?results folder missing}; N=${2:-2500}; M=${MSLUG_BIN:-target/release/mslug}
export MSLUG_CHECK_CYCLES=all; mkdir -p "$D"; bad=0
for s in {0..19}; do
    MSLUG_CARD_PCS=$D/$s.pcs timeout 280 "$M" verify-card --cases "$N" --seed "$s" > "$D/$s.txt" 2>&1 &
done
wait
for s in {0..19}; do
    grep -q "^total.* 0 failures" "$D/$s.txt" && grep -q ", 0 do not match" "$D/$s.txt" && continue
    bad=1; echo "== run $s"; grep -B1 "first failure" "$D/$s.txt" | cut -c1-300; tail -n2 "$D/$s.txt"
done
awk '/^total/{n+=$2} /faults of/{f+=$NF} END{print n" calls; faults of the original: "f+0}' "$D"/*.txt
python3 tools/port/card_coverage.py "$D"
exit $bad
