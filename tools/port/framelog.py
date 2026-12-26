#!/usr/bin/env python3
"""Analyses a MSLUG_FRAMELOG of mslug-sdl (real pace).

Usage: framelog.py file [from to]
Columns: frame counter µs_start µs_emulating queued_samples.
"""
import sys
rows = [list(map(int, l.split())) for l in open(sys.argv[1]) if l.strip()]
a = int(sys.argv[2]) if len(sys.argv) > 2 else 0
b = int(sys.argv[3]) if len(sys.argv) > 3 else 10**9
rows = [r for r in rows if a <= r[0] <= b]
if len(rows) < 2:
    sys.exit("no frames in the range")
dt = [(rows[i][2] - rows[i-1][2]) / 1000 for i in range(1, len(rows))]
emu = sorted(r[3] / 1000 for r in rows)
q = [r[4] for r in rows]
secs = (rows[-1][2] - rows[0][2]) / 1e6
nfr = rows[-1][0] - rows[0][0]
print(f"frames {rows[0][0]}..{rows[-1][0]}: {secs:.2f} real s for {nfr} frames "
      f"({nfr/secs:.2f} fps; exact pace: {nfr/59.185606:.2f} s)")
print(f"  refresh: mean {sum(dt)/len(dt):.2f} ms, max {max(dt):.2f} ms, "
      f">20 ms: {sum(d > 20 for d in dt)}, >33 ms: {sum(d > 33 for d in dt)}")
print(f"  emulation per refresh: median {emu[len(emu)//2]:.2f} ms, p99 {emu[int(len(emu)*.99)]:.2f} ms, max {emu[-1]:.2f} ms")
print(f"  audio queue: min {min(q)} max {max(q)} empty on {sum(x < 200 for x in q)} refreshes")
