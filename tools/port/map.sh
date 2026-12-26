#!/bin/bash
# Says which Rust function of the bridge each address goes to (or "NOT PORTED").
# Usage: tools/port/map.sh 2783A 28D70 ... (hex without $ or 0x)
cd "$(dirname "$0")/../.."
for a in "$@"; do
    a=$(printf '%06X' "0x$a"); e="0x${a:0:2}_${a:2:4}"
    r=$(grep -o "entry: $e, original: \"[^\"]*\", rust: \"[^\"]*\"" crates/bridge/src/system.rs | head -1)
    [ -z "$r" ] && r=$(grep -o "entry: $e, original: \"[^\"]*\", rust: \"[^\"]*\"" crates/bridge/src/lib.rs | head -1)
    echo "$a  ${r:-NOT PORTED}"
done
