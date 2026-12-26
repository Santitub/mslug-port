//! Sprite animation scripts.
//!
//! Each task with a sprite keeps a cursor into a ROM script. Every frame
//! [`step`] runs commands until it draws a frame: control commands (wait, jump,
//! loops, change task fields, sound, call a routine) continue in the same
//! frame; frame commands ask [`super::sprite`] to draw and finish. A frame is
//! held for as long as the last wait says.
//!
//! Original: `Script_SetPointer_028cd4`, `Script_DispatchOpcode_028d70` and its
//! commands (`ScriptOp00..1F`, `$028CF0`), `Entity_AllocSpriteSlot_00236E`,
//! `Entity_ProbeSpriteSlot_29A8`, `$028134`/`$028108` (attributes and depth),
//! `$05DD02` (copy position), `$0440D0` (camera).

use crate::cycles::{branch, taken, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR, RTS};
use crate::layout::{anim as A, sprites as Sp, task as T};
use crate::mem::{Machine, Memory};

/// Original: `$028CD4`.
pub fn start(m: &mut impl Memory, t: u32, script: u32) {
    m.spend(16 + 16 + 3 * 12 + 16 + RTS);
    m.write_u32(t + A::CURSOR, script);
    m.write_u32(t + A::LAST_SPRITE, script);
    m.write_u8(t + A::STEPS, 0);
    m.write_u8(t + A::WAIT, 0);
    m.write_u8(t + A::LOOP, 0);
    let f = m.read_u8(t + T::FLAGS4);
    m.write_u8(t + T::FLAGS4, f | A::FLAGS4_RUNNING);
}

/// Creates the eight members at the leader's position with their offset,
/// attribute and index. Returns the last one (what is left in `a0`). Original:
/// `$028134` → `Entity_ApplyFadeShade_028108`.
pub fn set_attr(m: &mut impl Memory, t: u32, attr: u16) {
    m.spend(12 + 8);
    m.write_u16(t + A::ATTR, attr);
    apply_depth(m, t);
}

/// Original: `Entity_ApplyFadeShade_028108`.
pub fn apply_depth(m: &mut impl Memory, t: u32) {
    let y = m.read_u16(t + A::Y);
    let attr = m.read_u16(t + A::ATTR);
    let skip = attr.wrapping_sub(A::DEPTH_ATTR_FIRST) >= A::DEPTH_ATTR_SPAN;
    m.spend(12 + 12 + 8 + 8 + if skip { BT } else { BN + 8 + 4 + 4 + 16 + 16 + 12 } + RTS);
    depth_from(m, t, y);
}

/// Depth from screen Y `y` (if the attributes are in the depth range).
fn depth_from(m: &mut impl Memory, t: u32, y: u16) {
    let attr = m.read_u16(t + A::ATTR);
    if attr.wrapping_sub(A::DEPTH_ATTR_FIRST) >= A::DEPTH_ATTR_SPAN {
        return;
    }
    let depth = (0xFF - (y & 0xFF)) << 5;
    m.write_u16(t + A::ATTR, (attr & A::DEPTH_KEEP) | depth);
}

/// Sprite attributes with the depth of a fixed point in the world (Y `world_y`)
/// instead of the task's. Original: `Entity_SetField38FromTile_02813c`.
pub fn set_attr_at(m: &mut impl Memory, t: u32, attr: u16, world_y: u16) {
    let attr = attr & A::ATTR_AT_MASK;
    let skip = attr.wrapping_sub(A::DEPTH_ATTR_FIRST) >= A::DEPTH_ATTR_SPAN;
    m.spend(64 + 8 + 8 + if skip { BT } else { BN + 60 } + RTS);
    let (_, y) = world_to_screen(m, 0, world_y);
    m.write_u16(t + A::ATTR, attr);
    depth_from(m, t, y);
}

/// Task `to` is placed where `from` is (position, attributes, mirroring).
/// Original: `$05DD02`.
pub fn copy_sprite_pos(m: &mut impl Memory, from: u32, to: u32) {
    m.spend(5 * 20 + RTS);
    for off in [A::X, A::Y, A::ATTR] {
        let v = m.read_u16(from + off);
        m.write_u16(to + off, v);
    }
    for off in [A::FLIP, T::PRIORITY + 1] {
        let v = m.read_u8(from + off);
        m.write_u8(to + off, v);
    }
}

/// Screen to world. Original: `$0440BC`.
pub fn screen_to_world(m: &mut impl Memory, x: u16, y: u16) -> (u16, u16) {
    m.spend(60);
    let wx = x.wrapping_add(m.read_u16(A::CAMERA_X));
    let wy = A::SCREEN_Y_BASE.wrapping_sub(y).wrapping_add(m.read_u16(A::CAMERA_Y));
    (wx, wy)
}

