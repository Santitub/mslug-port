#!/usr/bin/env python3
"""
scene_script_dump.py — structured transcription of the scene table $0916C8
and its scripts (SceneScriptVM_Frame_0437DA + SceneLoader_Main_043568).
=============================================================================

Region $0916C8..$0967B4 is DATA of the scene/scroll subsystem:

  * SceneDescTable_0916C8[32]  : pairs {script_vm_ptr, entry_script_ptr}
                                 (8 B; only 0..15 valid, the rest is the
                                 start of the first bytecode: the table and the
                                 data overlap in ROM).
  * SceneEntities_XXXXXX       : 14 B records {type, subop, tmpl.l,
                                 payload[8]} ended by type==2
                                 (SceneLoader_Main_043568, passes 1 and 2).
  * SceneScript_XXXXXX         : bytecode of the scroll VM (23 opcodes,
                                 exact strides of mission/scene_script_vm_0437da.s)
                                 with EMBEDDED 68000 CALLBACKS (op $06: the cb
                                 returns the new PC in a1; op $14: in a0).
  * SceneTrig_XXXXXX           : word tables referenced by op $11
                                 (`move.l a1,$12(a0)`), ended by $FFFF.

Used by `levels.py`.
"""
import os
import struct
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
from romset import prom_path  # noqa: E402
PROM = prom_path()

rom = open(PROM, "rb").read()


def W(a): return struct.unpack(">H", rom[a:a + 2])[0]
def L(a): return struct.unpack(">I", rom[a:a + 4])[0]
def SW(a): return struct.unpack(">h", rom[a:a + 2])[0]


TABLE = 0x0916C8
REGION_END = 0x0967B4
N_DESC = 16

# op -> (total length in bytes, short name, parameter formatter)
OPS = {
    0x00: (22, "bind_path",  lambda a: f"ent=${L(a+2):06X} path=${L(a+6):06X}.. cont=${L(a+0xE):06X} anchor=({SW(a+0x12)},{SW(a+0x14)})"),
    0x01: (12, "set_fields", lambda a: f"ent=${L(a+2):06X} +72={rom[a+6]:02X} +74=${W(a+8):04X} +76=${W(a+10):04X}"),
    0x02: (2,  "END_FRAME",  lambda a: "yields the frame (integrates scroll+camera)"),
    0x03: (6,  "warp",       lambda a: f"camara=({SW(a+2)},{SW(a+4)}) modo_eje=1 high_water=0"),
    0x04: (8,  "spawn",      lambda a: f"tmpl=${L(a+2):06X} a={rom[a+6]:02X} b={rom[a+7]:02X}  ($51B1C)"),
    0x05: (6,  "detach",     lambda a: f"ent=${L(a+2):06X}  (+$0E=0, $51ED6, commit MMIO)"),
    0x06: (2,  "wait_cb",    lambda a: "embedded callback: d0!=0 -> re-poll; a1 = new PC"),
    0x07: (6,  "call_ece",   lambda a: f"ent=${L(a+2):06X}  ($51ECE)"),
    0x08: (6,  "call_ed6",   lambda a: f"ent=${L(a+2):06X}  ($51ED6)"),
    0x09: (6,  "probe_ece",  lambda a: f"ent=${L(a+2):06X}  (CameraHook_Probe08 + $51ECE)"),
    0x0A: (None, "slot_pairs", None),
    0x0B: (6,  "cond_clear", lambda a: f"ent=${L(a+2):06X}  ($51F02; si +78 -> clear collmap)"),
    0x0C: (4,  "set_6eac",   lambda a: f"$106EAC.b = {rom[a+2]:02X}"),
    0x0D: (14, "call_args",  lambda a: f"fn=${L(a+2):06X} args={rom[a+6:a+14].hex()}"),
    0x0E: (6,  "alloc_task", lambda a: f"handler=${L(a+2):06X}  (Task_AllocFromFreeList)"),
    0x0F: (12, "set_limits", lambda a: f"minX={SW(a+2)} minY={SW(a+4)} maxX={SW(a+6)} maxY={SW(a+8)} slope={SW(a+10)}"),
    0x10: (6,  "set_6466",   lambda a: f"$108164={W(a+2):04X} $108166={W(a+4):04X}"),
    0x11: (10, "set_trig",   lambda a: f"ent=${L(a+2):06X} table=${L(a+6):06X}  (-> $12(ent))"),
    0x12: (4,  "set_axis",   lambda a: f"modo_eje=${rom[a+2]:02X}"),
    0x13: (4,  "clamp",      lambda a: f"d0={W(a+2):04X}  (ClampD0ToRange)"),
    0x14: (2,  "call_newpc", lambda a: "embedded callback: a0 = new PC"),
    0x15: (6,  "set_campos", lambda a: f"camara=({SW(a+2)},{SW(a+4)})"),
    0x16: (4,  "set_progress", lambda a: f"high_water/base=${W(a+2):04X}"),
}


