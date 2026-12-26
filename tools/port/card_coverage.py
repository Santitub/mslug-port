#!/usr/bin/env python3
"""Code of the BIOS card that `card.sh` has not run.

Usage: card_coverage.py FOLDER (the one tools/port/card.sh leaves).
"""
import glob, re, struct, sys
from capstone import Cs, CS_ARCH_M68K, CS_MODE_M68K_000

BASE = 0xC00000
BIOS = open('build/rom/bios.bin', 'rb').read()
LO, HI = 0xC12346, 0xC13E74
md = Cs(CS_ARCH_M68K, CS_MODE_M68K_000)


def long(a):
    return struct.unpack('>I', BIOS[a - BASE:a - BASE + 4])[0]


def reach(queue):
    """Reachable instructions inside the card's code."""
    seen = {}
    while queue:
        a = queue.pop()
        while a not in seen and LO <= a < HI:
            i = next(md.disasm(BIOS[a - BASE:a - BASE + 10], a, 1), None)
            if i is None:
                break
            seen[a] = i
            m = i.mnemonic
            t = re.match(r'^(?:d\d, )?\$([0-9a-f]+)', i.op_str)
            if m[:3] in ('jmp', 'bra'):
                if not t:
                    break
                a = int(t[1], 16)
                continue
            if t and (m[:3] in ('jsr', 'bsr') or m.startswith('db') or re.match(r'b(eq|ne|cc|cs|hi|ls|ge|lt|gt|le|mi|pl|vc|vs|hs|lo)', m)):
                queue.append(int(t[1], 16))
            if m[:3] in ('rts', 'rte'):
                break
            a += i.size
    return seen


code = reach([long(0xC1236C + 4 * k) for k in range(8)] + [long(0xC12418 + 4 * k) for k in range(5)]
             + [LO, 0xC123DC, 0xC1238C, 0xC1242C])
run = {int(x, 16) for f in glob.glob(sys.argv[1] + '/*.pcs') for x in open(f)}
missing = [a for a in sorted(code) if a not in run]
print(f'{len(code)} instructions, {len(missing)} not reached')
start = end = None
for a in missing + [None]:
    if start is not None and a != end:
        print(f'  ${start:06X}-${end:06X}')
        start = None
    if a is not None:
        start = a if start is None else start
        end = a + code[a].size
