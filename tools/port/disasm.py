#!/usr/bin/env python3
"""Disassembles a stretch of the P-ROM (no names, one instruction per line).

Usage (from the repo root, after `mslug dump-roms`):
  python3 tools/port/disasm.py FROM TO        # hex without $, e.g. 60706 60740

Banks $200000+ are in the file from $100000. Needs capstone. For a listing with
the names of the decompilation: tools/portcheck/romdis.py.
"""
import os
import sys
import capstone

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
rom = open(os.path.join(root, 'build/rom/prom.bin'), 'rb').read()
off = lambda a: a if a < 0x100000 else a - 0x100000
md = capstone.Cs(capstone.CS_ARCH_M68K, capstone.CS_MODE_M68K_000)
a, end = int(sys.argv[1], 16), int(sys.argv[2], 16)
while a < end:
    c = rom[off(a):off(a) + 12]
    i = next(md.disasm(c, a), None)
    if i is None:
        print(f"{a:06X}  dc.w     ${c[0]:02x}{c[1]:02x}")
        a += 2
        continue
    print(f"{a:06X}  {i.mnemonic:8} {i.op_str}")
    a += i.size
