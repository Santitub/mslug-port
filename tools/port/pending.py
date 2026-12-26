#!/usr/bin/env python3
"""Inventory of what is left to port, from the decompilation.

Usage:
  python3 tools/port/pending.py DECOMP [OUTPUT.txt]

  DECOMP: a checkout of the decompilation (asm/**/*.s and
  src/thunks/*.c are read). The decrypted ROM is read from
  build/rom/prom.bin (`mslug dump-roms`).

It crosses three sources:
  - the code functions of the decompilation (tools/symbols/functions.tsv),
  - the entries registered in the bridge (crates/bridge/src/{system,lib}.rs),
  - the references: the symbols and addresses the asm names (code and data
    tables) and the 32-bit pointers in the data areas of the ROM.

Each function without an entry in the bridge is classified like this:
  DATOS      a data table points at it (task handler, template, command of an
             animation script...): the game can reach it without going through
             ported code. Really pending.
  SIN_PORTAR only called by code that is not ported either: it is ported with
             its caller.
  CUBIERTA   only called by ported code: its logic is inside the Rust function
             of its caller (no need to register it).
  REVISADA   it looked like DATOS, but checked by hand there is nothing left to
             port (the reason is in `REVIEWED`).
  CAIDA      nobody names it, but the previous function falls into it (it does
             not end in rts/rte/jmp/bra): it is the tail of another routine.
  HUERFANA   nobody names it or falls into it (dead code or reached by a
             computed jump).

It also lists the internal entries (addresses halfway through a function, on an
instruction boundary) pointed at from data and not registered, like those of
the template table or the $08 commands of the scripts.
"""
import collections
import glob
import os
import re
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
DECOMP = sys.argv[1]
OUT = sys.argv[2] if len(sys.argv) > 2 else None


def cpu(off):
    """Offset in the P-ROM -> CPU address."""
    return off if off < 0x10_0000 else off + 0x10_0000


# --- functions of the decompilation ------------------------------------------
Func = collections.namedtuple('Func', 'addr size name file kind')
funcs = []
for line in open(os.path.join(ROOT, 'tools/symbols/functions.tsv')):
    if line.startswith('#'):
        continue
    a, sz, n, f, k = line.rstrip('\n').split('\t')
    funcs.append(Func(cpu(int(a, 16)), int(sz), n, f, k))
funcs.sort()
by_name = {f.name: f for f in funcs}
starts = [f.addr for f in funcs]
code = [f for f in funcs if f.kind in ('code', 'mixed')]
code_start = {f.addr: f for f in code}
all_start = {f.addr: f for f in funcs}


def containing(addr):
    import bisect
    i = bisect.bisect_right(starts, addr) - 1
    if i >= 0 and funcs[i].addr <= addr < funcs[i].addr + funcs[i].size:
        return funcs[i]
    return None


# --- entries of the bridge
# -----------------------------------------------------
src = ''.join(open(os.path.join(ROOT, 'crates/bridge/src', f)).read() for f in ('system.rs', 'lib.rs'))
ported = {int(x.replace('_', ''), 16) for x in re.findall(r'entry: 0x([0-9A-Fa-f_]+)', src)}
# Macros of lib.rs (`evt!(0x..., ...)`, `pad!(0x..., ...)`).
ported |= {int(x.replace('_', ''), 16) for x in re.findall(r'\b(?:evt|pad)!\(\s*0x([0-9A-Fa-f_]+)', src)}


def layout_const(mod, name, idx):
    """Value of `mslug_game::layout::mod::name[idx]` (or without index)."""
    text = open(os.path.join(ROOT, 'crates/game/src/layout.rs')).read()
    m = re.search(r'pub mod %s \{' % re.escape(mod), text)
    if not m:
        return None
    c = re.search(r'pub const %s\s*:[^=]*=\s*([^;]*);' % re.escape(name), text[m.end():], re.S)
    if not c:
        return None
    vals = [int(x.replace('_', ''), 16) for x in re.findall(r'0x([0-9A-Fa-f_]+)', c.group(1))]
    if idx is None:
        return vals[0] if vals else None
    return vals[int(idx)] if int(idx) < len(vals) else None


