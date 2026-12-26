#!/usr/bin/env bash
# Pace of a network game between two processes of this PC: frames per second and
# frames that take more than 25 ms on each side, once playing.
#
#   tools/port/net_pace.sh SDL_BINARY [FRAMES]
#
# It comes out worse with the PC busy: always compare two binaries in a row.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
bin=$(realpath "$1")
frames=${2:-2000}
dir="$root/build/net_pace"
mkdir -p "$dir"
export SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy
lado() {
    local n=$1
    shift
    mkdir -p "$dir/cfg-$n/mslug-sdl"
    printf 'rom = %s\nbios = %s\n' "$root/internal/mslug.zip" "$root/internal/bios.zip" >"$dir/cfg-$n/mslug-sdl/prefs.cfg"
    (cd "$dir" && MSLUG_FRAMELOG="$dir/$n.txt" XDG_CONFIG_HOME="$dir/cfg-$n" timeout 90 "$bin" \
        --only-manual --keep-going --frames "$frames" "$@" >"$dir/$n.log" 2>&1) || true
}
lado anfitrion --net-host --net-pick marco &
sleep 1.5
lado invitado --net-join 127.0.0.1 --net-pick tarma &
wait
python3 - "$dir" <<'P'
import sys
for n in ("anfitrion", "invitado"):
    t, last = [], None
    for l in open(f"{sys.argv[1]}/{n}.txt"):
        x = l.split()
        f = int(x[0])
        if f != last and f > 700:
            t.append(int(x[2]))
        last = f
    d = [(b - a) / 1000 for a, b in zip(t, t[1:])]
    print(f"{n}: {1000 * len(d) / sum(d):.1f} fps, {sum(x > 25 for x in d)} of {len(d)} frames longer than 25 ms, max {max(d):.0f} ms")
P
