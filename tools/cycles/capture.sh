#!/usr/bin/env bash
# Captures timing cases of some routines while playing a recording and checks
# them (see "Exact timing" in docs/CONTRIBUTING.md).
#
# Usage: tools/cycles/capture.sh RECORDING ROUTINES [FRAMES]
#   ROUTINES: hex addresses or ranges, or parts of the original name,
#             separated by commas (e.g. 50F7E-50FD0,Task_Finish).
# Variables: CASES (folder, build/cycles), SAMPLES (cases per routine, 6),
#            MSLUG_BIN (binary; by default, target/release/mslug).
set -euo pipefail
cd "$(dirname "$0")/../.."
bin=${MSLUG_BIN:-./target/release/mslug}
replay=$1
entries=$2
frames=${3:-}
cases=${CASES:-build/cycles}
args=(play --only-manual --keep-going --replay "$replay")
[ -n "$frames" ] && args+=(--frames "$frames")
MSLUG_CYCLES_CAPTURE="$cases" MSLUG_CYCLES_ENTRIES="$entries" MSLUG_CYCLES_SAMPLES="${SAMPLES:-6}" \
    "$bin" "${args[@]}" > "$cases.log" 2>&1 || true
IFS=',' read -ra list <<< "$entries"
"$bin" cycles --cases "$cases" "${list[@]}"
