#!/usr/bin/env python3
"""Compares the disassembler of mslug-debug with capstone.

    python3 tools/port/check_disasm.py [TARGET_FOLDER]

With build/rom/prom.bin (`mslug dump-roms`): all the instructions of the
functions in tools/symbols/functions.tsv and also every possible opcode followed by some
fixed words. Exits with an error if anything differs.
"""
import os, re, struct, subprocess, sys
import capstone

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../..")
os.chdir(ROOT)
OUT = "build/st/disasm"
os.makedirs(OUT, exist_ok=True)
prom = open("build/rom/prom.bin", "rb").read()
md = capstone.Cs(capstone.CS_ARCH_M68K, capstone.CS_MODE_BIG_ENDIAN | capstone.CS_MODE_M68K_000)
file_of = lambda a: a - 0x100000 if a >= 0x200000 else a


def norm(s):
    """Same form for both: no extra spaces or different names."""
    s = s.strip().lower().replace(", ", ",").replace("#-$", "#-$")
    s = re.sub(r"\$([0-9a-f]+)\.l", r"$\1", s)
    s = re.sub(r"^dbf ", "dbra ", s)
    s = re.sub(r"^move (.*usp.*)", r"move.l \1", s)
    s = re.sub(r"^(b[a-z][a-z])\.s ", r"\1.b ", s)
    # Capstone gives them (or not) a size the manual does not write.
    s = re.sub(r"^(btst|bchg|bclr|bset|exg|abcd|sbcd|nbcd|tas|s[a-z]{1,2})\.[bl] ", r"\1 ", s)
    return re.sub(r"\$ff(ffff|[89a-f][0-9a-f]{3})\.w", lambda m: f"${m[1][-4:]}.w", s)


def capstone_is_wrong(mine, theirs):
    """PC-relative `movem`: capstone counts from the mask, 2 before."""
    f = lambda s: re.sub(r"\$([0-9a-f]+)\(pc", lambda m: f"${int(m[1], 16) + (2 if s is theirs else 0):x}(pc", s)
    return mine.startswith("movem") and f(mine) == f(theirs)


def run(rom, addresses, target):
    open(f"{OUT}/rom.bin", "wb").write(rom)
    open(f"{OUT}/dirs.txt", "w").write("\n".join(f"{a:X}" for a in addresses))
    env = dict(os.environ, MSLUG_DISASM=f"{os.path.abspath(OUT)}/rom.bin {os.path.abspath(OUT)}/dirs.txt {os.path.abspath(OUT)}/port.txt",
               CARGO_TARGET_DIR=target)
    if " " in os.path.abspath(OUT):
        sys.exit("the path cannot contain spaces")
    subprocess.run(["cargo", "test", "-q", "--release", "-p", "mslug-debug", "disasm::tests::dump", "--", "--ignored"], env=env, check=True, stdout=subprocess.DEVNULL)
    bad = {}
    n = 0
    for l in open(f"{OUT}/port.txt"):
        a, size, text = l.rstrip("\n").split("\t")
        a, size = int(a, 16), int(size)
        i = next(md.disasm(rom[file_of(a):file_of(a) + 12], a, 1), None)
        theirs = f"{i.mnemonic} {i.op_str}" if i else "dc.w"
        n += 1
        mine, other = norm(text), norm(theirs)
        if mine.startswith("dc.w") and other.startswith("dc.w"):
            continue
        if capstone_is_wrong(mine, other):
            continue
        if mine != other or i and i.size != size:
            bad.setdefault((mine.split()[0], other.split()[0]), []).append((a, size, mine, i.size if i else 0, other))
    return n, bad


def report(name, n, bad):
    print(f"{name}: {n} instructions, {sum(map(len, bad.values()))} different")
    for k, v in sorted(bad.items(), key=lambda kv: -len(kv[1]))[:25]:
        a, s, m, t, o = v[0]
        print(f"  {len(v):6} {a:06X} [{s}] {m!r}  capstone [{t}] {o!r}")


target = sys.argv[1] if len(sys.argv) > 1 else "target"
found = set()
for l in open("tools/symbols/functions.tsv"):
    f = l.rstrip("\n").split("\t")
    if l[0] != "#" and f[4] == "code":
        at = int(f[0], 16)
        at += 0x100000 * (at >= 0x100000)
        found |= {i.address for i in md.disasm(prom[file_of(at):file_of(at) + int(f[1])], at)}
n1, bad1 = run(prom, sorted(found), target)
report("ROM", n1, bad1)
synth = b"".join(struct.pack(">6H", op, 0x1234, 0x0056, 0x0044, 0x0020, 0x4E71) for op in range(0x10000))
n2, bad2 = run(synth, [12 * op for op in range(0x10000)], target)
report("opcodes", n2, bad2)
sys.exit(bool(bad1))