/// World to screen. Original: `$0440D0`.
pub fn world_to_screen(m: &mut impl Memory, x: u16, y: u16) -> (u16, u16) {
    m.spend(60);
    let sx = x.wrapping_sub(m.read_u16(A::CAMERA_X));
    let sy = y.wrapping_sub(m.read_u16(A::CAMERA_Y));
    (sx, A::SCREEN_Y_BASE.wrapping_sub(sy))
}

/// Address of the graphics of entry `gfx`.
fn gfx_data(gfx: u16) -> u32 {
    // Network room cheat "same character" (`tweaks::look`).
    let gfx = crate::tweaks::player_gfx(gfx);
    u32::from(gfx) * 64 + Sp::LOW_LIST_DATA
}

fn entry_addr(e: u16) -> u32 {
    Sp::TABLE + u32::from(e) * Sp::SIZE
}

/// If the task already has an entry with graphics `gfx`, selects it. Original:
/// `Entity_ProbeSpriteSlot_29A8`.
pub fn find_entry(m: &mut impl Memory, t: u32, gfx: u16) -> bool {
    let data = gfx_data(gfx);
    let n = m.read_u16(t + T::PAL_SLOT_COUNT);
    m.spend(4 + 4 + 8 + 18 + 20 + 4 + 12);
    m.note_d3_d4(Some((0, 0xFFFF)), None);
    for k in (0..n).rev() {
        m.note_d3_d4(Some((u32::from(k), 0xFFFF)), Some((u32::from(k) * 2, 0xFFFF)));
        let e = m.read_u16(t + T::PAL_SLOTS + u32::from(k) * 2);
        m.spend(4 + BN + 4 + 4 + 4 + 14 + 16 + 20 + 18);
        if m.read_u32(entry_addr(e) + Sp::ENTRY_DATA) != data {
            m.spend(BT);
            continue;
        }
        // The original looks at bit 2 of the first byte of the task.
        m.spend(BN + 12);
        if m.read_u8(t) & 4 != 0 {
            m.spend(BT);
            continue;
        }
        m.spend(BN + 22 + 4 + 4 + RTS);
        m.write_u16(t + A::SPRITE_ENTRY, e);
        return true;
    }
    m.spend(4 + BT + 4 + RTS);
    false
}

/// Gives the task a sprite entry with graphics `gfx` (shares one that already
/// has them or takes a free one). At most 3 per task. Original:
/// `Entity_AllocSpriteSlot_00236E`.
pub fn alloc_entry(m: &mut impl Memory, t: u32, gfx: u16) {
    m.spend(JSR);
    if find_entry(m, t, gfx) {
        m.spend(4 + BT + RTS);
        return;
    }
    let n = m.read_u16(t + T::PAL_SLOT_COUNT);
    m.spend(4 + BN + 16);
    if n as i16 >= A::MAX_ENTRIES as i16 {
        m.spend(BT + RTS);
        return;
    }
    m.spend(BN + 16);
    if m.read_u16(Sp::FREE_TOP) == 0 {
        m.spend(BT + RTS);
        return;
    }
    m.spend(BN + 8 + 18 + 20 + 4 + 4 + 20 + 8 + 8 + 8 + 4);
    let data = gfx_data(gfx);
    m.note_d3_d4(None, Some((data, u32::MAX)));
    let first = Sp::FREE_INDEX_BASE;
    // Unrolled search: each entry after the first adds the `addq` and `adda`; a
    // match leaves with `jmp`.
    let mut shared = None;
    for i in 0..A::SHARED_SEARCH {
        let e = entry_addr(first + i);
        m.spend(if i > 0 { 4 + 8 } else { 0 } + 16);
        if m.read_u32(e + Sp::ENTRY_DATA) != data {
            m.spend(BT);
            continue;
        }
        m.spend(BN + 8 + 8);
        if m.read_u8(e) & A::ENTRY_IN_USE != 0 {
            m.spend(BT);
            continue;
        }
        m.spend(BN + 8);
        shared = Some(i);
        break;
    }
    let i = match shared {
        Some(i) => i,
        None => {
            let top = m.read_u16(Sp::FREE_TOP);
            m.write_u16(Sp::FREE_TOP, top.wrapping_sub(1));
            let r = m.read_u16(A::FREE_READ);
            let next = r.wrapping_add(1);
            let wrap = next as i16 >= Sp::FREE_COUNT as i16;
            m.spend(4 + 8 + 16 + 16 + 16 + 20 + if wrap { BN + 16 } else { BT } + 20 + 4 + 14);
            m.write_u16(A::FREE_READ, if wrap { 0 } else { next });
            m.note_d3_d4(Some((u32::from(r), 0xFFFF)), None);
            u16::from(m.read_u8(Sp::FREE_STACK + u32::from(r)))
        }
    };
    let e = first.wrapping_add(i);
    m.note_d3_d4(None, Some((u32::from(e), 0xFFFF)));
    let a = entry_addr(e);
    m.write_u32(a + Sp::ENTRY_DATA, data);
    let refs = m.read_u16(a + Sp::ENTRY_REFS).wrapping_add(1);
    m.write_u16(a + Sp::ENTRY_REFS, refs);
    m.spend(4 + 8 + 4 + 16 + 20 + 18 + 14 + 18 + if refs == 1 { BN + 14 } else { BT }
        + 4 + 12 + 12 + 4 + 14 + 12 + RTS);
    if refs == 1 {
        m.write_u8(a, 1);
    }
    m.write_u16(t + A::SPRITE_ENTRY, e);
    m.write_u16(t + T::PAL_SLOTS + u32::from(n) * 2, e);
    m.write_u16(t + T::PAL_SLOT_COUNT, n + 1);
}

