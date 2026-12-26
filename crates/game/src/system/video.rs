//! Palette, sprite table and fix layer.
//!
//! The game writes the colours to a RAM copy and marks the modified palettes;
//! in the vblank they are copied to the hardware.
//! Original: `Pal_ShadowClearAll_01379a`, `Pal_FlushDirtyToHW_0137c6`,
//! `SpriteTable_Init256_0526b8`, `Pubcleaner_10A2Cx_052712`,
//! `VRAM_FixLayerAutoclear_05A824`, `SpriteSubsystem_Reset_05A88A`,
//! `VRAM_FixAutoclear_Reset_05a9ba`, `Vblank_FlushSpriteQueue_05c9d6`.

use super::{dec_to_zero, fill};
use crate::cycles::{branch, dbra, dbra_step};
use crate::layout::{hw, palette as P, sprites as S};
use crate::mem::{Machine, Memory};

/// Clears the palette copy and restarts the sprite table. Original:
/// `Pal_ShadowClearAll_01379a` (goes on in `SpriteTable_Init256`).
pub fn clear_palettes(m: &mut impl Memory) {
    m.spend(28 + P::COUNT * 96 + dbra(P::COUNT) + 16 + 8);
    fill(m, P::SHADOW, P::COUNT * P::SIZE, 0);
    m.write_u8(P::FADE_STEP, 0);
    init_sprite_table(m);
}

/// All sprite entries free and the stack of free indices full. Original:
/// `SpriteTable_Init256_0526b8` (goes on in `Pubcleaner_10A2Cx`).
pub fn init_sprite_table(m: &mut impl Memory) {
    m.spend(28 + S::COUNT * 100 + dbra(S::COUNT) + 48 + u32::from(S::FREE_COUNT) * 12 + dbra(u32::from(S::FREE_COUNT)) + 68);
    for i in 0..S::COUNT {
        let e = S::TABLE + i * S::SIZE;
        m.write_u16(e, S::FREE_MARK);
        fill(m, e + 2, S::SIZE - 2, 0);
    }
    m.write_u16(S::FREE_TOP, S::FREE_COUNT);
    for i in 0..S::FREE_COUNT {
        m.write_u8(S::FREE_STACK + u32::from(i), i as u8);
    }
    for a in S::STATE_WORDS {
        m.write_u16(a, 0);
    }
    for a in S::STATE_BYTES {
        m.write_u8(a, 0);
    }
    clear_palette_state(m);
}

/// Original: `Pubcleaner_10A2Cx_052712`.
pub fn clear_palette_state(m: &mut impl Memory) {
    m.spend(116);
    for a in P::STATE_BYTES {
        m.write_u8(a, 0);
    }
}

/// Copies colours 1..15 of palette `i` to the hardware and unmarks it: `clr`,
/// `gap` (the `addq` in one of the two copies), one `move.w` and seven
/// `move.l`, each write followed by its time.
fn flush_palette(m: &mut impl Memory, i: u32, gap: u32) {
    let src = P::SHADOW + i * P::SIZE;
    let dst = hw::PALETTE_RAM + i * P::SIZE;
    m.write_u16(src, 0);
    m.spend(8 + gap);
    let c = m.read_u16(src + 2);
    m.write_u16(dst + 2, c);
    m.spend(12);
    for k in (4..P::SIZE).step_by(4) {
        let c = m.read_u32(src + k);
        m.write_u32(dst + k, c);
        m.spend(20);
    }
}

/// Vblank: copies out the modified palettes and makes the pending bank changes.
/// Original: `Pal_FlushDirtyToHW_0137c6`.
pub fn flush_palettes(m: &mut impl Memory) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    m.spend(16);
    if m.read_u8(P::ANY_DIRTY) != 0 {
        m.spend(BN);
        m.write_u8(hw::PAL_BANK1, 1);
        m.spend(16 + 20 + 4 + 4 + 4);
        for i in 0..P::SCANNED {
            // `tst.w`; unchanged, `adda` ×2; changed, the copy (8 `move`) and
            // `bra`; and the `dbra` (14 on the last turn).
            let dirty = m.read_u16(P::SHADOW + i * P::SIZE) != 0;
            let dbra = dbra_step(i, P::SCANNED);
            if dirty {
                m.spend(8 + BT);
                flush_palette(m, i, 8);
                m.spend(10 + dbra);
            } else {
                m.spend(8 + BN + 8 + 8 + dbra);
            }
        }
        m.spend(20 + 12);
        if m.read_u16(P::SHADOW + P::BACKDROP * P::SIZE) != 0 {
            m.spend(BN + 8 + 4 + 8);
            flush_palette(m, P::BACKDROP, 0);
        } else {
            m.spend(BT);
        }
    } else {
        m.spend(BT);
    }
    m.spend(16);
    if m.read_u8(P::BANK_SWAP_ACTIVE) != 0 {
        m.spend(BT);
        m.write_u8(hw::PAL_BANK0, 1);
        m.spend(16);
        dec_to_zero(m, P::BANK_SWAP_ACTIVE);
        m.spend(16 + RTS);
        return;
    }
    m.spend(BN + 16);
    if m.read_u8(P::BANK_SWAP_PENDING) != 0 {
        m.spend(BN + 16 + 16);
        dec_to_zero(m, P::BANK_SWAP_PENDING);
        m.write_u8(P::BANK_SWAP_ACTIVE, 1);
    } else {
        m.spend(BT);
    }
    m.write_u8(hw::PAL_BANK1, 1);
    m.spend(16 + RTS);
}

