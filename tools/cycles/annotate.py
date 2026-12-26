#!/usr/bin/env python3
"""Lists an original routine with the cycles of each instruction.

Usage: python3 tools/cycles/annotate.py HEX_ADDRESS [N] [--blocks]
       python3 tools/cycles/annotate.py FROM TO --compact

Follows the routine from ADDRESS up to the first `rts`/`rte`/`jmp`/`bra` that
lies beyond every forward jump seen (or N instructions). The cycles come from
tools/cycles/m68k.py, which uses the same model as the emulator, so
they are the ones `Memory::spend` counts:

    8 [10]        8, or 10 if it jumps (Bcc)
    10 [12 14]    dbra: 10 if it loops, 14 when the counter ends (12: cond.)
    6 + 2 * cnt   depends on the data (shifts by register, mul, div)

With --blocks, after the listing, the sum of each stretch without jumps (it is
split at each jump and at each jump target, so what is outside a loop does not
slip into it). `+dato` = something depends on the data.

With --compact, one line per stretch of the whole range: the sum and the
instructions in a row (to read whole files at once). The final jump goes apart
after `|`: it is not in the sum if it is conditional. `*` = jump target;
`>` = entry registered in the bridge (it splits too). With `--split A,B...` it
also splits after each call to those routines (the ones that wait, after which
the port goes on in another function).

Needs build/rom/prom.bin and bios.bin (`mslug dump-roms`) and capstone
(`pip install capstone`) for the text of the instructions.
"""
import os
import re
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "tools", "cycles"))
import m68k as R  # noqa: E402

# `return` values that are exceptions (privilege, line A/F, division by zero,
# chk...), not normal paths.
EXCEPTIONS = {"34", "38", "40", "44"}


def load():
    d = os.path.join(ROOT, "build", "rom")
    prom = open(os.path.join(d, "prom.bin"), "rb").read()
    bios = open(os.path.join(d, "bios.bin"), "rb").read()
    return R.Mem(prom, bios), prom, bios


def text(md, prom, bios, a):
    if md is None:
        return ""
    if a >= 0xC00000:
        buf, off = bios, a & 0x1FFFF
    elif a >= 0x200000:
        buf, off = prom, 0x100000 + a - 0x200000
    else:
        buf, off = prom, a
    for i in md.disasm(buf[off:off + 12], a):
        return f"{i.mnemonic} {i.op_str}"
    return "?"


def cost(I):
    last = I.body[-1].strip()
    alt = []
    for line in I.body[:-1]:
        for v in re.findall(r"return ([^;]+);", line):
            v = v.strip()
            if v not in EXCEPTIONS and v != last and v not in alt:
                alt.append(v)
    return last + (" [" + " ".join(alt) + "]" if alt else "")


def blocks(rows, targets):
    """Sums each stretch: from a jump target or from after a jump to the jump."""
    print("\nstretches:")
    acc, start, data = 0, None, False
    for k, (a, mn, c, ends) in enumerate(rows):
        if start is None:
            acc, start, data = 0, a, False
        base = c.split(" [")[0]
        if ends and "[" in c:
            tail = f" + {mn} {c}"
        else:
            tail = ""
            if base.isdigit():
                acc += int(base)
            else:
                data = True
                tail = f" + {base}"
        last = k + 1 == len(rows)
        if ends or tail or last or rows[k + 1][0] in targets:
            mark = "*" if start in targets else " "
            print(f"{mark}{start:06X}-{a:06X}  {acc}{tail}{'  (+data)' if data else ''}")
            start = None


def port_entries():
    """Addresses registered in the bridge: each one starts a Rust function,
    so they split the stretches too (mark `>`)."""
    out = set()
    for f in ("system.rs", "lib.rs"):
        src = open(os.path.join(ROOT, "crates", "bridge", "src", f)).read()
        out.update(int(x.replace("_", ""), 16) for x in re.findall(r"entry: 0x([0-9A-Fa-f_]+)", src))
    return out