/// Like [`alloc_entry`], but always takes a free entry (no sharing or
/// searching) and marks it as owned (`5` in the first byte, even if it already
/// had references). Original: `PalSlot_AllocDynamic_0029f2`.
pub fn alloc_new_entry(m: &mut impl Memory, t: u32, gfx: u16) {
    let n = m.read_u16(t + T::PAL_SLOT_COUNT);
    m.spend(16 + 16);
    if branch(m, n as i16 >= A::MAX_ENTRIES as i16) {
        return;
    }
    m.spend(16);
    let none = m.read_u16(Sp::FREE_TOP) == 0;
    if branch(m, none) {
        return;
    }
    m.spend(118 + 208);
    let top = m.read_u16(Sp::FREE_TOP);
    m.write_u16(Sp::FREE_TOP, top.wrapping_sub(1));
    let r = m.read_u16(A::FREE_READ);
    let next = r.wrapping_add(1);
    let wrap = next as i16 >= Sp::FREE_COUNT as i16;
    taken(m, wrap, 16);
    m.write_u16(A::FREE_READ, if wrap { 0 } else { next });
    let e = Sp::FREE_INDEX_BASE + u16::from(m.read_u8(Sp::FREE_STACK + u32::from(r)));
    let a = entry_addr(e);
    m.write_u32(a + Sp::ENTRY_DATA, gfx_data(gfx));
    let refs = m.read_u16(a + Sp::ENTRY_REFS).wrapping_add(1);
    m.write_u16(a + Sp::ENTRY_REFS, refs);
    m.write_u8(a, A::ENTRY_OWNED);
    m.write_u16(t + A::SPRITE_ENTRY, e);
    m.write_u16(t + T::PAL_SLOTS + u32::from(n) * 2, e);
    m.write_u16(t + T::PAL_SLOT_COUNT, n + 1);
}

fn set_bits(m: &mut impl Memory, addr: u32, bits: u8) {
    let v = m.read_u8(addr);
    m.write_u8(addr, v | bits);
}

fn clear_bits(m: &mut impl Memory, addr: u32, bits: u8) {
    let v = m.read_u8(addr);
    m.write_u8(addr, v & !bits);
}

/// Counter that goes down to 0 and stays there.
fn dec_sat(v: u8) -> u8 {
    v.saturating_sub(1)
}

/// What the renderer gets for one frame.
struct Draw {
    x: u16,
    y: u16,
    attr: u16,
    entry: u16,
    flip: u8,
    gfx: u32,
}

/// Adds the frame to this frame's draw list.
fn draw(m: &mut impl Machine, t: u32, d: Draw) {
    // Cycles: the caller counts the `jsr`.
    let req = super::sprite::Request {
        pos: (u32::from(d.x) << 16) | u32::from(d.y.wrapping_sub(1)),
        key: d.attr,
        palette: d.entry,
        // `SHRINK_X` is actually the vertical shrink (scales Y).
        shrink_v: m.read_u8(t + A::SHRINK_X),
        shrink_h: m.read_u8(t + A::SHRINK_Y),
        flip: d.flip,
        gfx: d.gfx,
    };
    let back = m.read_u8(t + T::FLAGS) & A::FLAGS_BACK_LAYER != 0;
    super::sprite::dispatch(m, t, req, back);
}

fn on_screen(x: u16, y: u16) -> bool {
    let (x, y) = (x as i16, y.wrapping_sub(1) as i16);
    x > A::CLIP_X.0 && x < A::CLIP_X.1 && y > A::CLIP_Y.0 && y < A::CLIP_Y.1
}