/// Clears the fix layer and the sprites in VRAM and restarts the renderer.
/// Original: `VRAM_FixLayerAutoclear_05A824` (goes on in
/// `SpriteSubsystem_Reset`).
pub fn clear_vram(m: &mut impl Memory) {
    m.spend(4);
    m.write_u16(hw::VRAM_MOD, 1);
    m.spend(16);
    m.write_u16(hw::VRAM_ADDR, S::VRAM_FIX_CLEAR);
    m.spend(16 + 4 + 4);
    for k in 0..S::VRAM_FIX_CLEAR_WORDS {
        m.write_u16(hw::VRAM_RW, 0);
        m.spend(8 + 4 + dbra_step(k, S::VRAM_FIX_CLEAR_WORDS));
    }
    m.spend(8);
    m.write_u16(hw::VRAM_MOD, 1);
    m.spend(16);
    m.write_u16(hw::VRAM_ADDR, 0);
    m.spend(16 + 4 + 4);
    // Each turn writes two words, with two `nop` before each.
    let loops = S::VRAM_SCB1_CLEAR_WORDS / 2;
    for k in 0..loops {
        for _ in 0..2 {
            m.spend(8);
            m.write_u16(hw::VRAM_RW, 0);
            m.spend(8);
        }
        m.spend(dbra_step(k, loops));
    }
    m.spend(48);
    for a in S::FIX_STATE {
        m.write_u16(a, 0);
    }
    reset_sprite_queues(m);
}

/// Original: `SpriteSubsystem_Reset_05A88A`.
pub fn reset_sprite_queues(m: &mut impl Memory) {
    m.spend(152);
    m.write_u8(S::FLUSH_PENDING, 0);
    for a in S::QUEUE_DONE {
        m.write_u16(a, 0);
    }
    for q in S::QUEUES {
        m.write_u8(q + S::QUEUE_ACTIVE, 0);
        m.write_u16(q + S::QUEUE_LIMIT, 0xFFFF);
    }
}

/// Releases a reference to sprite entry `i`; if it was the last one, the entry
/// becomes free and its index goes back to the free ring. Original:
/// `PalSlot_Release_002bc4`.
pub fn release_entry(m: &mut impl Memory, i: u16) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    // `movem`, index, `lsl #5`, `lea`, `subq` of the references.
    m.spend(20 + 4 + 16 + 20 + 14);
    // Like the original (`lsl.w` and signed index): with `$FFFF` (task without
    // an entry) it falls right before the table.
    let e = S::TABLE.wrapping_add_signed(i32::from((i << 5) as i16));
    let refs = m.read_u16(e + S::ENTRY_REFS).wrapping_sub(1);
    m.write_u16(e + S::ENTRY_REFS, refs);
    if refs != 0 {
        // `bne` to the exit: `movem` + `rts`.
        m.spend(BT + 20 + RTS);
        return;
    }
    // Mark, data, free ring and `cmpi` of the write index.
    m.spend(BN + 14 + 18 + 18 + 14 + 16 + 20 + 8 + 14 + 16 + 20);
    m.write_u8(e, S::RELEASED_MARK);
    m.write_u32(e + S::ENTRY_DATA, 0);
    m.write_u16(e + S::ENTRY_AUX, 0);
    let w = m.read_u16(S::FREE_WRITE);
    m.write_u8(S::FREE_STACK + u32::from(w), i.wrapping_sub(S::FREE_INDEX_BASE) as u8);
    let w = w.wrapping_add(1);
    let wrap = w as i16 >= S::FREE_COUNT as i16;
    // `blt` (or `clr.w` on wrapping), `addq` of the limit, `movem`, `rts`.
    m.spend(if wrap { BN + 16 } else { BT } + 16 + 20 + RTS);
    m.write_u16(S::FREE_WRITE, if wrap { 0 } else { w });
    super::inc_u16(m, S::FREE_TOP);
}