for mod, name, idx in re.findall(r'entry: mslug_game::layout::(\w+)::(\w+)(?:\[(\d+)\])?', src):
    v = layout_const(mod, name, idx or None)
    if v is not None:
        ported.add(v)

# --- asm: instruction boundaries, references and last instruction ------------
boundaries = collections.defaultdict(set)   # function -> instruction offsets
last_ins = {}                                 # function -> last instruction
refs = collections.defaultdict(set)           # target address -> functions that name it
ident = re.compile(r'[A-Za-z_][A-Za-z0-9_$]*')
number = re.compile(r'\b0x([0-9a-fA-F]+)(?:\.[lw])?\b')
label_sfx = re.compile(r'__L([0-9a-fA-F]{6})$')
ABS_CTX = re.compile(r'^\s*(jsr|jmp|lea|pea|movea?\.l\s+#|\.dc\.l|\.long|cmpi?\.l\s+#)')


def target_of(tok):
    if tok in by_name:
        return by_name[tok].addr
    m = label_sfx.search(tok)
    if m and tok.split('__L')[0] in by_name:
        return int(m.group(1), 16)
    return None


for path in glob.glob(os.path.join(DECOMP, 'asm', '**', '*.s'), recursive=True):
    cur = None
    for raw in open(path, errors='replace'):
        if raw.lstrip().startswith('.section'):
            m = re.search(r'\.text\.([A-Za-z0-9_$]+)', raw)
            cur = by_name.get(m.group(1)) if m else None
            continue
        if cur is None:
            continue
        body, _, comment = raw.partition('|')
        body = body.strip()
        if not body or body.endswith(':') or body.startswith('.global') or body.startswith('.align'):
            continue
        m = re.match(r'\s*\+([0-9a-fA-F]+)', comment)
        if m and cur.kind != 'data':
            boundaries[cur.name].add(int(m.group(1), 16))
            last_ins[cur.name] = body
        for tok in ident.findall(body):
            t = target_of(tok)
            if t is not None and t != cur.addr:
                refs[t].add(cur.name)
        if ABS_CTX.match(body):
            for h in number.findall(body):
                v = int(h, 16)
                if v >= 0x400 and v in all_start and v != cur.addr:
                    refs[v].add(cur.name)

for path in glob.glob(os.path.join(DECOMP, 'src', 'thunks', '*.c')):
    text = open(path, errors='replace').read()
    mine = 'thunks/' + os.path.basename(path)
    # The definitions of the file itself are not references.
    defined = set(re.findall(r'^\s*(?:void|int|u\w*|static\s+\w+)\s+([A-Za-z_]\w*)\s*\(', text, re.M))
    # Each thunk lives in its section `.text.<name>`: its references belong to
    # that function (as in the asm). What is left outside a known section is
    # noted for the file, without knowing who calls.
    cur = None
    for line in text.splitlines():
        m = re.search(r'section\("\.text\.([A-Za-z0-9_$]+)"\)', line)
        if m:
            cur = m.group(1) if m.group(1) in by_name else None
            continue
        if line.lstrip().startswith(('/*', '*')):
            continue
        for tok in set(ident.findall(line)):
            t = target_of(tok)
            if t is None or tok in defined or tok == cur:
                continue
            if cur is not None:
                if t != by_name[cur].addr:
                    refs[t].add(cur)
            elif by_name.get(tok, Func(0, 0, '', '', '')).file != mine:
                refs[t].add('thunk:' + os.path.basename(path))

# --- pointers in the data areas of the ROM --------------------------------
rom = open(os.path.join(ROOT, 'build/rom/prom.bin'), 'rb').read()
def is_entry(v):
    return v in ported or (v in code_start)


