#!/usr/bin/env python3
"""Entries of SYSTEM_PORTS whose time is not counted, looking only at the code.

Follows the calls between functions of `crates/game/src/system` from each
adapter of the bridge: if nothing reached calls `m.spend` (or a helper of
`cycles`), the routine spends the fixed amount. It knows nothing about paths: a
routine that only counts on one branch does not show here (`MSLUG_CHECK_CYCLES`
sees that).

Usage: uncounted.py [--mod name[,name]]
"""
import glob
import os
import re
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
COUNTS = re.compile(r'\bspend(_\w+)?\(|\b(cycles::)?(branch|taken|when)\(')


def functions():
    """(module, name) -> body."""
    out = {}
    sources = glob.glob(os.path.join(ROOT, 'crates/game/src/**/*.rs'), recursive=True)
    for f in sources:
        mod = os.path.basename(f)[:-3]
        s = re.sub(r'\n#\[cfg\(test\)\]\nmod \w+ \{.*?\n\}\n', '\n', open(f).read(), flags=re.S)
        for m in re.finditer(r'^(?:pub(?:\([^)]*\))? )?fn (\w+)', s, re.M):
            end = s.find('\n}\n', m.start())
            out[(mod, m[1])] = s[m.start():end if end >= 0 else len(s)]
    return out


def main():
    fns = functions()
    memo = {}

    def counts(k, stack=()):
        if k in memo:
            return memo[k]
        if k in stack or k not in fns:
            return False
        b = fns[k]
        body = b[b.index('{') + 1:]
        ok = bool(COUNTS.search(body))
        for mod, fn in re.findall(r'\b(?:(\w+)::)?(\w+)\(', body):
            if ok:
                break
            ok = counts((mod or k[0], fn), stack + (k,))
        memo[k] = ok
        return ok

    src = open(os.path.join(ROOT, 'crates/bridge/src/system.rs')).read()
    aux = {m[1]: src[m.start():src.find('\n}\n', m.start())] for m in re.finditer(r'^fn (\w+)', src, re.M)}
    mods = None
    if '--mod' in sys.argv:
        mods = sys.argv[sys.argv.index('--mod') + 1].split(',')
    ents = list(re.finditer(r'SystemPort \{\s*entry: 0x(\w+),\s*original: "([^"]*)",\s*rust: "([^"]*)"', src))
    n = 0
    for i, e in enumerate(ents):
        end = ents[i + 1].start() if i + 1 < len(ents) else e.end() + 2000
        run = src[e.end():end]
        # The helper adapters of the bridge, also those that call others.
        seen, queue = set(), re.findall(r'\b(\w+)\b', run)
        while queue:
            a = queue.pop()
            if a in aux and a not in seen:
                seen.add(a)
                queue += re.findall(r'\b(\w+)\b', aux[a])
        text = run + ''.join(aux[a] for a in seen)
        ok = bool(COUNTS.search(text))
        for mod, fn in re.findall(r'\b(?=(\w+)::(\w+))', text):
            ok = ok or counts((mod, fn))
        mod = e[3].replace('system::', '').split('::')[0]
        if not ok and (mods is None or mod in mods):
            n += 1
            print('%s %-44s %s' % (e[1].replace('_', ''), e[2][:44], e[3]))
    print('%d of %d entries uncounted' % (n, len(ents)))


main()
