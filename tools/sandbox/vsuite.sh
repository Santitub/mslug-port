#!/bin/bash
# Standard battery of verify-system in parallel (the one in the README) with a
# frozen copy of the binary. Usage: tools/sandbox/vsuite.sh [output] Result:
# <output>/<mode>.txt and a summary with the last line of each.
#
# Also:
# - the recordings of records/battery.list, if it exists (local, one per line:
#   KIND PATH). `scene`: single scenes of the selector (MSLUG_BOOT=soundtest);
#   `scene-abroad`: the same with the other region (MSLUG_POKE=10FD83=00);
#   `pace`: see below; `access`: for tools/cycles/accesses.sh;
# - missions 2 to 6 from their start (--mission, --hold);
# - the end of the game (--script);
# - `compare` (port against original from the same machine) with coin: frame
#   pace and RAM divergences (<output>/cmp_*.txt), and with the `pace` recordings,
#   without resynchronising: a different pace is a
#   failure;
# - the count of long routines (more than one CPU frame) of each game;
# - the timing of each routine against the original: fails if one of
#   tools/cycles/exact.txt no longer matches
set -u
cd "$(dirname "$0")/../.."
OUT=${1:-build/vsuite}
mkdir -p "$OUT"; rm -f "$OUT"/*.ciclos
B="$OUT/mslug"; cp "${MSLUG_BIN:-target/release/mslug}" "$B"
run() { local n=$1; shift; MSLUG_CHECK_VIDEO=1 MSLUG_CHECK_SOUND=1 MSLUG_CHECK_CYCLES=all MSLUG_CYCLES_OUT="$OUT/$n.ciclos" timeout 3600 "$B" verify-system "$@" > "$OUT/$n.txt" 2>&1; }
# Last line of a game, without the sound and video tallies.
last() { grep -Ev '^(sound|video): [0-9]' "$1" | tail -1; }
cmp() { local n=$1; shift; timeout 3600 "$B" compare "$@" > "$OUT/cmp_$n.txt" 2>&1; }
run coin        --frames 6000 &
run coin0       --coin 0 --frames 6000 &
run handsoff    --hands-off --frames 4000 &
for z in 1 2 3 5; do run fuzz$z --fuzz $z --frames 6000 & done
run long        --frames 16000 &
run coin200     --coin 200 --frames 16000 &
run fuzz21      --fuzz 21 --frames 16000 &
# Missions 2 to 6 (indices 1 to 5 of the menu), with the player invulnerable.
for n in 1 2 3 4 5; do for z in 1 2; do
    run "mision$n-$z" --mission $n --hold 1004C7=13 --fuzz $z --frames 9000 &
done; done
# The same ones with a new enemy or object every 30 frames (see parade.sh).
for n in 1 2 3 4 5; do
    run "desfile$n" --mission $n --hold 1004C7=13 --fuzz 11 --parade 30 --frames 4500 &
done
# The end of the game (with one and two players, and the other region) and scene
# C with "PEACE FOREVER", launched directly from their list.
TWO=10E3B8=01,10E3B9=01,10E3BA=07,10E3BB=0C,10E3BC=2F,10E3BD=00
run final1 --script D52 --hold 10E3B8=01,10E3B9=00 --frames 6000 &
run final2 --script D52 --hold "$TWO,106E94=09,106E95=08,106E9E=05" --frames 6000 &
MSLUG_POKE=10FD83=00 run final3 --script D52 --hold "$TWO" --frames 6000 &
MSLUG_POKE=106ED0=06 run final4 --script E52 --frames 6000 &
# The results screen of the first mission.
run resultados --script C96 --frames 6000 &
# The results with prisoners and with the Slug kept by each player (`$100580` is
# its task; `$001602`, an `rts`).
run premios --script C96 --hold 106F4C=00,106F4D=05,106F4E=00,106F4F=03,10E3B8=01,10E3B9=01 --frames 3000 &
SLUG=100580=00,100581=00,100582=16,100583=02,10E3B8=01,10E3B9=01
run conslug1 --script C96 --hold "$SLUG,100605=00" --frames 3000 &
run conslug2 --script C96 --hold "$SLUG,100605=01" --frames 3000 &
# Scene B whole, up to the end of the mission.
run escenab --script D5E --frames 14000 &
# The four stretches of the autopilot (and the 4th with the camera fixed).
for n in 1 2 3 4; do run "piloto$n" --hold 10E39C=0$n@600,1004C7=13 --fuzz $n --frames 2400 & done
run piloto4fin --hold 10E39C=04@600,106F5F=01@600,1004C7=13 --frames 2400 &
# Props of the scenes (templates 188 to 191).
run atrezo --mission 1 --hold 1004C7=13 --fuzz 1 --parade 60 --actors 188,189,190,191 --frames 3000 &
# The collision map view of the debug mode: the low nibble (3) and the high one
# (7) of each cell, and the cursor.
for z in 3 7; do
    MSLUG_POKE=100001=03 run "mapacol$z" --mission $((z % 5 + 1)) --hold 1004C7=13 --fuzz $z --frames 3000 &
done
# The memory card: save (formatting it, it is empty) and, with the same card,
# load when starting another game.
rm -f "$OUT/tarjeta.bin"
{ run tarjeta1 --replay tools/sandbox/card.txt --card "$OUT/tarjeta.bin" --script E5A --frames 3000
  run tarjeta2 --replay tools/sandbox/card.txt --card "$OUT/tarjeta.bin"; } &
# With an enemy right next to it, the Slug's cannon fires no shell (the flag of
# the demo's Slug is forced).
MSLUG_POKE=100616=04,100617=04 run bocajarro --coin 0 --frames 6000 &
cmp coin  --frames 6000 --max-reports 0 &
cmp coin0 --coin 0 --frames 6000 --max-reports 0 &
# The local recordings. Those of pace, without bringing the two sides together
# again: with the vblank on time the port has to keep the original's pace to the
# end.
if [ -f records/battery.list ]; then
    while read -r kind r; do
        case $kind in scene | scene-abroad | pace) ;; *) continue ;; esac
        [ -f "$r" ] || { echo "missing: $r"; continue; }
        n=$(basename "$r" .txt)
        case $kind in
            scene) MSLUG_BOOT=soundtest run "$n" --replay "$r" & ;;
            scene-abroad) MSLUG_BOOT=soundtest MSLUG_POKE=10FD83=00 run "$n" --replay "$r" & ;;
            pace) MSLUG_VBLANK=vivo cmp "vivo_$n" --replay "$r" --no-resync --max-reports 0 & ;;
        esac
    done < records/battery.list
fi
wait
for f in "$OUT"/*.txt; do
    n=$(basename "$f" .txt)
    case $n in
        cmp_*) printf '%-14s %s; %s\n' "$n" "$(grep -E '^  (same pace|windows of)' "$f" | head -1 | sed 's/^ *//')" "$(grep -E '^  hardware time' "$f" | sed 's/^ *//')" ;;
        *) printf '%-14s %s\n' "$n" "$(last "$f")" ;;
    esac
done
bad=0
for f in "$OUT"/*.txt; do
    case $(basename "$f") in cmp_*) continue ;; esac
    last "$f" | grep -q ', 0 failures ' || bad=1
done
for f in "$OUT"/cmp_*.txt; do
    grep -q '^  same pace' "$f" || { echo "different pace: $f"; bad=1; }
done
python3 tools/cycles/exact.py check "$OUT" || bad=1
echo "long routines (maximum over all games):"
grep -h '^  long  ' "$OUT"/*.txt | sort -k5,5nr | awk '!v[$2]++' | head -10
exit $bad
