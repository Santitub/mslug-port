"""blit_patches.py - tilemap patches of the backgrounds (doors, wreckage...), for
`levels.py`.
"""


def _cells_ok(p, a, h):
    """A plausible column of h cells {tile.w, attr.w}: low byte of the attr
    with only tile_msb (b4) / flip (b0..b1) bits in >= 95 % of the cells."""
    return sum(1 for r in range(h) if p.B(a + 4 * r + 3) & 0xEC == 0) >= 0.95 * h


def blit_patches(p, code_end=0x9C608):
    """-> [(rec, desc, w, h, tiles, ncol)] of the 20 B records that
    Sprite_InvokeBlit8Params passes to CellCommit_MMIO_051DE2 (a0 = ent, a1 =
    desc, d0..d5 = dest_col, dest_row, src_col, src_row, width, height).
    ncol = highest source column copied (src_col + width), extended while the
    descriptor's following columns are still valid cells (the w of some
    descriptors exceeds the real data)."""
    recs = set()
    for o in range(0, code_end, 2):
        if p.W(o) != 0x45F9:
            continue
        x = p.W(o + 6)
        if (x == 0x4EB9 and p.L(o + 8) == 0x5022A or
                x in (0x4EBA, 0x6100) and o + 8 + p.SW(o + 8) == 0x5022A):
            recs.add(p.L(o + 2))
        # Prop_BlitSequence_04f1f4: `lea X,a2; move.l a2,$70/$74(a0)` (patch
        # records the child task applies in sequence)
        elif x == 0x214A and p.W(o + 8) in (0x70, 0x74):
            recs.add(p.L(o + 2))
    recs = {r for r in recs if r & 1 == 0 and p.valid(r, 20) and p.valid(p.L(r + 4), 8)}
    by_desc = {}
    for r in recs:
        by_desc.setdefault(p.L(r + 4), []).append(r)
    out = []
    for desc, rs in sorted(by_desc.items()):
        w, h, tiles = p.W(desc), p.W(desc + 2), p.L(desc + 4)
        ncol = min(w, max(p.W(r + 12) + p.W(r + 16) for r in rs))
        while ncol < w and _cells_ok(p, tiles + 4 * h * ncol, h):
            ncol += 1                       # columns not copied but valid
        for r in rs:
            out.append((r, desc, w, h, tiles, ncol))
    return out
