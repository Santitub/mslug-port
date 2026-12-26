#!/usr/bin/env python3
"""BIOS routines reachable from some addresses.

Usage: bios_reach.py ADDR [ADDR...]   (hexadecimal, e.g. C17AE6 C15AAC)

Follows jumps and calls in `build/rom/bios.bin` and says, per routine, how
many instructions it has and whether its entry is already in
`crates/bridge/src/system.rs`. Computed jumps are shown apart: they have to be
looked at by hand and their targets given as starting addresses.
"""
import re
import sys
from capstone import CS_ARCH_M68K, CS_MODE_M68K_000, Cs

BASE = 0xC00000
rom = open("build/rom/bios.bin", "rb").read()
bridge = open("crates/bridge/src/system.rs").read()
ported = {int(a.replace("_", ""), 16) for a in re.findall(r"entry: 0x([0-9A-F_]+)", bridge)}
md = Cs(CS_ARCH_M68K, CS_MODE_M68K_000)


def ins(a):
    if not BASE <= a < BASE + len(rom):
        return None
    return next(md.disasm(rom[a - BASE:a - BASE + 10], a), None)


def walk(entry):
    seen, calls, odd, queue = {}, set(), [], [entry]
    while queue:
        a = queue.pop()
        while a not in seen:
            i = ins(a)
            if i is None:
                odd.append((a, "unreadable"))
                break
            seen[a] = i
            m = i.mnemonic.split(".")[0]
            t = re.search(r"\$([0-9a-f]+)(?:\.[lw])?(?:\(pc\))?$", i.op_str)
            t = int(t.group(1), 16) if t else None
            calc = "(" in i.op_str and "(pc)" not in i.op_str or ", d" in i.op_str or ", a" in i.op_str
            if m in ("rts", "rte", "rtr", "illegal", "stop"):
                break
            if m in ("jsr", "bsr"):
                (odd.append((a, i.op_str)) if calc or t is None else calls.add(t))
            elif m in ("jmp", "bra"):
                (odd.append((a, i.op_str)) if calc or t is None else queue.append(t))
                break
            elif re.match(r"(b(?!tst|set|clr|chg)|db)", m) and t is not None:
                queue.append(t)
            a += i.size
    return seen, calls, odd


done, queue, total, new = {}, [int(a, 16) for a in sys.argv[1:]], set(), set()
while queue:
    e = queue.pop(0)
    if e in done:
        continue
    seen, calls, odd = walk(e)
    done[e] = (seen, calls, odd)
    if e in ported:
        continue
    new |= set(seen)
    queue += sorted(calls)
for e, (seen, calls, odd) in sorted(done.items()):
    print(f"${e:06X} {'OK' if e in ported else '  '} {len(seen):4} instr.  calls {' '.join(f'{c:06X}' for c in sorted(calls)) if e not in ported else ''}")
    if e not in ported:
        for a, o in odd:
            print(f"         computed at ${a:06X}: {o}")
print(f"not ported: {sum(e not in ported for e in done)} routines, {len(new)} instructions")
