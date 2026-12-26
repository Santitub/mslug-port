#!/bin/bash
# Plays a recording with mslug-sdl (without window or sound) leaving the given
# routines out of the port and takes a capture on a frame, to find by bisection
# which group of routines changes a game (compare the md5 with that of a
# reference run).
#
# Usage (from the repo root):
#   tools/portcheck/sdl-bisect.sh LABEL FRAME "Name1,Name2,..." [recording] [more mslug-sdl options]
# The names are substrings of the bridge's `original` field (MSLUG_MANUAL_SKIP).
# To see whether it is down to timing and not logic, first export
# MSLUG_MANUAL_EXACT_CYCLES with the ranges of the batch. Output: LABEL md5 (the
# captures stay in build/bisect/LABEL/).
set -e
tag=$1; frame=$2; skip=$3; rec=${4:?recording missing}; shift 4 2>/dev/null || shift $#
out=build/bisect/$tag
rm -rf "$out"; mkdir -p "$out/cfg/mslug-sdl"
printf 'rom = %s\nbios = %s\n' "$PWD/internal/mslug.zip" "$PWD/internal/bios.zip" > "$out/cfg/mslug-sdl/prefs.cfg"
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy XDG_CONFIG_HOME="$PWD/$out/cfg" MSLUG_MANUAL_SKIP="$skip" \
  ./target/release/mslug-sdl --only-manual --keep-going --replay "$rec" \
  --speed 20 --frames $((frame + 100)) --shot-at "$frame" --shots "$out" "$@" > "$out/log.txt" 2>&1
printf '%s %s\n' "$tag" "$(md5sum "$out"/shot-*.png | cut -c1-12)"