def corroborated(o):
    """A long that matches a code address may be any piece of data
    (coordinates, sprites). It is accepted if command $0800 of an animation
    script ("call a routine") precedes it or if next to it there is another
    pointer to the start of a function or to a registered entry (tables of
    handlers, templates, commands)."""
    if o >= 2 and rom[o - 2:o] == b'\x08\x00':
        return True
    for d in (-8, -6, -4, 4, 6, 8):
        q = o + d
        if 0 <= q <= len(rom) - 4:
            v = int.from_bytes(rom[q:q + 4], 'big')
            if v >= 0x400 and is_entry(v):
                return True
    return False


data_ptr = collections.defaultdict(list)      # target -> [(pointer, block)]
pure_table = set()                            # blocks that are only pointers to code
for f in funcs:
    if f.kind != 'data':
        continue
    off = f.addr if f.addr < 0x10_0000 else f.addr - 0x10_0000
    hits = []
    for o in range(off + (off & 1), off + f.size - 3, 2):
        v = int.from_bytes(rom[o:o + 4], 'big')
        if 0x400 <= v < 0x30_0000 and v & 1 == 0:
            c = containing(v)
            if c and c.kind != 'data':
                hits.append((o, v))
    for o, v in hits:
        if corroborated(o):
            data_ptr[v].append((cpu(o), f.name))
    longs = f.size // 4
    aligned = sum(1 for o, _ in hits if (o - off) % 4 == 0)
    if f.size % 4 == 0 and longs and aligned >= max(1, int(longs * 0.9)):
        pure_table.add(f.name)


def is_boundary(addr):
    c = containing(addr)
    return c is not None and (addr - c.addr) in boundaries.get(c.name, ())


ENDS = re.compile(r'^(rts|rte|rtr|jmp|bra(\.[swb])?)\b')

# --- classification ----------------------------------------------------------
# "Covered" propagates: what only ported or covered functions call (or what one
# of them falls into) is not run from the ROM either.
covered = {f.name for f in code if f.addr in ported}
prev_of = {}
for a, b in zip(code, code[1:]):
    if a.addr + a.size == b.addr and a.name in last_ins and not ENDS.match(last_ins[a.name]):
        prev_of[b.name] = a.name


# Addresses the Rust code uses as constants: it reads a table named in layout.rs
# and jumps to what it contains (templates, handlers).
layout = open(os.path.join(ROOT, 'crates/game/src/layout.rs')).read()
rust_consts = {int(x.replace('_', ''), 16) for x in re.findall(r'0x([0-9A-Fa-f_]{4,})', layout)}


# False DATOS, looked at one by one: values that happen to match an address, or
# targets of tables the Rust code dispatches with a `match`.
REVIEWED = {
    0x00_0408: 'coincidence (coordinates at $097070)',
    0x00_0506: 'coincidence (number tables); it is the end of tasks::spawn',
    0x02_FFFC: 'coincidence (limits at $2E9A0E); it is the end of tasks::has_children',
    0x06_0E44: 'rts of the crate table: obstacle::crate_broken includes it',
    0x07_0B80: 'C = 0 of the movement table: m5_boss::steer includes it',
    0x07_9950: 'scales at $2DF4AA: dead code',
    0x07_9952: 'scales at $2DF4AA: dead code',
    0x07_9956: 'scales at $2DF4AA: dead code',
}
# Jump tables the Rust code only reads as data (their targets are in a `match`).
INLINED_TABLES = [(0x02_8CF0, 0x02_8D70, 'script command: anim::step includes it')]


def reviewed(f, ptrs):
    if f.addr in REVIEWED:
        return REVIEWED[f.addr]
    if f.file.startswith('data/scene_scripts'):
        return 'data: scene script read by script'
    for a, b, why in INLINED_TABLES:
        if ptrs and all(a <= p < b for p in ptrs):
            return why
    return None


def table_consumed(block):
    """Jump table read only by ported or covered code: the Rust function
    already dispatches its targets (e.g. the commands of the interpreter)."""
    b = by_name[block]
    if any(b.addr <= c < b.addr + b.size for c in rust_consts):
        return False
    users = refs.get(b.addr, set())
    return block in pure_table and users and all(u in covered for u in users)


