#!/bin/bash
# Parade of enemies and objects: games of missions 2 to 6 in which a new actor
# appears next to the player every few frames, compared with the ROM (RAM and
# cycles). Exercises routines the games do not reach.
#
#   tools/sandbox/parade.sh FOLDER SEEDS...
#
# EVERY=30 (frames between spawns), FRAMES=4500, THREADS=cores, MSLUG_BIN=path of
# the binary.
set -u
cd "$(dirname "$0")/../.."
[ $# -ge 2 ] || { echo "usage: $0 FOLDER SEEDS..." >&2; exit 2; }
OUT=$1; shift
mkdir -p "$OUT"; rm -f "$OUT"/m[1-5]-*.txt "$OUT"/m[1-5]-*.ciclos
cp "${MSLUG_BIN:-target/release/mslug}" "$OUT/mslug"
export OUT EVERY="${EVERY:-30}" FRAMES="${FRAMES:-4500}"
for z in "$@"; do for n in 1 2 3 4 5; do echo "$n $z"; done; done |
    xargs -P "${THREADS:-$(nproc)}" -L 1 bash -c '
        MSLUG_CHECK_CYCLES=all MSLUG_CYCLES_OUT="$OUT/m$0-$1.ciclos" timeout 900 \
            "$OUT/mslug" verify-system --mission "$0" --hold 1004C7=13 --fuzz "$1" \
            --parade "$EVERY" --frames "$FRAMES" > "$OUT/m$0-$1.txt" 2>&1'
bad=0
for f in "$OUT"/m[1-5]-*.txt; do
    tail -1 "$f" | grep -q ', 0 failures ' && continue
    bad=1
    echo "$(basename "$f" .txt): $(tail -1 "$f")"
    grep -B1 'first failure' "$f" | cut -c1-250
done
python3 tools/cycles/exact.py check "$OUT" || bad=1
exit $bad
