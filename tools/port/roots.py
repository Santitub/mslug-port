#!/usr/bin/env python3
"""Roots of the SIN_PORTAR functions of the inventory.

Usage: python3 tools/port/roots.py DECOMP

A SIN_PORTAR one is only called by unported code. This goes up through its
callers (and the function that falls into it) to the roots: unported functions
nobody calls (HUERFANA) or a data table points at (DATOS). It groups the
SIN_PORTAR ones by root to know which part of the game reaches them (or whether
they are dead code). Reuses the analysis of `pending.py`.
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
decomp = sys.argv[1]
src = open(os.path.join(HERE, 'pending.py')).read()
src = src.split('cats = [')[0]
sys.argv = ['pending.py', decomp, os.devnull]
g = {'__file__': os.path.join(HERE, 'pending.py'), '__name__': 'pendientes'}
exec(compile(src, 'pending.py', 'exec'), g)
rows, refs, by_name, prev_of = g['rows'], g['refs'], g['by_name'], g['prev_of']

cat = {f.name: c for f, c, *_ in rows}
callers = {}
for f, c, *_ in rows:
    # The Rust code already runs what is covered: it is not the way in.
    cs = {x for x in refs.get(f.addr, set()) if x in cat and cat[x] != 'CUBIERTA'}
    if f.name in prev_of and prev_of[f.name] in cat and cat[prev_of[f.name]] != 'CUBIERTA':
        cs.add(prev_of[f.name])
    callers[f.name] = cs


def roots(name):
    out, seen, stack = set(), set(), [name]
    while stack:
        n = stack.pop()
        if n in seen:
            continue
        seen.add(n)
        ups = callers.get(n, set())
        if cat[n] in ('DATOS', 'HUERFANA') or not ups:
            out.add(n)
        stack.extend(ups)
    return out


groups = {}
for f, c, *_ in rows:
    if c != 'SIN_PORTAR':
        continue
    for r in roots(f.name):
        groups.setdefault(r, []).append(f)
for r, fs in sorted(groups.items(), key=lambda kv: -sum(f.size for f in kv[1])):
    rf = by_name[r]
    print(f'{cat[r]:9s} ${rf.addr:06X} {r:45s} {len(fs):3d} funciones {sum(f.size for f in fs):6d} bytes')
