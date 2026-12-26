#!/usr/bin/env python3
"""Disassembles a stretch of the P-ROM telling which Rust function each jump
goes to.

Usage (from the repo root, after `mslug dump-roms`):
  python3 tools/port/annot.py FROM TO   # hex without $

- `=> rust` next to each `jsr`/`jmp`/`bsr`/`lea` to a ported routine, and
  `!! name` if it is not ported yet.
- At the end, the bridge adapter of each routine called (which registers it
  reads and what it leaves).
- The original names come from tools/symbols/names.tsv.
"""
import bisect
import os
import re
import sys
import capstone

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
rom = open(os.path.join(root, 'build/rom/prom.bin'), 'rb').read()
ports = {}
for f in ('system.rs', 'lib.rs'):
    for l in open(os.path.join(root, 'crates/bridge/src', f), encoding='utf-8'):
        e = re.search(r'entry: 0x([0-9A-F_]+), original: "([^"]*)", rust: "([^"]*)"(?:, run: (.*?) \},?\s*$)?', l)
        if e:
            ports[int(e[1].replace('_', ''), 16)] = (e[2], e[3].removeprefix('system::'), e[4] or '')
names = sorted((int(a, 16), int(s), n) for a, s, n, _ in
               (l.rstrip('\n').split('\t') for l in open(os.path.join(root, 'tools/symbols/names.tsv')) if l[0] != '#'))
starts = [n[0] for n in names]


def name(x):
    i = bisect.bisect_right(starts, x) - 1
    if i >= 0 and x < names[i][0] + names[i][1]:
        d = x - names[i][0]
        return names[i][2] + (f'+${d:X}' if d else '')
    return ''


off = lambda a: a if a < 0x100000 else a - 0x100000
md = capstone.Cs(capstone.CS_ARCH_M68K, capstone.CS_MODE_M68K_000)
a, end = int(sys.argv[1], 16), int(sys.argv[2], 16)
code, targets, used = [], set(), {}
while a < end:
    i = next(md.disasm(rom[off(a):off(a) + 12], a), None)
    if i is None:
        code.append((a, 'dc.w', f'${rom[off(a)]:02x}{rom[off(a) + 1]:02x}', None))
        a += 2
        continue
    t = None
    if re.match(r'(jsr|jmp|lea|pea|b|db)', i.mnemonic) and not re.match(r'b(set|clr|tst|chg)', i.mnemonic):
        h = re.findall(r'\$([0-9a-f]+)(?:\.l|\(pc\)|$)', i.op_str.split(', a')[0].split(', ')[-1])
        t = int(h[0], 16) if h else None
        if t:
            targets.add(t)
    code.append((a, i.mnemonic, i.op_str, t))
    a += i.size
for a, m, o, t in code:
    n = name(a)
    if a in ports:
        print(f'\n{ports[a][0]}:   [already ported: {ports[a][1]}]')
    elif n and '+' not in n:
        print(f'\n{n}:')
    note = ''
    if t in ports:
        note = f'  => {ports[t][1]}'
        if ports[t][2] and not int(sys.argv[1], 16) <= t < end:
            used[t] = ports[t]
    elif t and t < 0x100000 and not int(sys.argv[1], 16) <= t < end:
        note = f'  !! {name(t)}'
    print(f'{"L" if a in targets else " "}{a:06X} {m:7} {o}{note}')
print('\n--- adapters ---')
for t in sorted(used):
    print(f'{t:06X} {used[t][1]}: {used[t][2]}')