def cb_end(p, limit, reg):
    """End of the embedded callback: looks for `lea d(pc),aN ; rts` (reg=0x43 a1 / 0x41 a0)."""
    while p < limit - 4:
        if rom[p] == reg and rom[p + 1] == 0xFA and rom[p + 4] == 0x4E and rom[p + 5] == 0x75:
            return p + 6, p + 2 + SW(p + 2)
        p += 2
    return None, None


def decode_script(start, limit):
    """List of (addr, kind, len, info). kind: op | code | tail | ??"""
    pc = start
    out = []
    while pc < limit:
        op = W(pc)
        if op not in OPS:
            out.append((pc, "??", None, op))
            return out, pc
        n, _, _ = OPS[op]
        if op == 0x0A:
            p = pc + 2
            while W(p) != 0xFFFF:
                p += 4
            out.append((pc, "op", p + 2 - pc, op))
            pc = p + 2
        elif op in (0x06, 0x14):
            e, nxt = cb_end(pc + 2, limit, 0x43 if op == 0x06 else 0x41)
            if e is None:
                out.append((pc, "??", None, op))
                return out, pc
            out.append((pc, "op", 2, op))
            out.append((pc + 2, "code", e - (pc + 2), nxt))
            if nxt != e:
                out.append((e, "tail", nxt - e, None))
            pc = nxt
        else:
            out.append((pc, "op", n, op))
            pc += n
    return out, pc


def disasm(addr, size):
    """Disassembles with capstone; returns a list of (addr, size, text)."""
    from capstone import Cs, CS_ARCH_M68K, CS_MODE_M68K_000
    cs = Cs(CS_ARCH_M68K, CS_MODE_M68K_000)
    rows = []
    for ins in cs.disasm(rom[addr:addr + size], addr):
        rows.append((ins.address, ins.size, f"{ins.mnemonic} {ins.op_str}".strip()))
    return rows


def dcw(a, n):
    return ",".join(f"0x{W(a+i):04x}" for i in range(0, n, 2))


def gas_insn(addr, size):
    """Callback instruction in the project's GAS (only the 5 patterns seen)."""
    b = rom[addr:addr + size]
    w = W(addr)
    if w == 0x0C79 and size == 8:   # cmpi.w #imm, abs.l
        return f"cmpi.w  #0x{W(addr+2):x}, 0x{L(addr+4):x}.l"
    if w == 0x0C39 and size == 8:   # cmpi.b #imm, abs.l
        return f"cmpi.b  #0x{W(addr+2) & 0xFF:x}, 0x{L(addr+4):x}.l"
    if w == 0x13FC and size == 8:   # move.b #imm, abs.l
        return f"move.b  #0x{W(addr+2) & 0xFF:x}, 0x{L(addr+4):x}.l"
    if w == 0x23FC and size == 10:  # move.l #imm, abs.l
        return f"move.l  #0x{L(addr+2):x}, 0x{L(addr+6):x}.l"
    if (w & 0xF0F8) == 0x50C0 and size == 2:  # scc d0
        cc = ["t", "f", "hi", "ls", "cc", "cs", "ne", "eq", "vc", "vs", "pl", "mi", "ge", "lt", "gt", "le"][(w >> 8) & 0xF]
        return f"s{cc}     d{w & 7}"
    if w in (0x43FA, 0x41FA) and size == 4:
        return None  # lea d(pc),aN -> label
    if w == 0x4E75:
        return "rts"
    return None