def split(f):
    callers = refs.get(f.addr, set())
    # Data blocks are judged by the corroborated pointers of the ROM, not by the
    # symbols the disassembler put in them.
    blocks = {b for _, b in data_ptr.get(f.addr, [])}
    data_callers = {c for c in callers if c in by_name and by_name[c].kind == 'data' and c in blocks}
    cc = {c for c in callers if not (c in by_name and by_name[c].kind == 'data')}
    ptrs = []
    for loc, block in data_ptr.get(f.addr, []):
        if table_consumed(block):
            cc = cc | {block}
        else:
            ptrs.append(loc)
    data_callers = {c for c in data_callers if not table_consumed(c)}
    return cc, data_callers, ptrs


changed = True
while changed:
    changed = False
    for f in code:
        if f.name in covered:
            continue
        cc, dc, ptrs = split(f)
        if ptrs or dc:
            if reviewed(f, ptrs):
                covered.add(f.name)
                changed = True
            continue
        if cc and all(c in covered or by_name[c].kind == 'data' for c in cc if not c.startswith('thunk:')) \
                and not any(c.startswith('thunk:') for c in cc):
            covered.add(f.name)
            changed = True
        elif not cc and prev_of.get(f.name) in covered:
            covered.add(f.name)
            changed = True

rows = []
for f in code:
    if f.addr in ported:
        continue
    cc, dc, ptrs = split(f)
    if ptrs or dc:
        cat = 'REVISADA' if reviewed(f, ptrs) else 'DATOS'
    elif f.name in covered:
        cat = 'CUBIERTA' if cc else 'CAIDA'
    elif cc:
        cat = 'SIN_PORTAR'
    else:
        cat = 'CAIDA' if f.name in prev_of else 'HUERFANA'
    who = sorted(cc)[:3]
    where = ['$%06X' % p for p in ptrs[:3]] + sorted(dc)[:2]
    rows.append((f, cat, who, where, len(cc), len(ptrs) + len(dc)))

internal = []
for v, hits in sorted(data_ptr.items()):
    c = containing(v)
    if c is None or c.addr == v or v in ported or not is_boundary(v) or v < 0x2000:
        continue
    def op08(loc):
        o = loc if loc < 0x10_0000 else loc - 0x10_0000
        return rom[o - 2:o] == b'\x08\x00'
    ptrs = [loc for loc, block in hits
            if loc >= 0x400 and not table_consumed(block) and (op08(loc) or block in pure_table)]
    if ptrs:
        internal.append((v, c, ptrs))

# --- report ----------------------------------------------------------------
out = []
w = out.append
tot_code = len(code)
tot_bytes = sum(f.size for f in code)
done = [f for f in code if f.addr in ported]
cats = ['DATOS', 'SIN_PORTAR', 'REVISADA', 'CUBIERTA', 'CAIDA', 'HUERFANA']
w('UNPORTED FUNCTIONS — inventory of the decompilation')
w('=' * 78)
w('Generated with: python3 tools/port/pending.py <decompilation> <output>')
w('')
w(f'Code functions: {tot_code} ({tot_bytes} bytes). With an entry in the bridge: '
  f'{len(done)} ({100 * len(done) / tot_code:.2f} %), '
  f'{sum(f.size for f in done)} bytes ({100 * sum(f.size for f in done) / tot_bytes:.2f} %).')
w(f'Without an entry: {len(rows)} functions, {sum(r[0].size for r in rows)} bytes.')
w('')
w('Categories:')
w('  DATOS       pointed to from a data table (task, template, script): really pending')
w('  SIN_PORTAR  only called by unported code: to be ported with its caller')
w('  REVISADA    looked like DATOS, but checked by hand nothing is left to port (reason in pending.py)')
w('  CUBIERTA    only called by ported code (or a jump table that only ported code reads):\n'
  '              its logic is already in the Rust function')
w('  CAIDA       nobody names it; another routine falls into it (if that one is ported or covered, so is this one)')
w('  HUERFANA    nobody names it or falls into it (dead, or a computed jump)')
w('')