/// Releases all of task `t`'s sprite entries, from last to first. Original:
/// `Entity_FlushSlotHistory_013600`.
pub fn release_task_entries(m: &mut impl Memory, t: u32) {
    use crate::layout::task as T;
    use crate::cycles::{BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
    loop {
        let n = m.read_u16(t + T::PAL_SLOT_COUNT);
        if n == 0 {
            // `tst.w`, `beq` to the exit, `rts`.
            m.spend(12 + BT + RTS);
            return;
        }
        // `tst.w`, `beq`, `subq`, index, reading and clearing the entry,
        // `jsr PalSlot_Release` and `bra` to the start.
        m.spend(12 + BN + 12 + 12 + 4 + 14 + 14 + JSR + BRA);
        let n = n - 1;
        m.write_u16(t + T::PAL_SLOT_COUNT, n);
        let slot = t + T::PAL_SLOTS + u32::from(n) * 2;
        let i = m.read_u16(slot);
        m.write_u16(slot, 0);
        release_entry(m, i);
    }
}

/// Loads a list of fixed entries from the ROM (see `sprites::LOW_LIST`).
/// Returns where its end mark is.
fn load_entries(m: &mut impl Memory, list: u32, first: u32, data: u32) -> u32 {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, RTS};
    let mut a = list;
    loop {
        let w = m.read_u16(a);
        if w == S::LIST_END {
            m.spend(8 + 8 + BT + RTS);
            return a;
        }
        // Index check: each of the two lists has its own.
        let check = if first != 0 {
            8 + BN + 8 + BN + 8
        } else if w & 0xFF == 0xFF {
            8 + BT
        } else {
            8 + BN + 8 + BN
        };
        m.spend(8 + 8 + BN + 8 + check + 16 + 20 + 12 + 8);
        let i = u32::from(w & 0xFF) + first;
        let e = S::TABLE + i * S::SIZE;
        let gfx = m.read_u16(a + 2);
        if gfx == S::LIST_END {
            m.spend(BT + 14 + 14 + 8 + BRA);
            m.write_u16(e + S::ENTRY_REFS, 0);
            m.write_u8(e, S::EMPTY_MARK);
        } else {
            m.spend(BN + 8 + 18 + 20 + 4 + 18 + 14 + 18 + 18 + 8 + BRA);
            m.write_u32(e + S::ENTRY_DATA, u32::from(gfx) * 64 + data);
            m.write_u16(e + S::ENTRY_REFS, 1);
            m.write_u8(e, (w >> 8) as u8 | 1);
        }
        a += 4;
    }
}

/// Original: `$002AEC` (low list) and `PalSlot_LoadListHi_002b58` (high).
pub fn load_low_entries(m: &mut impl Memory, list: u32) -> u32 {
    load_entries(m, list, S::LOW_LIST_FIRST, S::LOW_LIST_DATA)
}
pub fn load_high_entries(m: &mut impl Memory, list: u32) -> u32 {
    load_entries(m, list, 0, S::HIGH_LIST_DATA)
}

/// Starts animating the palette of entry `i` from step `first`: `len` frames
/// per step, in mode `mode`. Original: `$002C30`.
pub fn start_entry_anim(m: &mut impl Memory, i: u16, first: u16, len: u16, mode: u8) {
    m.spend(20);
    start_entry_anim_in(m, i, first, len, mode, S::ANIM_DATA);
}

/// Like [`start_entry_anim`], with the steps in the table of the high entries.
/// Original: `$002C26`.
pub fn start_high_entry_anim(m: &mut impl Memory, i: u16, first: u16, len: u16, mode: u8) {
    m.spend(30);
    start_entry_anim_in(m, i, first, len, mode, S::HIGH_LIST_DATA);
}

/// Script command: [`start_high_entry_anim`] with entry, first step and length
/// read from `args`, in mode 1. Returns `(i, first, len)`. Original:
/// `Sprite_SetupSlotFromTableA_Thunk_052756`.
pub fn start_high_entry_anim_args(m: &mut impl Memory, args: u32) -> (u16, u16, u16) {
    m.spend(68);
    let i = m.read_u16(args);
    let first = m.read_u16(args + 2);
    let len = m.read_u16(args + 4);
    start_high_entry_anim(m, i, first, len, 1);
    (i, first, len)
}

