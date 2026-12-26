#!/bin/bash
# Checks that the "port only" executable plays the same as the normal one with
# `--only-manual`: replays each recording in both (without window) and compares
# a capture every 200 frames.
#   solo_compare.sh SOLO NORMAL FOLDER recording...
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
solo=$(realpath "$1") normal=$(realpath "$2")
mkdir -p "$3"; out=$(realpath "$3"); shift 3
export SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy
uno() {
    local rec; rec=$(realpath "$1"); local n; n=$(basename "$rec" .txt)
    local d=$out/$n; rm -rf "$d"; mkdir -p "$d"/{solo,normal}
    for q in solo normal; do
        # Copied configuration: the player's settings are not touched.
        mkdir -p "$d/$q/cfg"; cp ~/.config/mslug-sdl/{input,prefs}.cfg "$d/$q/cfg/" 2>/dev/null
        printf 'rom = %s\nbios = %s\n' "$root/internal/mslug.zip" "$root/internal/bios.zip" >> "$d/$q/cfg/prefs.cfg"
    done
    local shots; shots=$(seq -s, 200 200 120000)
    local common=(--mute --filter none --speed 40
        --exit-at-end --shot-at "$shots" --shots shots --replay "$rec")
    (cd "$d/solo" && "$solo" "${common[@]}" --input-config cfg/input.cfg > log.txt 2>&1) &
    (cd "$d/normal" && "$normal" "${common[@]}" --input-config cfg/input.cfg --only-manual > log.txt 2>&1) &
    wait
    local a b same=0 p
    a=$(find "$d/solo/shots" -type f | wc -l); b=$(find "$d/normal/shots" -type f | wc -l)
    for p in "$d"/solo/shots/shot*; do cmp -s "$p" "$d/normal/shots/$(basename "$p")" && same=$((same + 1)); done
    echo "$n: captures $a / $b, equal $same; $(grep -h 'PC \$\|panicked' "$d/solo/log.txt" | head -1)"
}
for r in "$@"; do uno "$r" & done
wait