def table(headers, data, align):
    widths = [max(len(str(x)) for x in col) for col in zip(headers, *data)]
    fmt = lambda r: '| ' + ' | '.join(
        (str(x).rjust(wd) if a == 'r' else str(x).ljust(wd)) for x, wd, a in zip(r, widths, align)) + ' |'
    sep = '|' + '|'.join('-' * (wd + 2) for wd in widths) + '|'
    return [fmt(headers), sep] + [fmt(r) for r in data]


w('1. SUMMARY BY CATEGORY')
w('')
data = []
for c in cats:
    rs = [r for r in rows if r[1] == c]
    data.append((c, len(rs), sum(r[0].size for r in rs)))
data.append(('TOTAL', len(rows), sum(r[0].size for r in rows)))
out += table(('Category', 'Functions', 'Bytes'), data, 'lrr')
w('')

w('2. SUMMARY BY ASM DIRECTORY')
w('')
dtot = collections.Counter(f.file.split('/')[0] for f in code)
dgrp = collections.defaultdict(collections.Counter)
dbytes = collections.Counter()
for f, cat, *_ in rows:
    d = f.file.split('/')[0]
    dgrp[d][cat] += 1
    dbytes[d] += f.size
data = []
for d in sorted(dgrp, key=lambda k: -(dgrp[k]['DATOS'] + dgrp[k]['SIN_PORTAR'])):
    g = dgrp[d]
    data.append((d, dtot[d], sum(g.values()), dbytes[d], *[g[c] or '' for c in cats]))
out += table(('Directory', 'Total', 'Unported', 'Bytes', *cats), data, 'lrrrrrrrrr')
w('')

w('2b. SUMMARY BY ASM FILE (only those with DATOS or SIN_PORTAR)')
w('')
grp = collections.defaultdict(lambda: collections.Counter())
gbytes = collections.Counter()
gtotal = collections.Counter()
for f in code:
    gtotal[f.file] += 1
for f, cat, *_ in rows:
    grp[f.file][cat] += 1
    gbytes[f.file] += f.size
data = []
for fname in sorted(grp, key=lambda k: (-grp[k]['DATOS'] - grp[k]['SIN_PORTAR'], -gbytes[k])):
    g = grp[fname]
    if not (g['DATOS'] or g['SIN_PORTAR']):
        continue
    n = sum(g.values())
    data.append((fname, gtotal[fname], n, gbytes[fname], *[g[c] or '' for c in cats]))
out += table(('Asm file', 'Total', 'Unported', 'Bytes', *cats), data, 'lrrrrrrrrr')
w('')

w('3. INTERNAL ENTRIES POINTED TO FROM DATA AND NOT REGISTERED')
w('   (address halfway through a function, on an instruction boundary, pointed to by a')
w('     $0800 script command or from a table made only of pointers to code)')
w('')
data = []
for v, c, ptrs in internal:
    data.append(('$%06X' % v, f'{c.name}+${v - c.addr:X}', 'yes' if c.addr in ported else 'no',
                 len(ptrs), ' '.join('$%06X' % p for p in ptrs[:3])))
out += table(('Entry', 'Inside', 'Ported function', 'Pointers', 'First pointers'), data, 'llcrl')
w('')

w('4. DETAIL BY CATEGORY')
for c in cats:
    rs = [r for r in rows if r[1] == c]
    w('')
    w(f'--- {c} ({len(rs)} functions, {sum(r[0].size for r in rs)} bytes) ---')
    w('')
    data = [('$%06X' % f.addr, f.size, f.name, f.file, ', '.join(who) + (' …' if nc > 3 else ''),
             ', '.join(where) + (' …' if nd > 3 else ''))
            for f, _, who, where, nc, nd in rs]
    out += table(('Address', 'Bytes', 'Name', 'File', 'Called from', 'Pointed to from'), data, 'lrllll')

text = '\n'.join(out) + '\n'
if OUT:
    open(OUT, 'w').write(text)
    print(f'{OUT}: {len(rows)} unported functions, {len(internal)} internal entries')
else:
    sys.stdout.write(text)