/// One piece of a frame with an offset (command `OP_SPRITE`). Returns the next
/// command.
fn sprite_part(m: &mut impl Machine, t: u32, op: u32) -> u32 {
    let flags = m.read_u8(op + A::SPR_FLAGS);
    let flip = m.read_u8(t + A::FLIP) ^ flags;
    let abs = flags & A::SPR_ABSOLUTE != 0;
    // Cycles: read the flags (44), the position (absolute, or with the mirrored
    // offset) and combine it (16).
    m.spend(44 + 16);
    let (x, y) = if abs {
        m.spend(BN + 24 + BRA);
        (m.read_u16(t + A::X), m.read_u16(t + A::Y))
    } else {
        m.spend(BT + 12 + 8 + if flip & 1 != 0 { BN + 4 } else { BT } + 12 + 12 + 8 + if flip & 2 != 0 { BN + 4 } else { BT } + 12);
        let mut dx = m.read_u16(op + A::SPR_DX);
        if flip & 1 != 0 {
            dx = dx.wrapping_neg();
        }
        let mut dy = m.read_u16(op + A::SPR_DY);
        if flip & 2 != 0 {
            dy = dy.wrapping_neg();
        }
        (dx.wrapping_add(m.read_u16(t + A::X)), dy.wrapping_add(m.read_u16(t + A::Y)))
    };
    if should_draw(m, t, flags) {
        let attr = match m.read_u16(op + A::SPR_ATTR) {
            A::KEEP => {
                m.spend(12 + 16 + BT + 12);
                m.read_u16(t + A::ATTR)
            }
            a => {
                m.spend(12 + 16 + BN + 12 + 12);
                a
            }
        };
        let entry = sprite_entry(m, t);
        let mut fl = m.read_u8(t + A::FLIP) | (m.read_u8(t + T::FLAGS) & A::FLAGS_HIDDEN);
        fl ^= flags & A::SPR_FLIP;
        // Set up the registers (148), clipping (each test 8 + branch; outside,
        // `bra` to store -1) and extract d0/d1 (40); `btst` of the layer.
        let (sx, sy) = (x as i16, y.wrapping_sub(1) as i16);
        let tests = [sx > A::CLIP_X.0, sx < A::CLIP_X.1, sy > A::CLIP_Y.0, sy < A::CLIP_Y.1];
        let clip = match tests.iter().position(|&ok| !ok) {
            None => 4 * (8 + BT) + BRA,
            Some(k) => k as u32 * (8 + BT) + 8 + BN + BRA + 4,
        };
        let back = m.read_u8(t + T::FLAGS) & A::FLAGS_BACK_LAYER != 0;
        m.spend(148 + clip + 40 + 16 + if back { BT + JSR } else { BN + JSR + BRA });
        let gfx = if on_screen(x, y) { m.read_u32(op + A::SPR_GFX) } else { T::NIL };
        draw(m, t, Draw { x, y, attr, entry, flip: fl, gfx });
    }
    // Move on to the next command.
    m.spend(12 + 8 + 8 + if abs { BT } else { BN + 8 });
    op + if abs { A::SPR_LEN_ABS } else { A::SPR_LEN_REL }
}

/// Is this piece drawn? (blinking, hidden, debug).
fn should_draw(m: &mut impl Machine, t: u32, flags: u8) -> bool {
    // Cycles: each test with its branch; those not drawn jump to the end of the
    // piece.
    m.spend(12 + 8);
    if m.read_u8(t + T::TIMER_C) & A::TIMER_C_GATED != 0 {
        let st = m.read_u8(t + A::STATE_6B);
        m.spend(BN + 16);
        if st & A::STATE_6B_DRAW != 0 {
            m.spend(BN + 16 + BRA);
        } else {
            m.spend(BT + 16);
            if st & A::STATE_6B_PLAYER != 0 {
                m.spend(BN + 16 + BRA);
            } else {
                m.spend(BT + 20);
                if m.read_u8(A::DEBUG) & A::DEBUG_DRAW_ALL == 0 {
                    m.spend(BN + 8);
                    return false;
                }
                m.spend(BT + 16);
            }
        }
        set_bits(m, t + T::FLAGS3, A::FLAGS3_ALT);
    } else {
        m.spend(BT);
    }
    let tf = m.read_u8(t + T::FLAGS);
    m.spend(16);
    if tf & A::FLAGS_PARITY_CHECK != 0 {
        clear_bits(m, t + T::FLAGS, A::FLAGS_PARITY_CHECK);
        m.spend(BN + 88);
        if (tf ^ flags) & A::FLAGS_PARITY != 0 {
            m.spend(BT);
            return false;
        }
        m.spend(BN);
    } else {
        m.spend(BT);
    }
    m.spend(16);
    if flags & A::SPR_SKIP_IF_HIDDEN == 0 {
        m.spend(BT);
        return true;
    }
    m.spend(BN + 16);
    if tf & A::FLAGS_SKIP_HIDDEN != 0 {
        m.spend(BT);
        return false;
    }
    m.spend(BN);
    true
}

