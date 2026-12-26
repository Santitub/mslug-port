#!/bin/sh
# Prints the checksums that the FM must give (test `same_output_as_ymfm`),
# computed with the original ymfm.
#   tools/port/fm_check.sh DIR    DIR: `src` of https://github.com/aaronsgiles/ymfm
set -eu
here=$(dirname "$0")
out=build/fm_check
mkdir -p "$out"
c++ -std=c++17 -O2 -w -I "$1" -o "$out/fm_check" "$here/fm_check.cpp" "$1/ymfm_adpcm.cpp" "$1/ymfm_ssg.cpp"
"$out/fm_check"
