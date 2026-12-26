#!/usr/bin/env python3
"""What the failing calls of a routine have in common, in a trace of
`MSLUG_TRACE=ADDR` (stderr of `verify-system`, with `MSLUG_CHECK_CYCLES=all`):
groups the mismatching ones by (original, port) and the ones that leave a
different RAM, and lists the addresses they go through and hardly any of the
good ones does.

    odd_paths.py TRACE ADDR [PERCENTAGE]

PERCENTAGE: how many of the good ones may go through at most (0). Column `x/y`
is the number of bad and good ones that go through the address.
"""
import collections
import sys

path, entry = sys.argv[1], sys.argv[2].upper().zfill(6)
most = float(sys.argv[3]) if len(sys.argv) > 3 else 0
calls, mark = [], None
last = None
for line in open(path, errors="replace"):
    if line.startswith("CYCLES "):
        mark = "cycles " + line[7:].strip()
    elif line.startswith("FAILS "):
        calls[-1][0] = "RAM"
        calls[-1].append(line)
    elif line.startswith("T "):
        # A new call starts at the entry, after another one already finished:
        # its `a` registers are not enough, but a routine does not call itself.
        if line[2:8] == entry:
            calls.append([mark or "", {}, []])
            mark = None
        if calls:
            calls[-1][1].setdefault(line[2:8], line.strip())
            calls[-1][2].append(line[2:8])
good = collections.Counter(pc for c in calls if not c[0] for pc in c[1])
n_good = sum(not c[0] for c in calls)
groups = collections.defaultdict(list)
for i, c in enumerate(calls):
    if c[0]:
        groups[c[0] if c[0] == "RAM" else "%+d" % (int(c[0].split()[2]) - int(c[0].split()[1]))].append((i, c))
print(f"{len(calls)} calls, {n_good} good")
for g, cs in groups.items():
    print(f"== {g}: {len(cs)} calls ({', '.join(str(i) for i, _ in cs[:8])}); {cs[0][1][0]}")
    for extra in cs[0][1][3:]:
        print("  ", extra.strip()[:300])
    here = collections.Counter(pc for _, c in cs for pc in c[1])
    # Stretches of consecutive addresses, with the registers at the entry.
    run = None
    for pc in sorted(set(here) | set(good)):
        k = here[pc]
        if k and good[pc] <= most * n_good / 100 and k * 2 >= len(cs):
            if run is None:
                run = [pc, pc, f"{k}/{good[pc]}", next(c[1][pc] for _, c in cs if pc in c[1])[8:]]
            run[1] = pc
        elif run:
            print(f"   {run[2]} {run[0]}-{run[1]}{run[3]}")
            run = None
    if run:
        print(f"   {run[2]} {run[0]}-{run[1]}{run[3]}")
