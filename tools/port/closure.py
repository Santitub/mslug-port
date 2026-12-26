#!/usr/bin/env python3
"""Unported code a routine reaches (closure of its calls).

Usage:
  python3 tools/port/closure.py DECOMP ADDR [ADDR...]

For each address (hex) it lists the functions of the decompilation without an
entry in the bridge that it reaches: those it names (jsr/bsr/lea/jumps) and the
next one if the routine falls into it, recursively, stopping at what is already
ported. Useful to measure a block before porting it. Reuses the analysis of
`pending.py`.
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
decomp, roots = sys.argv[1], [int(a.replace('_', '').lstrip('$'), 16) for a in sys.argv[2:]]
src = open(os.path.join(HERE, 'pending.py')).read()
src = src.split('# --- pointers in the data areas of the ROM')[0]
sys.argv = ['pending.py', decomp]
g = {'__file__': os.path.join(HERE, 'pending.py'), '__name__': 'pendientes'}
exec(compile(src, 'pending.py', 'exec'), g)
funcs, refs, ported, last_ins, containing = g['funcs'], g['refs'], g['ported'], g['last_ins'], g['containing']

fwd = {}
for t, names in refs.items():
    for n in names:
        fwd.setdefault(n, set()).add(t)
idx = {f.name: i for i, f in enumerate(funcs)}
END = re.compile(r'^(rts|rte|jmp|bra(\.[bsw])?)\b')

seen = {}
def visit(addr, depth):
    f = containing(addr)
    if f is None or f.kind == 'data' or f.addr in ported or f.name in seen:
        return
    seen[f.name] = (f, depth)
    for t in fwd.get(f.name, ()):
        if t not in ported:
            visit(t, depth + 1)
    if not END.match(last_ins.get(f.name, 'rts')):
        i = idx[f.name] + 1
        if i < len(funcs):
            visit(funcs[i].addr, depth + 1)

for r in roots:
    visit(r, 0)
tot = 0
for f, d in sorted(seen.values(), key=lambda x: x[0].addr):
    tot += f.size
    print(f'${f.addr:06X} {f.size:5d}  {f.name:45s} {f.file}')
print(f'{len(seen)} funciones, {tot} bytes')
