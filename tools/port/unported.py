#!/usr/bin/env python3
"""Functions of the decompilation still without an entry in the bridge, by
prefix.

Usage: python3 tools/port/unported.py PREFIX [PREFIX...]
Output: address, size, name and .s/.c file.
"""
import os
import re
import sys

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
src = ''.join(open(os.path.join(root, 'crates/bridge/src', f)).read() for f in ('system.rs', 'lib.rs'))
ported = {int(x.replace('_', ''), 16) for x in re.findall(r'entry: 0x([0-9A-F_]+)', src)}
for l in open(os.path.join(root, 'tools/symbols/names.tsv')):
    if l[0] == '#':
        continue
    a, sz, n, f = l.rstrip('\n').split('\t')
    a = int(a, 16)
    a += 0x100000 if a >= 0x100000 else 0
    if n.startswith(tuple(sys.argv[1:])) and a not in ported:
        print(f"{a:06X} {sz:>5} {n} {f}")
