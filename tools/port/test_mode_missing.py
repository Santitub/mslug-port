#!/usr/bin/env python3
"""Instructions of the test mode and the fault screen no batch has run.

    tools/port/test_mode_missing.py [OUTPUT of test_mode.sh]
"""
import glob, re, subprocess, sys, os
os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../.."))
out = sys.argv[1] if len(sys.argv) > 1 else "build/st/modotest"
seen = {int(l, 16) for f in glob.glob(out + "/pcs*.txt") for l in open(f)}
starts = "C10B7A C11CC0 C11E04 C15AAC C17AE6 C10D66".split()
from capstone import Cs, CS_ARCH_M68K, CS_MODE_M68K_000
rom = open("build/rom/bios.bin", "rb").read()
md = Cs(CS_ARCH_M68K, CS_MODE_M68K_000)
# The code is followed from what has been run: what hangs from it and has not.
queue, known, miss = sorted(seen), set(seen), {}
while queue:
    a = queue.pop()
    i = next(md.disasm(rom[a - 0xC00000:a - 0xC00000 + 10], a), None)
    if not i: continue
    nxt = [] if i.mnemonic.split(".")[0] in ("bra", "jmp", "rts", "rte") else [a + i.size]
    m = re.search(r"\$([0-9a-f]{6})", i.op_str)
    if m and i.mnemonic[0] in "bdj" and i.mnemonic[:3] not in ("btst", "bch", "bse", "bcl", "div") and "d0.w" not in i.op_str:
        nxt.append(int(m[1], 16))
    for n in nxt:
        if n in known or not (0xC10B7A <= n < 0xC10BD6 or 0xC11CC0 <= n < 0xC11D3A or 0xC11E04 <= n < 0xC12000 or 0xC15A7C <= n < 0xC16900 or 0xC17AE6 <= n < 0xC1A328): continue
        known.add(n); queue.append(n)
        j = next(md.disasm(rom[n - 0xC00000:n - 0xC00000 + 10], n), None)
        miss[n] = f"{j.mnemonic} {j.op_str}" if j else "?"
print(f"reached {len(seen)}, not reached {len(miss)}")
for a in sorted(miss): print(f"  {a:06X} {miss[a]}")
