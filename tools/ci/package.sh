#!/bin/bash
# Leaves in dist/ the package of a build for PC: executable, licences and README.
# As a folder on Windows and as a .tar.gz elsewhere (the artifacts are zips, which
# lose the execution permission).
#   tools/ci/package.sh NAME FOLDER_OF_THE_EXECUTABLE
set -eu
cd "$(dirname "$0")/../.."
dir=dist/metal-slug-$1
exe=$2/mslug-sdl
[ ! -f "$exe.exe" ] || exe=$exe.exe
mkdir -p "$dir/licenses"
cp "$exe" README.md README_ES.md THIRD_PARTY.md LICENSE-MIT LICENSE-APACHE "$dir/"
cp licenses/* crates/mslug-sdl/assets/OFL-*.txt "$dir/licenses/"
if [ "$exe" = "$2/mslug-sdl" ]; then
    tar -C dist -czf "$dir.tar.gz" "$(basename "$dir")"
    rm -r "$dir"
fi
