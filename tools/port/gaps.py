#!/usr/bin/env python3
"""Routines the Rust code jumps to that are not ported.

Usage: python3 tools/port/gaps.py

Looks in `crates/game/src` for the uses of constants of `layout.rs` as a
routine: `set_handler(.., X)`, `T::HANDLER, X` (writing the handler),
`tasks::spawn*(m, X, ..)`, `m.call(X)` and `call_original(X, ..)`. If the value
(or one of the values of an array or tuple) is not an entry of
`SYSTEM_PORTS`/`PORTS`, the task or the call ends in the ROM.

It also lists the arrays of routines (`[u32; N]` whose name ends in
`_HANDLERS`, `RUN`, `_TASKS`...) to check them by hand: only the single values
in those calls are looked at here.
"""
import glob
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
layout = open(os.path.join(ROOT, 'crates/game/src/layout.rs')).read()
bridge = ''.join(open(os.path.join(ROOT, f)).read() for f in ('crates/bridge/src/system.rs', 'crates/bridge/src/lib.rs'))
entries = {int(m.group(1).replace('_', ''), 16) for m in re.finditer(r'entry: 0x([0-9A-Fa-f_]+)', bridge)}

# Constants per module (`pub mod x { ... pub const N: T = value; }`), nested one
# level at most.
consts = {}
mod = None
depth = 0
for line in layout.splitlines():
    m = re.match(r'^pub mod (\w+)', line)
    if m and depth == 0:
        mod = m.group(1)
    depth += line.count('{') - line.count('}')
    if depth == 0:
        mod = None
    c = re.match(r'\s*pub const (\w+):[^=]*=\s*(.*?);\s*$', line)
    if c and mod:
        consts[(mod, c.group(1))] = c.group(2)


def values(mod, name, seen=()):
    expr = consts.get((mod, name))
    if expr is None:
        return []
    out = []
    for m in re.finditer(r'0x([0-9A-Fa-f_]+)', expr):
        out.append(int(m.group(1).replace('_', ''), 16))
    for m in re.finditer(r'super::(\w+)::(\w+)', expr):
        if (m.group(1), m.group(2)) not in seen:
            out += values(m.group(1), m.group(2), seen + ((mod, name),))
    return out


USES = [
    re.compile(r'set_handler\(m, [^,]+, (\w+)::(\w+)\)'),
    re.compile(r'T::HANDLER, (\w+)::(\w+)\)'),
    re.compile(r'tasks::spawn(?:_last|_first)?\(m, (\w+)::(\w+),'),
    re.compile(r'm\.call\((\w+)::(\w+)\)'),
    re.compile(r'call_original\((\w+)::(\w+),'),
]

found = {}
for path in sorted(glob.glob(os.path.join(ROOT, 'crates/game/src/**/*.rs'), recursive=True)):
    text = open(path).read()
    alias = {}
    for u in re.finditer(r'use crate::layout::\{([^}]*)\}', text):
        for part in u.group(1).split(','):
            part = part.strip()
            m = re.match(r'(\w+)(?:\s+as\s+(\w+))?', part)
            if m:
                alias[m.group(2) or m.group(1)] = m.group(1)
    for i, line in enumerate(text.splitlines(), 1):
        for rx in USES:
            for m in rx.finditer(line):
                a, name = m.group(1), m.group(2)
                mod = alias.get(a)
                if mod is None:
                    continue
                for v in values(mod, name):
                    # Only program ROM addresses that look like code.
                    if 0x400 <= v < 0x10_0000 or 0x20_0000 <= v < 0x30_0000:
                        if v not in entries:
                            found.setdefault(v, []).append(f'{os.path.relpath(path, ROOT)}:{i} {a}::{name}')

for v in sorted(found):
    print(f'${v:06X}')
    for w in sorted(set(found[v]))[:4]:
        print(f'    {w}')
print(f'{len(found)} routines without an entry in the bridge')
