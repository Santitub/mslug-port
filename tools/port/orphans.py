#!/usr/bin/env python3
"""Looks for hidden paths to the HUERFANA (orphan) functions of the inventory.

Usage: python3 tools/port/orphans.py INVENTORY [prom.bin]
(INVENTORY: the output of tools/port/pending.py)

For each orphan (section HUERFANA) it looks in the whole program ROM for:
  - 32-bit absolute pointers to its address (or to any byte inside it, in case
    it is entered halfway);
  - PC-relative references (`d16(pc)` in lea/jsr/jmp/move, 8 and 16-bit
    `bsr`/`bra`/`bcc`) that fall in it;
  - word jump tables: after each `jmp`/`jsr d8(pc,Xn)` it reads up to 64 words
    from the base of the table and notes the targets.
It is an upper bound: data may look like instructions; each match has to be
looked at by hand with tools/port/annot.py.
"""
import struct
import sys

if len(sys.argv) < 2:
    sys.exit(__doc__)
INV = sys.argv[1]
ROM = sys.argv[2] if len(sys.argv) > 2 else "build/rom/prom.bin"

rom = open(ROM, "rb").read()


def cpu(off):
    return off if off < 0x100000 else off + 0x100000


# --- orphans of the inventory
orphans = []
section = None
for line in open(INV, encoding="utf-8"):
    if line.startswith("--- "):
        section = line.split()[1]
        continue
    if section == "HUERFANA" and line.startswith("| $"):
        cols = [c.strip() for c in line.strip().strip("|").split("|")]
        orphans.append((int(cols[0][1:], 16), int(cols[1]), cols[2]))
orphans.sort()
starts = [a for a, _, _ in orphans]


def owner(addr):
    """Orphan that contains `addr`, or None."""
    lo, hi = 0, len(orphans)
    while lo < hi:
        mid = (lo + hi) // 2
        if starts[mid] <= addr:
            lo = mid + 1
        else:
            hi = mid
    if lo == 0:
        return None
    a, n, name = orphans[lo - 1]
    return orphans[lo - 1] if a <= addr < a + max(n, 2) else None


hits = {a: [] for a, _, _ in orphans}

# --- punteros absolutos
for i in range(0, len(rom) - 3, 2):
    v = struct.unpack_from(">I", rom, i)[0]
    if v < 0x300000:
        o = owner(v)
        if o:
            hits[o[0]].append(f"pointer at ${cpu(i):06X} -> ${v:06X}")

# --- PC-relative references and jump tables (only in code areas: the whole
# file)
for i in range(0, len(rom) - 3, 2):
    op = struct.unpack_from(">H", rom, i)[0]
    pc = cpu(i)
    targets = []
    if (op & 0xF000) == 0x6000:  # bra/bsr/bcc
        d8 = op & 0xFF
        if d8 == 0:
            targets.append(pc + 2 + struct.unpack_from(">h", rom, i + 2)[0])
        elif d8 != 0xFF:
            targets.append(pc + 2 + struct.unpack("b", bytes([d8]))[0])
    elif (op & 0x3F) == 0x3A:  # Source EA d16(pc)
        targets.append(pc + 2 + struct.unpack_from(">h", rom, i + 2)[0])
    if op in (0x4EFB, 0x4EBB):  # jmp/jsr d8(pc,Xn): word table
        base = pc + 2 + struct.unpack("b", rom[i + 3:i + 4])[0]
        bo = base if base < 0x100000 else base - 0x100000
        for k in range(64):
            if bo + 2 * k + 2 > len(rom):
                break
            w = struct.unpack_from(">h", rom, bo + 2 * k)[0]
            t = base + w
            o = owner(t)
            if o:
                hits[o[0]].append(f"jump table at ${base:06X}[{k}] (from ${pc:06X})")
    for t in targets:
        o = owner(t)
        if o and not (o[0] <= pc < o[0] + o[1]):
            hits[o[0]].append(f"PC-relative at ${pc:06X} (op {op:04X}) -> ${t:06X}")

found = [(a, n, name) for a, n, name in orphans if hits[a]]
print(f"{len(orphans)} orphans; {len(found)} with some possible reference\n")
for a, n, name in found:
    print(f"${a:06X} {n:5d} {name}")
    for h in hits[a][:6]:
        print(f"    {h}")
    if len(hits[a]) > 6:
        print(f"    ... {len(hits[a]) - 6} more")