fn start_entry_anim_in(m: &mut impl Memory, i: u16, first: u16, len: u16, mode: u8, data: u32) {
    m.spend(174);
    let e = S::TABLE + u32::from(i.wrapping_shl(5));
    m.write_u32(e + S::ENTRY_ANIM_DATA, u32::from(first) * 64 + data);
    m.write_u16(e + S::ENTRY_ANIM_LEN, len);
    m.write_u16(e + S::ENTRY_ANIM_LEFT, len);
    m.write_u8(e + S::ENTRY_ANIM_STEP, 0);
    m.write_u8(e + S::ENTRY_ANIM_MODE, mode);
    let f = m.read_u8(e);
    m.write_u8(e, f | S::ANIMATING);
}

/// Fixed sprite entries of all the scenes. Original:
/// `Task_InstallBootSlots_001da4`.
pub fn load_fixed_entries(m: &mut impl Memory) {
    m.spend(56);
    load_low_entries(m, S::LOW_LIST);
    load_high_entries(m, S::HIGH_LIST);
}

/// Hides hardware sprites `from..=to` (SCB3 = 0). Original:
/// `SpriteRange_DisableAll_01399C`.
pub fn hide_sprites(m: &mut impl Memory, from: u16, to: u16) {
    m.spend(8 + 8 + 4);
    m.write_u16(hw::VRAM_MOD, 0);
    let (from, to) = (from.wrapping_add(S::VRAM_SCB3_FIRST), to.wrapping_add(S::VRAM_SCB3_FIRST));
    m.spend(16 + 4);
    let mut a = from;
    loop {
        m.write_u16(hw::VRAM_ADDR, a);
        m.write_u16(hw::VRAM_RW, 0);
        a = a.wrapping_add(1);
        m.spend(28);
        if !branch(m, a <= to) {
            m.spend(crate::cycles::RTS);
            return;
        }
    }
}

/// Shares out the hardware sprites: the game's start at `first`, `top` are
/// reserved at the end and `bottom` before them; hides them all. Original:
/// `Scratch_Alloc_01390E` (d0, d2, d1).
pub fn split_sprites(m: &mut impl Memory, first: u16, top: u16, bottom: u16) {
    m.spend(148);
    reset_sprite_queues(m);
    for a in S::BAND_CLEAR {
        m.write_u16(a, 0);
    }
    m.write_u16(S::BAND_FIRST, first);
    let end = S::BAND_TOTAL.wrapping_sub(top);
    m.write_u16(S::BAND_END, end);
    let split = end.wrapping_sub(bottom);
    for a in S::BAND_SPLIT {
        m.write_u16(a, split);
    }
    hide_sprites(m, 0, S::BAND_TOTAL - 1);
    m.spend(crate::cycles::RTS);
}

/// All the sprites for the game. Original: `Scratch_AllocZero_001e1c`.
pub fn reset_sprites(m: &mut impl Memory) {
    m.spend(20);
    split_sprites(m, 0, 0, 0);
}

/// Starts an empty drawing frame. Original: `VRAM_FixAutoclear_Reset_05a9ba`.
pub fn begin_draw_frame(m: &mut impl Machine) {
    m.spend(88);
    m.write_u8(S::FLUSH_PENDING, 0);
    m.write_u16(S::DRAW_COUNT, 0);
    m.write_u16(S::QUEUE_FILL[0], 0);
    m.write_u16(S::QUEUE_FILL[1], S::DRAW_LIST_SECOND as u16);
    // The original leaves a5 pointing at the renderer's variables.
    let mut r = m.regs();
    r.a[5] = S::RENDER_BASE;
    m.set_regs(r);
}

/// Vblank: if there are sprites ready, copies both draw queues to VRAM.
/// Original: `Vblank_FlushSpriteQueue_05c9d6`.
pub fn flush_sprite_queues(m: &mut impl Machine) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, RTS};
    if m.read_u8(S::FLUSH_PENDING) == 0 {
        m.spend(16 + BT + RTS);
        return;
    }
    m.spend(16 + BN);
    m.write_u8(S::FLUSH_PENDING, 0);
    for k in 0..2 {
        let fill = u32::from(m.read_u16(S::QUEUE_FILL[k]));
        let (start, end) = if k == 0 {
            (S::DRAW_LIST, S::DRAW_LIST + fill)
        } else {
            (S::DRAW_LIST + fill, S::DRAW_LIST + S::DRAW_LIST_SECOND)
        };
        // Preparing the queue and `bsr`.
        m.spend(if k == 0 { 16 + 20 + 20 + 16 + 16 + 12 + 4 + 8 } else { 16 + 16 + 16 + 12 + 8 } + BSR);
        super::render::render_scb234(m, S::QUEUES[k], start, end);
        let done = m.read_u16(S::QUEUES[k] + S::QUEUE_RESULT);
        m.write_u16(S::QUEUE_DONE[k], done);
        m.spend(20);
    }
    m.spend(RTS);
}