def compact(lo, hi, waits=()):
    """One line per stretch of [lo, hi); `waits`: calls that split it."""
    entries = port_entries()
    import capstone
    md = capstone.Cs(capstone.CS_ARCH_M68K, capstone.CS_MODE_BIG_ENDIAN | capstone.CS_MODE_M68K_000)
    mem, prom, bios = load()
    rows, targets, a = [], set(), lo
    while a < hi:
        t = text(md, prom, bios, a)
        try:
            I = R.translate(mem, a)
        except R.Unsupported:
            rows.append((a, "??", "0", True))
            a += 2
            continue
        mn = t.split(" ")[0]
        jump = mn.startswith("db") or (
            mn.startswith("b") and not mn.startswith(("bsr", "btst", "bset", "bclr", "bchg")))
        if jump:
            targets.update(I.targets)
        waits_here = mn.startswith(("jsr", "bsr")) and any(f"${w:x}" in t for w in waits)
        rows.append((a, t, cost(I), jump or waits_here or mn in ("rts", "rte", "jmp")))
        a = I.next
    acc, start, ins = 0, None, []
    for k, (a, t, c, ends) in enumerate(rows):
        if start is None:
            acc, start, ins = 0, a, []
        t = re.sub(r"\.[wbl]\b(?= )", lambda m: m.group(0) if not t.startswith(("b", "lea", "movea")) else "", t)
        t = t.replace("(a6)", "").replace(", ", ",").replace(" ", "_", 1).replace(" ", "")
        cond = "[" in c or not c.isdigit()
        if cond:
            ins.append(f"| {t}" if c == "8 [10]" else f"| {t} <{c}>")
        else:
            acc += int(c)
            ins.append(t)
        if ends or k + 1 == len(rows) or rows[k + 1][0] in targets | entries:
            mark = ">" if start in entries else "*" if start in targets else " "
            print(f"{mark}{start:06X} {acc}: {' '.join(ins)}")
            start = None


def main():
    if "--compact" in sys.argv:
        sys.argv.remove("--compact")
        waits = []
        if "--split" in sys.argv:
            i = sys.argv.index("--split")
            waits = [int(x, 16) for x in sys.argv[i + 1].split(",")]
            del sys.argv[i:i + 2]
        return compact(*(int(x.lstrip("$").replace("_", ""), 16) for x in sys.argv[1:3]), waits)
    want_blocks = "--blocks" in sys.argv
    if want_blocks:
        sys.argv.remove("--blocks")
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    rows, targets = [], set()
    addr = int(sys.argv[1].lstrip("$").replace("_", ""), 16)
    limit = int(sys.argv[2]) if len(sys.argv) > 2 else 400
    mem, prom, bios = load()
    try:
        import capstone
        md = capstone.Cs(capstone.CS_ARCH_M68K, capstone.CS_MODE_BIG_ENDIAN | capstone.CS_MODE_M68K_000)
    except ImportError:
        md = None
    a, far = addr, addr
    for _ in range(limit):
        try:
            I = R.translate(mem, a)
        except R.Unsupported as e:
            print(f"{a:06X}  (not code: {e})")
            break
        t = text(md, prom, bios, a)
        mn = t.split(" ")[0]
        is_branch = mn.startswith("db") or (
            mn.startswith("b") and not mn.startswith(("bsr", "btst", "bset", "bclr", "bchg")))
        if is_branch:
            targets.update(I.targets)
            for tg in I.targets:
                if a < tg < a + 0x1000:
                    far = max(far, tg)
        print(f"{a:06X}  {t:40s} {cost(I)}")
        rows.append((a, mn, cost(I), is_branch or mn in ("rts", "rte", "jmp")))
        a = I.next
        ends = mn in ("rts", "rte", "jmp") or mn.startswith("bra")
        if ends and a > far:
            break
    if want_blocks:
        blocks(rows, targets)


if __name__ == "__main__":
    main()
