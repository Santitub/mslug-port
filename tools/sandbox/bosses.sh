#!/bin/bash
# Parade of bosses: each template alone and with time for all its phases
# (`verify-system --parade N --actors K`), compared with the ROM in RAM and
# cycles.
#
#   tools/sandbox/bosses.sh FOLDER SEED...
#
# Variables: MSLUG_BIN (binary), FRAMES (15000), EVERY (1500), LIST (lines "name
# mission templates [ADDR=VALUE,...]"; the mission starts at 0).
set -u
OUT=$1; shift
BIN=${MSLUG_BIN:-target/release/mslug}
FRAMES=${FRAMES:-15000}; EVERY=${EVERY:-1500}
LIST=${LIST:-"m2_boss 1 132 106F50=0A,106F51=00
m5_boss 4 111 106F50=10@900,106F51=04@900
m5_boss_c 4 111 106F50=0E@900,106F51=C8@900
m5_boss_b 4 112,113
final 5 114
final_alt 5 115,116
m5_tank 4 118
m5_missile 4 119,117
squad_carrier 4 117
flying 4 120
flying_b 5 120,121
allen 3 328
carrier 5 129,130
carrier_b 5 131,137
gunship 2 75,133,134
grunt 3 159,165,166,193
varias 2 321,322,323,324,325,326
tank 0 50,53,268
"}
mkdir -p "$OUT"
export BIN OUT FRAMES EVERY
while read -r name mission kinds hold; do
  [ -z "$name" ] && continue
  for s in "$@"; do echo "$name $mission $kinds $s ${hold:--}"; done
done <<<"$LIST" | xargs -P "$(($(nproc) - 2))" -L 1 bash -c '
  f=$OUT/$0-$3; h=1004C7=13; [ "$4" = - ] || h=$h,$4
  MSLUG_CHECK_CYCLES=all MSLUG_CYCLES_OUT=$f.ciclos timeout 580 "$BIN" verify-system --mission "$1" \
    --hold "$h" --fuzz "$3" --parade "$EVERY" --actors "$2" --frames "$FRAMES" >"$f.txt" 2>&1'
grep -L ", 0 failures" "$OUT"/*.txt
exit 0