/// Sprite entry to draw with (the alternative one if requested).
fn sprite_entry(m: &mut impl Machine, t: u32) -> u16 {
    let mut entry = m.read_u16(t + A::SPRITE_ENTRY);
    let f3 = m.read_u8(t + T::FLAGS3);
    // Cycles: the tests for the alternative entry, each with its branch.
    m.spend(16);
    let wants = if f3 & A::FLAGS3_ALT != 0 {
        m.spend(BT);
        true
    } else {
        m.spend(BN + 16);
        let r = f3 & A::FLAGS3_ALT_REQUEST != 0;
        m.spend(if r { BN } else { BT });
        r
    };
    if wants {
        m.spend(16);
        if m.read_u8(t + T::FLAGS2) & A::FLAGS2_NO_ALT != 0 {
            m.spend(BT);
        } else if m.read_u16(t + A::SPRITE_ENTRY_ALT) == A::KEEP {
            m.spend(BN + 16 + BT);
        } else {
            m.spend(BN + 16 + BN + 12 + 16);
        }
    }
    if f3 & (A::FLAGS3_ALT | A::FLAGS3_ALT_REQUEST) != 0
        && m.read_u8(t + T::FLAGS2) & A::FLAGS2_NO_ALT == 0
        && m.read_u16(t + A::SPRITE_ENTRY_ALT) != A::KEEP
    {
        entry = m.read_u16(t + A::SPRITE_ENTRY_ALT);
        set_bits(m, t + T::FLAGS3, A::FLAGS3_ALT);
    }
    // Debug mode (the boxes).
    m.spend(20);
    if m.read_u8(A::DEBUG) & A::DEBUG_HITBOX == 0 {
        m.spend(BT);
    } else {
        let player = m.read_u8(t + A::STATE_6B) & A::STATE_6B_PLAYER != 0;
        m.spend(BN + 16 + if player { BN + JSR } else { BT });
    }
    if m.read_u8(A::DEBUG) & A::DEBUG_HITBOX != 0 && m.read_u8(t + A::STATE_6B) & A::STATE_6B_PLAYER != 0 {
        // Original: `Slug_TypeIfAir_02f84a` (misnamed).
        m.spend(16 + RTS);
        let alt = m.read_u8(t + A::DEBUG_ENTRY_FLAGS) & A::DEBUG_ENTRY_BIT != 0;
        if taken(m, alt, 12) {
            entry = m.read_u16(t + A::DEBUG_ENTRY_ALT);
        }
    }
    entry
}

/// One piece of a frame at the task's position (`OP_SPRITE_AT_TASK`).
fn sprite_at_task(m: &mut impl Machine, t: u32, op: u32) -> u32 {
    // Cycles: read the position (24 + `bra`), set up the registers (132),
    // `btst` of the layer and `jsr`, and move on to the next command.
    let back = m.read_u8(t + T::FLAGS) & A::FLAGS_BACK_LAYER != 0;
    let abs = m.read_u8(op + A::SPR_FLAGS) & A::SPR_ABSOLUTE != 0;
    m.spend(24 + BRA + 132 + if back { BT + JSR } else { BN + JSR + BRA } + 12 + 8 + 8 + if abs { BT } else { BN + 8 });
    let x = m.read_u16(t + A::X);
    let y = m.read_u16(t + A::Y);
    let attr = m.read_u16(t + A::ATTR);
    let entry = m.read_u16(t + A::SPRITE_ENTRY);
    let flip = m.read_u8(t + A::FLIP) | (m.read_u8(t + T::FLAGS) & A::FLAGS_HIDDEN);
    let gfx = m.read_u32(op + A::SPR_GFX);
    draw(m, t, Draw { x, y, attr, entry, flip, gfx });
    let flags = m.read_u8(op + A::SPR_FLAGS);
    op + if flags & A::SPR_ABSOLUTE != 0 { A::SPR_LEN_ABS } else { A::SPR_LEN_REL }
}

/// Frame (one or more consecutive pieces) and wait. Returns the original's C
/// flag: `true` = the frame goes on (no wait, or the next command repeats it).
fn frame(m: &mut impl Machine, t: u32, mut op: u32, at_task: bool) -> bool {
    loop {
        op = if at_task { sprite_at_task(m, t, op) } else { sprite_part(m, t, op) };
        // Cycles: check whether another piece follows.
        m.spend(12);
        match m.read_u8(op) {
            A::OP_SPRITE_PARITY_CONT => {
                m.spend(BN + 8 + 16 + 8 + 8);
                set_bits(m, t + T::FLAGS, A::FLAGS_PARITY_CHECK);
                op += 2;
                // Always continues as a piece with an offset.
                return frame(m, t, op, false);
            }
            A::OP_SPRITE => {
                m.spend(BT + 12 + BN + 8);
                continue;
            }
            _ => {
                m.spend(BT + 12 + BT);
                break;
            }
        }
    }
    // Cycles at the end: each test with its branch, and `ccr` + `rts` (36).
    m.spend(12 + 36);
    let wait = m.read_u8(t + A::WAIT);
    if wait == 0 {
        m.spend(BT);
        return true;
    }
    m.spend(BN);
    if !at_task {
        m.spend(12);
        if m.read_u8(t + T::TIMER_A) != 0 {
            m.spend(BT);
            return false;
        }
        m.spend(BN);
    }
    let wait = wait - 1;
    m.write_u8(t + A::WAIT, wait);
    m.spend(16);
    if wait != 0 {
        m.spend(BT);
        return false;
    }
    m.spend(BN + 12);
    if m.read_u8(op) == A::OP_REPEAT {
        m.spend(BT);
        return true;
    }
    m.spend(BN + 16);
    m.write_u32(t + A::CURSOR, op);
    false
}

