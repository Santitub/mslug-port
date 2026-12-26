#!/usr/bin/env python3
"""Disassembles a stretch of the 68000 program with the names of the
decompilation (for routines the .s left as data or thunks in C).

Usage (from the repo root, after `mslug dump-roms`):
  python3 tools/portcheck/romdis.py FROM TO output.dis

Needs `capstone` (pip install capstone).
"""
import sys
import capstone

names = {}
for l in open('tools/symbols/names.tsv'):
    if l[0] != '#':
        a, _, n, _ = l.split('\t')
        a = int(a, 16)
        names[a if a < 0x100000 else a + 0x100000] = n
rom = open('build/rom/prom.bin', 'rb').read()


def off(a):
    # Banks $200000+ are in the file from $100000.
    return a if a < 0x100000 else a - 0x100000


md = capstone.Cs(capstone.CS_ARCH_M68K, capstone.CS_MODE_M68K_000)
a, end = int(sys.argv[1], 16), int(sys.argv[2], 16)
with open(sys.argv[3], 'w') as out:
    while a < end:
        if a in names:
            out.write(f"\n; ---- {names[a]}\n")
        code = rom[off(a):off(a) + 12]
        ins = next(md.disasm(code, a), None)
        if ins is None:
            out.write(f"{a:06X}: dc.w ${code[0]:02x}{code[1]:02x}\n")
            a += 2
            continue
        out.write(f"{a:06X}: {ins.mnemonic} {ins.op_str}\n")
        a += ins.size
