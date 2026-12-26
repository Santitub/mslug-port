//! Script selector of the message scene's test mode: picks one of the 16 scene
//! lists (`TABLE`) by the index stored on the card, runs it and, on return,
//! shows its label on the fix layer; B goes to the next label and A launches
//! the chosen list again.
//!
//! Original: `BootScr_MsgSelect_Dispatch_001452` (and its sub-entries `$0014AE`
//! / `$0014C4`), `BootMsg_AdvanceIndex_0014dc`, `BootMsg_DrawRow_0014f4`
//! (`asm/boot/boot_script_sound_palslots_000400.s`),
//! `MemCard_CopySlotFlag_051696` and `Fix_DrawMessageRow_05eae4`.

use crate::cycles::{branch, taken, BRA, BSR, JSR, RTS};
use super::{hud, inc_u16, rng, script, video};
use crate::entity::PlayerId;
use crate::input::{self, Buttons, Edge};
use crate::layout::{bios, msg_select as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Selector entry. Original: `BootScr_MsgSelect_Dispatch_001452`.
pub fn select(m: &mut impl Machine) -> Flow {
    m.spend(92);
    inc_u16(m, L::SEED_COUNTER);
    let seed = m.read_u16(L::SEED_COUNTER);
    rng::seed(m, seed);
    copy_saved_index(m);
    // Not in the original: starting on another mission (`crate::boot`).
    if let Some(n) = crate::boot::get().mission() {
        m.write_u8(L::INDEX, n);
    }
    let over = m.read_u8(L::INDEX) >= L::FIRST_LIMIT;
    if taken(m, over, 16) {
        m.write_u8(L::INDEX, L::FIRST_LIMIT - 1);
    }
    run_selected(m)
}

/// Launches the list of the current index (out of range: 0). Original:
/// `$001482` (inside `BootScr_MsgSelect_Dispatch_001452`).
pub fn run_selected(m: &mut impl Machine) -> Flow {
    m.spend(24);
    let over = m.read_u8(L::INDEX) >= L::COUNT;
    if taken(m, over, 20) {
        m.write_u8(L::INDEX, 0);
    }
    m.spend(80);
    let e = entry(m);
    let list = m.read_u32(e);
    let t = m.task_register();
    m.write_u32(t + T::SCRIPT_CURSOR, list);
    script::dispatch(m)
}

fn entry(m: &mut impl Memory) -> u32 {
    L::TABLE + u32::from(m.read_u8(L::INDEX)) * L::ENTRY_LEN
}

/// Copies the stored index. Original: `MemCard_CopySlotFlag_051696`.
pub fn copy_saved_index(m: &mut impl Memory) {
    m.spend(48);
    let v = m.read_u8(L::SAVED_INDEX);
    m.write_u8(L::INDEX, v);
}

/// Return from the list: clears the fix layer and shows the first label.
/// Original: sub-entry `$0014AE`.
pub fn show(m: &mut impl Machine) -> Flow {
    m.spend(16 + JSR);
    m.write_u8(L::INDEX, 0);
    m.call(bios::FIX_CLEAR);
    m.spend(BSR);
    draw_row(m);
    m.spend(BRA);
    script::next(m)
}

/// B: next label; A: launches the chosen list. Original: sub-entry `$0014C4`.
pub fn browse(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let b = input::player_pad_pressed(m, PlayerId::P1, Buttons::B, Edge::Pressed);
    if taken(m, b, 18) {
        advance(m);
    }
    m.spend(16);
    let a = input::player_pad_pressed(m, PlayerId::P1, Buttons::A, Edge::Pressed);
    if branch(m, a) {
        return run_selected(m);
    }
    m.spend(16);
    Flow::Return
}

/// Next index (modulo 16) and its label. Original:
/// `BootMsg_AdvanceIndex_0014dc`.
pub fn advance(m: &mut impl Memory) {
    m.spend(28);
    let i = m.read_u8(L::INDEX).wrapping_add(1);
    taken(m, i >= L::COUNT, 4);
    m.spend(16);
    m.write_u8(L::INDEX, if i >= L::COUNT { 0 } else { i });
    draw_row(m);
}

/// Label of the current index; entries without a label are skipped. Original:
/// `BootMsg_DrawRow_0014f4`.
pub fn draw_row(m: &mut impl Memory) {
    m.spend(66);
    let e = entry(m);
    let text = m.read_u32(e + L::TEXT);
    if branch(m, text & 0x8000_0000 != 0) {
        return advance(m);
    }
    m.spend(24);
    let row = m.read_u8(text);
    draw_message_row(m, row);
}

/// Draws label row `row` (palette included). Original:
/// `Fix_DrawMessageRow_05eae4`.
pub fn draw_message_row(m: &mut impl Memory, row: u8) {
    m.spend(16 + JSR);
    video::load_high_entries(m, L::ROW_PALETTE);
    m.spend(58);
    let mut at = L::ROW_ORIGIN;
    let mut p = m.read_u32(L::ROWS + u32::from(row) * 4);
    loop {
        m.spend(16);
        let g = m.read_u16(p);
        if branch(m, g == L::ROW_END) {
            break;
        }
        m.spend(52);
        hud::fill_tiles(m, at, (g | L::TILE_BANK) & L::TILE_MASK, 2, 2);
        m.spend(46);
        p += 2;
        at = at.wrapping_add(L::ROW_STEP);
    }
    m.spend(16 + JSR);
    let (i, first, len, mode) = L::ROW_PALETTE_ANIM;
    video::start_high_entry_anim(m, i, first, len, mode);
    m.spend(RTS);
}