/// Flags of the last piece of the current frame (what the original leaves in
/// the low byte of `d0` after a script step that draws; some states use it as a
/// register leftover).
pub fn last_part_flags(m: &mut impl Memory, t: u32) -> u8 {
    let mut op = m.read_u32(t + A::LAST_SPRITE);
    for _ in 0..0x100 {
        let flags = m.read_u8(op + A::SPR_FLAGS);
        op += if flags & A::SPR_ABSOLUTE != 0 { A::SPR_LEN_ABS } else { A::SPR_LEN_REL };
        match m.read_u8(op) {
            A::OP_SPRITE => {}
            A::OP_SPRITE_PARITY_CONT => op += 2,
            _ => return flags,
        }
    }
    0
}

/// [`step`] that also returns the high byte of the word the original leaves in
/// `d0` (the low one is the piece flags): if the last piece entered the draw
/// list, how far the list was; otherwise, its Y minus one.
pub fn step_left(m: &mut impl Machine, t: u32) -> (bool, u8) {
    let before = m.read_u16(Sp::DRAW_COUNT);
    let go = step(m, t);
    let left = if m.read_u16(Sp::DRAW_COUNT) != before {
        let back = m.read_u8(t + T::FLAGS) & A::FLAGS_BACK_LAYER != 0;
        let fill = u32::from(m.read_u16(Sp::QUEUE_FILL[usize::from(back)]));
        let last = if back { fill } else { fill.wrapping_sub(Sp::SORT_KEY_SIZE) };
        m.read_u32(Sp::SORT_KEYS + last) as u16
    } else {
        last_part_y(m, t).wrapping_sub(1)
    };
    (go, (left >> 8) as u8)
}

/// Screen Y of the last piece of the current frame.
fn last_part_y(m: &mut impl Memory, t: u32) -> u16 {
    let mut op = m.read_u32(t + A::LAST_SPRITE);
    let base = m.read_u16(t + A::Y);
    let mut y = base;
    for _ in 0..0x100 {
        let flags = m.read_u8(op + A::SPR_FLAGS);
        let abs = flags & A::SPR_ABSOLUTE != 0;
        y = base;
        if !abs {
            let dy = m.read_u16(op + A::SPR_DY);
            let flip = (m.read_u8(t + A::FLIP) ^ flags) & 2 != 0;
            y = base.wrapping_add(if flip { dy.wrapping_neg() } else { dy });
        }
        op += if abs { A::SPR_LEN_ABS } else { A::SPR_LEN_REL };
        match m.read_u8(op) {
            A::OP_SPRITE => {}
            A::OP_SPRITE_PARITY_CONT => op += 2,
            _ => break,
        }
    }
    y
}

/// Own cycles of script command `code` (without the dispatch; for frame
/// commands, up to entering the piece).
fn op_cycles(m: &mut impl Machine, t: u32, op: u32, code: u8) -> u32 {
    const NEXT: u32 = 32;
    match code {
        A::OP_WAIT => 12 + if m.read_u8(t + A::WAIT) != 0 { BT } else { BN + 24 } + NEXT,
        A::OP_JUMP => 16 + 16 + 8,
        A::OP_SPRITE | A::OP_SPRITE_AT_TASK => 16,
        A::OP_LOOP => {
            let mut l = m.read_u8(t + A::LOOP);
            let c = if l != 0 { BT } else { BN + 28 };
            if l == 0 {
                let arg = m.read_u8(op + 1);
                l = arg.wrapping_add(1);
            }
            12 + c + 44 + if dec_sat(l) == 0 { BT + NEXT } else { BN + 40 }
        }
        A::OP_SOUND | A::OP_SOUND_STOP => 12 + JSR + NEXT,
        A::OP_SET_BYTE | A::OP_SET_WORD => 12 + 8 + BT + 22 + NEXT,
        A::OP_SET_LONG => 12 + 8 + BT + 30 + NEXT,
        A::OP_AND_BYTE | A::OP_OR_BYTE | A::OP_EOR_BYTE | A::OP_AND_WORD | A::OP_OR_WORD | A::OP_EOR_WORD => {
            12 + 8 + BT + 12 + 14 + NEXT
        }
        A::OP_AND_LONG | A::OP_OR_LONG | A::OP_EOR_LONG => 12 + 8 + BT + 16 + 18 + NEXT,
        A::OP_CALL => 20 + 16 + JSR + 20 + NEXT,
        A::OP_SET_HITBOX | A::OP_SET_4C | A::OP_SET_60 => 28 + NEXT,
        A::OP_COPY_ENTRY => 12 + 8 + 22 + NEXT,
        // Repeat: `movea` + `jmp` and store the frame (16).
        A::OP_REPEAT => 16 + 8 + 16,
        A::OP_SPRITE_PARITY => 16 + 8 + 8 + 16,
        A::OP_SPRITE_PARITY_CONT => 16 + 8 + 8,
        A::OP_SET_70 => 16 + 20 + 8 + 16 + 8,
        A::OP_WAIT_TABLE => 12 + if m.read_u8(t + A::WAIT) != 0 { BT } else { BN + 84 } + NEXT,
        A::OP_INDEX_18 | A::OP_INDEX_1C => 4 + 12 + 14 + 70 + 8 + 8 + 16 + 8,
        A::OP_BACK => 12 + 8 + 10 + 18 + 8 + 16 + 8,
        _ => 0,
    }
}

