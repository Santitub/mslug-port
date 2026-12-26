#!/bin/bash
# Builds the "port only" executable (without the 68000 interpreter; see
# crates/mslug-sdl/src/solo.rs) and leaves it in
# ejecutables/linux/mslug-port, or where the first argument says.
set -eu
cd "$(dirname "$0")/../.."
out=${1:-ejecutables/linux/mslug-port}
CARGO_TARGET_DIR=build/tsolo cargo build --release -p mslug-sdl --no-default-features
mkdir -p "$(dirname "$out")"
cp build/tsolo/release/mslug-sdl "$out"
echo "done: $out"