def emit():
    descs = [(L(TABLE + 8 * i), L(TABLE + 8 * i + 4)) for i in range(N_DESC)]
    # Segmentation: all the unique pointers, sorted, delimit blocks.
    starts = sorted(set([p for d in descs for p in d]))
    bounds = {}
    for i, s in enumerate(starts):
        bounds[s] = starts[i + 1] if i + 1 < len(starts) else REGION_END
    scripts = {c for c, _ in descs}
    entities = {e for _, e in descs}

    lines = []
    reg = []
    sym = {}

    def section(name, addr, size, comment):
        lines.append("")
        lines.append(f"        .globl  {name}")
        lines.append(f'        .section .text.{name}, "ax", @progbits')
        lines.append(f"{name}:" + " " * max(1, 44 - len(name) - 1) + f"| {comment}")
        reg.append((name, addr, size))
        sym[addr] = name

    # ---- descriptor table ----------------------------------------------
    tsize = starts[0] - TABLE
    section("SceneDescTable_0916C8", TABLE, tsize,
            f"{N_DESC} descriptors x 8 B = {tsize} B (scenes 0..15)")
    callers = {0: "attract state 0", 1: "attract state 1", 2: "attract state 2", 3: "attract state 3",
               4: "attract state 4", 5: "attract state 5", 6: "= scene 1 (alias)", 7: "attract state 7 / = scene 2",
               9: "anim_state_machine_08cxxx (+42)", 10: "GameOver_Boot_08f91a", 11: "HiScore_Tpl_Common_097816",
               14: "cutscene_anim_08baxx (+014)", 15: "cutscene_anim_08baxx (+028/+06c)"}
    for i, (c, e) in enumerate(descs):
        lines.append(f"        .dc.l   0x{c:08x},0x{e:08x}" + " " * 12 +
                     f"| [{i:2}] vm=${c:06X} entities=${e:06X}  {callers.get(i, '')}")

    # ---- bloques ------------------------------------------------------------
    for s in starts:
        e = bounds[s]
        if s in entities:
            n = 0
            a = s
            recs = []
            while rom[a] != 2:
                recs.append(a)
                a += 14
            term = a
            size = e - s
            section(f"SceneEntities_{s:06X}", s, size,
                    f"{len(recs)} records of 14 B + terminator ({size} B)")
            for a in recs:
                lines.append("        .dc.w   " + dcw(a, 14))
                lines.append(f"                | ${a:06X} type={rom[a]} subop={rom[a+1]:02X} tmpl=${L(a+2):06X} "
                             f"payload={rom[a+6:a+14].hex()}")
            lines.append("        .dc.w   " + dcw(term, e - term) +
                         f"{'':<24}| ${term:06X} terminator type=2" +
                         (f" (+{e-term-2} B of padding)" if e - term > 2 else ""))
        elif s in scripts:
            out, stop = decode_script(s, e)
            size = stop - s
            # trigger tables (op $11) that fall after the script
            trig_ptrs = sorted({L(a + 6) for a, k, n, op in out if k == "op" and op == 0x11
                                and s <= L(a + 6) < e})
            section(f"SceneScript_{s:06X}", s, size,
                    f"scene VM bytecode ({size} B, {sum(1 for o in out if o[1]=='op')} ops)")
            depth = 0
            for a, k, n, info in out:
                if k == "op":
                    op = info
                    _, nm, fmt = OPS[op]
                    if op == 0x0A:
                        lines.append(f"        .dc.w   0x000a" + " " * 30 + f"| ${a:06X} op $0A slot_pairs ($2B58): {{slot,bank}} up to $FFFF")
                        p = a + 2
                        while W(p) != 0xFFFF:
                            lines.append(f"        .dc.w   0x{W(p):04x},0x{W(p+2):04x}" + " " * 17 +
                                         f"|   slot ${W(p):02X} <- bank ${W(p+2):04X}")
                            p += 4
                        lines.append(f"        .dc.w   0xffff" + " " * 30 + f"| ${p:06X} fin de pares")
                        continue
                    lines.append("        .dc.w   " + dcw(a, n))
                    lines.append(f"                | ${a:06X} op ${op:02X} {nm}: {fmt(a)}")
                elif k == "code":
                    nxt = info
                    lines.append(f"                | ${a:06X} --- embedded 68000 callback ({n} B) -> PC=${nxt:06X} ---")
                    for ia, sz, txt in disasm(a, n):
                        g = gas_insn(ia, sz)
                        if g is None and W(ia) in (0x43FA, 0x41FA):
                            tgt = ia + 2 + SW(ia + 2)
                            an = "a1" if W(ia) == 0x43FA else "a0"
                            lines.append(f"        lea     .L{tgt:06x}(pc), {an}" + " " * 14 + f"| ${ia:06X}  {an} = new PC")
                            continue
                        if g is None:
                            lines.append("        .dc.w   " + dcw(ia, sz) + f"   | ${ia:06X}  {txt}")
                        else:
                            lines.append(f"        {g:<38} | ${ia:06X}  {txt}")
                    if nxt < e:
                        lines.append(f".L{nxt:06x}:")
                elif k == "tail":
                    lines.append("        .dc.w   " + dcw(a, n) + f"   | ${a:06X} data between callback and PC")
            # orphan tail of the region: CCR comparator (code, no callers)
            if stop < e and e == REGION_END and e - stop == 16 and W(stop) == 0x226E:
                nm = f"ChildRank_CmpByte10_{stop:06X}"
                section(nm, stop, 16, "CCR: C=1 si child.rank(+$10) > ent.rank(+$10). Sin callers (huerfana)")
                lines += ["        movea.l 0x8(a6), a1                    | +00  a1 = child entity (+$08)",
                          "        move.b  0x10(a6), d0                   | +04  d0 = own rank",
                          "        cmp.b   0x10(a1), d0                   | +08  vs rank of the child",
                          f"        bcs.w   SetXN_{stop+0x16:06x}{'':<19}| +0c  lower -> C=1 (SetXN island)",
                          f"                                               | +10  falls into ClearXN_{stop+0x10:06x}"]
                stop = e
            # rest of the block: trigger tables
            if stop < e:
                p = stop
                idx = 0
                while p < e:
                    q = p
                    while q < e and W(q) != 0xFFFF:
                        q += 2
                    n = min(q + 4, e) - p
                    nm = f"SceneTrig_{p:06X}"
                    section(nm, p, n, f"trigger table (op $11), {n} B" +
                            ("" if p in trig_ptrs else "  (no direct op $11 reference in this script)"))
                    words = [W(p + i) for i in range(0, n, 2)]
                    # pairs {value, threshold}: emit 2 words at a time
                    i = 0
                    while i < len(words):
                        chunk = words[i:i + 8]
                        lines.append("        .dc.w   " + ",".join(f"0x{w:04x}" for w in chunk) +
                                     " " * max(1, 40 - 7 * len(chunk)) + f"| ${p+2*i:06X}")
                        i += 8
                    p += n
                    idx += 1
        else:
            section(f"SceneData_{s:06X}", s, e - s, "unclassified data")
            for a in range(s, e, 16):
                n = min(16, e - a)
                lines.append("        .dc.w   " + dcw(a, n) + f"   | ${a:06X}")
    return lines, reg