/// Task field changed by a command.
fn field(t: u32, off: u16) -> u32 {
    debug_assert!(off < A::TASK_FIELDS, "script command with a field outside the task");
    t + u32::from(off)
}

/// Runs the script of task `t` up to this frame's picture. Returns the
/// original's C flag. Original: `$028D70`.
pub fn step(m: &mut impl Machine, t: u32) -> bool {
    // Cycles: the two null pointer checks (16 + 6 each).
    m.spend(16 + 6);
    if m.read_u32(t + A::LAST_SPRITE) == T::NIL {
        m.spend(BT + RTS);
        return false;
    }
    m.spend(BN + 16 + 6);
    if m.read_u32(t + A::CURSOR) == T::NIL {
        m.spend(BN + RTS);
        return false;
    }
    m.spend(BT + 16 + 18);
    let mut op = m.read_u32(t + A::CURSOR);
    if op != m.read_u32(t + A::LAST_SPRITE) {
        let s = m.read_u8(t + A::STEPS);
        m.spend(BN + 12 + 4 + if s != 0xFF { BN + 12 } else { BT });
        if s != 0xFF {
            m.write_u8(t + A::STEPS, s + 1);
        }
    } else {
        m.spend(BT);
    }
    // Control commands continue in the same frame (`next` = next command, which
    // becomes the cursor). Cycles: every command goes through the dispatch
    // (78); those that continue end by storing the cursor and going back to it
    // (32).
    for _ in 0..0x1_0000 {
        let code = m.read_u8(op);
        let arg = m.read_u8(op + 1);
        let c = op_cycles(m, t, op, code);
        m.spend(78 + c);
        // Leftover in `a3`: the command's routine.
        let routine = m.read_u32(A::OP_ROUTINES + u32::from(code) * 4);
        m.note_a3_a4(Some(routine), None);
        let next = match code {
            A::OP_WAIT => {
                if m.read_u8(t + A::WAIT) == 0 {
                    m.write_u8(t + A::WAIT, arg);
                }
                op + 2
            }
            A::OP_JUMP => m.read_u32(op + 2),
            A::OP_SPRITE => {
                m.write_u32(t + A::LAST_SPRITE, op);
                return frame(m, t, op, false);
            }
            A::OP_LOOP => {
                if m.read_u8(t + A::LOOP) == 0 {
                    m.write_u8(t + A::LOOP, arg.wrapping_add(1));
                }
                let left = dec_sat(m.read_u8(t + A::LOOP));
                m.write_u8(t + A::LOOP, left);
                if left != 0 {
                    m.read_u32(op + 2)
                } else {
                    op + 6
                }
            }
            A::OP_SOUND | A::OP_SOUND_STOP => {
                let sound = m.read_u16(op + 2);
                if code == A::OP_SOUND {
                    super::sound::play(m, sound);
                } else {
                    super::sound::stop(m, sound);
                }
                op + 4
            }
            A::OP_SET_BYTE | A::OP_AND_BYTE | A::OP_OR_BYTE | A::OP_EOR_BYTE => {
                let a = field(t, m.read_u16(op + 2));
                let v = m.read_u8(a);
                let r = match code {
                    A::OP_SET_BYTE => arg,
                    A::OP_AND_BYTE => v & arg,
                    A::OP_OR_BYTE => v | arg,
                    _ => v ^ arg,
                };
                m.write_u8(a, r);
                op + 4
            }
            A::OP_SET_WORD | A::OP_AND_WORD | A::OP_OR_WORD | A::OP_EOR_WORD => {
                let a = field(t, m.read_u16(op + 4));
                let x = m.read_u16(op + 2);
                let v = m.read_u16(a);
                let r = match code {
                    A::OP_SET_WORD => x,
                    A::OP_AND_WORD => v & x,
                    A::OP_OR_WORD => v | x,
                    _ => v ^ x,
                };
                m.write_u16(a, r);
                op + 6
            }
            A::OP_SET_LONG | A::OP_AND_LONG | A::OP_OR_LONG | A::OP_EOR_LONG => {
                let a = field(t, m.read_u16(op + 6));
                let x = m.read_u32(op + 2);
                let v = m.read_u32(a);
                let r = match code {
                    A::OP_SET_LONG => x,
                    A::OP_AND_LONG => v & x,
                    A::OP_OR_LONG => v | x,
                    _ => v ^ x,
                };
                m.write_u32(a, r);
                op + 8
            }
            A::OP_CALL => {
                let routine = m.read_u32(op + 2);
                let mut r = m.regs();
                r.a[1] = routine;
                m.call_original(routine, &mut r);
                m.set_regs(r);
                op + 6
            }
            A::OP_SET_HITBOX | A::OP_SET_4C | A::OP_SET_60 => {
                let off = match code {
                    A::OP_SET_HITBOX => A::HITBOX,
                    A::OP_SET_4C => A::FIELD_4C,
                    _ => A::FIELD_60,
                };
                let v = m.read_u32(op + 2);
                m.write_u32(t + off, v);
                op + 6
            }
            A::OP_COPY_ENTRY => {
                let v = m.read_u16(t + u32::from(arg));
                m.write_u16(t + A::SPRITE_ENTRY, v);
                op + 2
            }
            A::OP_REPEAT => {
                let last = m.read_u32(t + A::LAST_SPRITE);
                return frame(m, t, last, false);
            }
            A::OP_SPRITE_PARITY => {
                set_bits(m, t + T::FLAGS, A::FLAGS_PARITY_CHECK);
                m.write_u32(t + A::LAST_SPRITE, op + 2);
                return frame(m, t, op + 2, false);
            }
            A::OP_SPRITE_PARITY_CONT => {
                set_bits(m, t + T::FLAGS, A::FLAGS_PARITY_CHECK);
                return frame(m, t, op + 2, false);
            }
            A::OP_SET_70 => {
                m.write_u32(t + T::SCRIPT_CURSOR, op + 2);
                op + 10
            }
            A::OP_WAIT_TABLE => {
                if m.read_u8(t + A::WAIT) == 0 {
                    let table = m.read_u32(t + u32::from(arg));
                    let steps = m.read_u8(t + A::STEPS);
                    let w = m.read_u8(table + u32::from(steps));
                    m.write_u8(t + A::WAIT, w);
                }
                op + 2
            }
            A::OP_INDEX_18 | A::OP_INDEX_1C => {
                let i = u32::from(m.read_u16(t + u32::from(arg)));
                let stride = if code == A::OP_INDEX_18 { 0x12 } else { 0x1C };
                op + 2 + i * stride
            }
            A::OP_BACK => {
                let back = m.read_u32(A::BACK_TABLE + u32::from(arg & 0xF) * 4);
                let to = op.wrapping_sub(back);
                m.write_u32(t + A::CURSOR, to);
                return frame(m, t, to, false);
            }
            A::OP_SPRITE_AT_TASK => {
                m.write_u32(t + A::LAST_SPRITE, op);
                return frame(m, t, op, true);
            }
            _ => {
                debug_assert!(false, "unknown animation script command {code:#x}");
                return false;
            }
        };
        op = next;
        m.write_u32(t + A::CURSOR, op);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn wait_then_frame_holds_for_count() {
        let mut m = TestMachine::default();
        let t = 0x10_1000;
        let s = 0x2000;
        // wait 2, absolute frame, jump to the start.
        m.write_u8(s, A::OP_WAIT);
        m.write_u8(s + 1, 2);
        m.write_u8(s + 2, A::OP_SPRITE);
        m.write_u8(s + 3, A::SPR_ABSOLUTE);
        m.write_u32(s + 4, 0x3000);
        m.write_u16(s + 8, A::KEEP);
        m.write_u8(s + 10, A::OP_JUMP);
        m.write_u32(s + 12, s);
        m.write_u16(t + A::X, 0x50);
        m.write_u16(t + A::Y, 0x50);
        start(&mut m, t, s);
        assert!(!step(&mut m, t));
        assert!(m.calls.is_empty());
        assert_eq!(m.read_u32(t + A::CURSOR), s + 2);
        assert!(!step(&mut m, t));
        // The wait is over: the cursor takes the jump.
        assert_eq!(m.read_u32(t + A::CURSOR), s + 10);
    }

    #[test]
    fn depth_from_y() {
        let mut m = TestMachine::default();
        let t = 0x10_1000;
        m.write_u16(t + A::Y, 0x10);
        set_attr(&mut m, t, 0x4000);
        assert_eq!(m.read_u16(t + A::ATTR), 0x4000 | ((0xFF - 0x10) << 5));
        set_attr(&mut m, t, 0x2000);
        assert_eq!(m.read_u16(t + A::ATTR), 0x2000);
    }
}

/// Moves the entity's Y up or down by `$24` (called from the script, op 08).
/// Original: `AnimOp08_AddY24_1b6114` / `AnimOp08_SubY24_1b611c` (`$2B6114` /
/// `$2B611C`, `asm/entity/anim_op08_callbacks.s`).
pub fn shift_y(m: &mut impl Memory, t: u32, down: bool) {
    m.spend(32);
    use crate::layout::anim_op08 as O;
    let d = if down { O::SHIFT_Y } else { O::SHIFT_Y.wrapping_neg() };
    let y = m.read_u16(t + O::Y).wrapping_add(d);
    m.write_u16(t + O::Y, y);
}
