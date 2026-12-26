//! Icons of the game manual: child tasks created by `manual::start`.
//!
//! - The **base** (the joystick) changes script by the direction the
//!   demonstration holds (low nibble of the parent's byte `+$92`).
//! - Four **slots** (buttons A–D): sink when their bit is pressed in `+$93` and
//!   come back when released in `+$92`; each has a "lit" child that only
//!   animates.
//! - The text **anchor** picks the language from the BIOS and sets up the text
//!   cursor; its loop writes the page asked by the parent character by
//!   character (with codes to erase, break lines and release the anchor or the
//!   Slug) and leaves on the right.
//! Original: `Icon_Base_08c2b8` … `Icon_Anchor_Init_08c5b2`, `$0267E2`,
//! `Icon_Anchor_Run_08c678`, `Anim_ScriptStepFix_A_08bce6`,
//! `Anim_ScriptStepFix_B_08be28`, `Font_TileWithPal_047872`.

use super::{anim, hits, hud, items, motion, slug, tasks};
use crate::cycles::{branch, taken, JSR, RTS};
use crate::layout::hw;
use crate::layout::{manual_icons as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

/// Attributes, graphics, script and position; common to all the icons.
fn place(m: &mut impl Memory, t: u32, attr: u16, gfx: u16, script: u32, pos: (u16, u16)) {
    m.write_u16(t + L::ATTR, attr);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | L::FLAGS_12_SET);
    anim::alloc_entry(m, t, gfx);
    anim::start(m, t, script);
    m.write_u16(t + L::X, pos.0);
    m.write_u16(t + L::Y, pos.1);
    m.write_u16(t + L::Z, 0);
}

/// Setup of the base and first pass of its loop. Original: `Icon_Base_08c2b8`.
pub fn base(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    place(m, t, L::ATTR_ICON, L::BASE_GFX, L::BASE_ANIM, (L::BASE_X, L::ROW_Y));
    m.write_u32(t + T::HANDLER, L::BASE_RUN);
    base_run(m)
}

/// Every frame: if the parent's direction has a script, restarts it; and
/// animates. Original: `$08C2F0` (inside `Icon_Base_08c2b8`).
pub fn base_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    let mother = m.read_u32(t + T::OWNER);
    let dir = u32::from(m.read_u8(mother + L::MOTHER_HELD) & 0x0F);
    let script = m.read_u32(L::BASE_TABLE + dir * 4);
    if taken(m, script != L::NO_ANIM, 16) {
        anim::start(m, t, script);
    }
    animate(m)
}

/// Setup of slot `k` (0–3): its lit child and its bit. The fourth first erases
/// a piece of the fix layer and enters the loop at once; the others only
/// animate this frame. Original: `Icon_Slot1_08c322` … `Icon_Slot4_08c436`.
pub fn slot(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    let (_, gfx, x, lit, _, bit) = L::SLOTS[k];
    if k == 3 {
        m.spend(4 + 4 + 4 + 4 + JSR);
        let (at, ch, cols, rows) = L::SLOT4_TILES;
        hud::fill_tiles(m, at, ch, cols, rows);
    }
    // The first three end in their own `anim::step` + `rts`.
    m.spend(220);
    place(m, t, L::ATTR_ICON, gfx, L::SLOT_ANIM, (x, L::ROW_Y));
    let child = tasks::spawn(m, lit, t);
    anim::copy_sprite_pos(m, t, child);
    m.write_u8(t + L::SLOT_BIT, bit);
    m.write_u16(t + L::SLOT_DOWN, 0);
    m.write_u32(t + T::HANDLER, L::SLOT_RUN);
    if k == 3 {
        slot_run(m)
    } else {
        animate(m)
    }
}

/// Every frame of a slot: sinks when its button is pressed and comes back on
/// release. Original: `Icon_Slot_Run_08c4a0` + `Icon_Slot_Tail_08c4ca`.
pub fn slot_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    let bit = m.read_u8(t + L::SLOT_BIT);
    let mother = m.read_u32(t + T::OWNER);
    let pressed = m.read_u8(mother + L::MOTHER_NEW) & bit != 0;
    if taken(m, pressed, 80 - 32) {
        // Just pressed: pressed script and nothing else this frame.
        m.write_u16(t + L::SLOT_DOWN, 1);
        anim::start(m, t, L::SLOT_PRESSED);
    } else {
        m.spend(24);
        let released = m.read_u8(mother + L::MOTHER_HELD) & bit == 0;
        if taken(m, released, 16) {
            let down = m.read_u16(t + L::SLOT_DOWN) == 1;
            if taken(m, down, 48) {
                m.write_u16(t + L::SLOT_DOWN, 0);
                anim::start(m, t, L::SLOT_RELEASED);
            }
        }
    }
    animate(m)
}

/// Setup of the lit version of slot `k` (inherits the parent's position).
/// Original: `Icon_Slot1_Lit_08c4fa` … `Icon_Slot4_Lit_08c57e`.
pub fn slot_lit(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(122);
    let (_, gfx, _, _, script, _) = L::SLOTS[k];
    m.write_u16(t + L::ATTR, L::ATTR_ICON);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | L::FLAGS_12_SET);
    anim::alloc_entry(m, t, gfx);
    anim::start(m, t, script);
    m.write_u32(t + T::HANDLER, L::LIT_RUN);
    animate(m)
}

/// Only animates. Original: `$08C5AA` (and the endings `$08C31A`, `$08C4F2`).
pub fn animate(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Language of the text from the BIOS: Japan → Japanese; Europe → the chosen
/// language (English, Portuguese or Spanish; `None` if another, and the
/// original leaves the field alone); the rest → English.
pub fn language(m: &mut impl Memory) -> Option<u8> {
    let region = m.read_u8(L::BIOS_REGION);
    if taken(m, region == L::REGION_JAPAN, 22) {
        return Some(L::LANG_JP);
    }
    m.spend(20);
    if !taken(m, region == L::REGION_EUROPE, 24 + 8 + 8 + 10) {
        m.spend(12);
        return Some(L::LANG_EN);
    }
    let choice = m.read_u8(L::BIOS_LANGUAGE);
    let mut lang = None;
    for (k, l) in [(2, L::LANG_ES), (1, L::LANG_PT), (0, L::LANG_EN)] {
        if taken(m, choice == k, 12) {
            lang = Some(l);
        }
    }
    lang
}

/// Setup of the text anchor: language, sprite, zero movement and text cursor at
/// the start. Original: `Icon_Anchor_Init_08c5b2`.
pub fn anchor(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 272);
    m.write_u16(t + L::ATTR, L::ATTR_ANCHOR);
    if let Some(lang) = language(m) {
        m.write_u8(t + L::LANGUAGE, lang);
    }
    anim::alloc_entry(m, t, L::ANCHOR_GFX);
    anim::start(m, t, L::ANCHOR_ANIM);
    m.write_u16(t + L::X, L::ANCHOR_POS.0);
    m.write_u16(t + L::Y, L::ANCHOR_POS.1);
    m.write_u16(t + L::Z, 0);
    stop_motion(m, t);
    m.write_u32(t + L::MOVE_FIELD, 0);
    m.write_u32(t + L::TEXT_AT, L::TEXT_AT_INIT);
    m.write_u16(t + L::TEXT_TIMER, 0);
    m.write_u16(t + L::TEXT_CHAR, 0);
    m.write_u32(t + L::TEXT_OFFSET, 0);
    m.write_u32(t + L::TEXT_SCRIPT, L::TEXT_FIRST);
    m.write_u16(t + L::TEXT_PAGE, 0);
    m.write_u32(t + T::HANDLER, L::ANCHOR_RUN);
    Flow::Return
}

/// Anchor loop: if the parent asks for another page, loads it; writes the text,
/// advances (without resting on ground), animates and leaves on passing
/// `EXIT_X`. `at` = column and row the original leaves if it does not look at
/// the map. Original: `Icon_Anchor_Run_08c678`.
pub fn anchor_run(m: &mut impl Machine, at: (u16, u16)) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let o = m.read_u32(t + T::OWNER);
    let page = m.read_u16(o + L::TEXT_PAGE);
    if taken(m, page != 0, 28) {
        let lang = m.read_u8(t + L::LANGUAGE);
        let same = page == m.read_u16(t + L::TEXT_PAGE);
        if !branch(m, same) {
            m.spend(28 + 96);
            if !taken(m, lang == L::LANG_JP, 30) {
                for k in [3, 2, 1] {
                    m.spend(16);
                    taken(m, lang == k, 20);
                }
            }
            m.write_u16(t + L::TEXT_PAGE, page);
            let e = L::TEXT_PAGES[usize::from(lang & 3)] + u32::from(page) * 8;
            let script = m.read_u32(e);
            let pos = m.read_u32(e + 4);
            m.write_u32(t + L::TEXT_SCRIPT, script);
            m.write_u32(t + L::TEXT_AT, pos);
            m.write_u32(t + L::TEXT_OFFSET, 0);
            m.write_u16(t + L::TEXT_TIMER, 0);
        }
        m.spend(16);
        let c = if branch(m, lang != L::LANG_JP) { 16 } else { 26 };
        m.spend(c);
        write_text(m, t, lang == L::LANG_JP);
    }
    m.spend(48);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
    let inside = m.read_u16(t + L::X) <= L::EXIT_X;
    if branch(m, inside) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Anchor released at the end of the tutorial: enters from the right going left
/// with its attack box. Original: `Icon_Anchor_Drop_08c730`.
pub fn drop(m: &mut impl Machine, at: (u16, u16)) -> Flow {
    let t = m.task_register();
    m.spend(200);
    m.write_u16(t + L::X, L::DROP_POS.0);
    m.write_u16(t + L::Y, L::DROP_POS.1);
    anim::alloc_entry(m, t, L::DROP_GFX);
    m.write_u16(t + L::ATTR, L::ATTR_ANCHOR);
    stop_motion(m, t);
    m.write_u16(t + L::VEL_X, L::DROP_VEL);
    anim::start(m, t, L::DROP_ANIM);
    m.write_u32(t + L::ATTACKS, L::DROP_ATTACKS);
    slug::clear_flags13(m, t);
    m.write_u32(t + T::HANDLER, L::DROP_RUN);
    drop_run(m, at)
}

/// Advances; on hitting something or leaving the screen, leaves an explosion
/// and goes. Original: `Icon_Anchor_Drop_08c730__L08c77a`.
pub fn drop_run(m: &mut impl Machine, at: (u16, u16)) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::step(m, t);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    hits::run_attack_list(m, t);
    let hit = m.read_u8(t + T::FLAGS2) & L::DROP_HIT != 0;
    if !branch(m, hit) {
        m.spend(40);
        let out = items::out_of_view_seen(m, t, Some(L::DROP_MARGINS));
        if branch(m, !out) {
            m.spend(16);
            return Flow::Return;
        }
    }
    m.spend(60);
    let c = tasks::spawn(m, L::DROP_FX, t);
    anim::copy_sprite_pos(m, t, c);
    tasks::finish(m)
}

/// One frame of the text: when the current entry's duration is over processes
/// the next ones up to one with a duration. Returns whether the script had
/// already ended. Original: `Anim_ScriptStepFix_A_08bce6` (Japanese) and
/// `Anim_ScriptStepFix_B_08be28` (rest; after erasing or releasing something it
/// goes on as the Japanese one, like the original).
pub fn write_text(m: &mut impl Memory, t: u32, japanese: bool) -> bool {
    let timer = m.read_u16(t + L::TEXT_TIMER);
    m.spend(16);
    if branch(m, timer == L::TEXT_END) {
        m.spend(20 + 16);
        return true;
    }
    let timer = timer.wrapping_sub(1);
    m.write_u16(t + L::TEXT_TIMER, timer);
    m.spend(28);
    if branch(m, (timer as i16) > 0) {
        m.spend(30 + 16);
        return false;
    }
    let mut japanese = japanese;
    loop {
        let e = m.read_u32(t + L::TEXT_SCRIPT).wrapping_add(m.read_u32(t + L::TEXT_OFFSET));
        let timer = m.read_u16(e);
        m.write_u16(t + L::TEXT_TIMER, timer);
        m.spend(68);
        if branch(m, timer == L::TEXT_END) {
            m.spend(30 + 16);
            return false;
        }
        let code = m.read_u16(e + L::ENTRY_CODE);
        m.write_u16(t + L::TEXT_CHAR, code);
        let script = m.read_u32(e + L::ENTRY_ANIM);
        m.spend(40);
        if taken(m, script != 0, 32) {
            anim::start(m, t, script);
        }
        for c in [L::CODE_CLEAR, L::CODE_NEWLINE, L::CODE_DROP, L::CODE_SLUG, L::CODE_NONE] {
            m.spend(16);
            if !branch(m, code != c) {
                break;
            }
        }
        m.spend(match code {
            L::CODE_CLEAR => 32,
            L::CODE_DROP => 42,
            L::CODE_NEWLINE => if japanese { 26 } else { 66 },
            L::CODE_SLUG => 82,
            L::CODE_NONE => 10,
            _ => if japanese { 68 + 8 + 8 + 8 + 28 } else { 64 },
        });
        match code {
            L::CODE_CLEAR => {
                let (at, ch, cols, rows) = L::CLEAR_RECT;
                hud::fill_rect(m, at, ch, cols, rows);
                m.spend(10);
                japanese = true;
            }
            L::CODE_DROP => {
                tasks::spawn(m, L::DROP_TASK, t);
                japanese = true;
            }
            L::CODE_SLUG => {
                let s = tasks::spawn(m, L::SLUG_TASK, t);
                m.write_u16(s + L::X, L::SLUG_POS.0);
                m.write_u16(s + L::Y, L::SLUG_POS.1);
                m.write_u8(s + L::SLUG_KIND, L::SLUG_KIND_MANUAL);
                japanese = true;
            }
            L::CODE_NONE => {}
            L::CODE_NEWLINE if japanese => m.write_u32(t + L::TEXT_AT, L::JP_NEWLINE),
            L::CODE_NEWLINE => {
                let at = m.read_u32(t + L::TEXT_AT);
                m.write_u32(t + L::TEXT_AT, (at & L::LATIN_NEWLINE_MASK) + L::LATIN_NEWLINE_ADD);
            }
            _ if japanese => {
                let at = m.read_u32(t + L::TEXT_AT);
                m.write_u32(t + L::TEXT_AT, at.wrapping_add(L::JP_STEP));
                let block = code & L::JP_BLOCK_MASK;
                let mut alt = false;
                for b in L::JP_ALT_BLOCKS {
                    alt |= taken(m, block == b, 4);
                }
                alt |= taken(m, block >= L::JP_ALT_FROM, 4);
                let pal = if alt { L::JP_PALETTE_ALT } else { L::JP_PALETTE };
                glyph(m, at as u16, code, pal);
            }
            _ => {
                let at = m.read_u32(t + L::TEXT_AT) as u16;
                let v = m.read_u32(t + L::TEXT_AT).wrapping_add(L::LATIN_STEP);
                m.write_u32(t + L::TEXT_AT, v);
                let ch = code | L::LATIN_ATTR;
                put(m, at, ch);
                m.spend(20 + 16);
                if taken(m, code == L::ACCENT_ABOVE, 16) {
                    put(m, at.wrapping_add(1), ch.wrapping_add(L::ACCENT_TILE));
                    m.spend(30);
                } else {
                    m.spend(16);
                    if taken(m, code >= *L::ACCENTS_BELOW.start(), 16) && taken(m, code <= *L::ACCENTS_BELOW.end(), 16) {
                        put(m, at.wrapping_sub(1), ch.wrapping_sub(L::ACCENT_TILE));
                        m.spend(30);
                    }
                }
            }
        }
        m.spend(26);
        let off = m.read_u32(t + L::TEXT_OFFSET).wrapping_add(L::ENTRY_SIZE);
        m.write_u32(t + L::TEXT_OFFSET, off);
    }
}

fn put(m: &mut impl Memory, at: u16, ch: u16) {
    m.write_u16(hw::VRAM_ADDR, at);
    m.write_u16(hw::VRAM_RW, ch);
}

/// 2×2 character with palette `pal`. Original: `Font_TileWithPal_047872`.
pub fn glyph(m: &mut impl Memory, at: u16, ch: u16, pal: u16) {
    m.spend(22 + 14 + 4 + 4 + 4 + JSR);
    let s = L::GLYPH_SIZE;
    hud::fill_tiles(m, at, ch | (pal << L::PALETTE_SHIFT), s, s);
    m.spend(RTS);
}

/// Original: `$0267E2`.
pub fn stop_motion(m: &mut impl Memory, t: u32) {
    m.spend(68);
    for w in L::MOTION_WORDS {
        m.write_u16(t + w, 0);
    }
    m.write_u32(t + L::MOTION_LONG, 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestRam;

    #[test]
    fn language_follows_bios_region() {
        let mut m = TestRam::default();
        m.write_u8(L::BIOS_REGION, L::REGION_JAPAN);
        assert_eq!(language(&mut m), Some(L::LANG_JP));
        m.write_u8(L::BIOS_REGION, 1);
        assert_eq!(language(&mut m), Some(L::LANG_EN));
        m.write_u8(L::BIOS_REGION, L::REGION_EUROPE);
        m.write_u8(L::BIOS_LANGUAGE, 2);
        assert_eq!(language(&mut m), Some(L::LANG_ES));
        m.write_u8(L::BIOS_LANGUAGE, 7);
        assert_eq!(language(&mut m), None);
    }

    #[test]
    fn stop_motion_clears_speeds() {
        let mut m = TestRam::default();
        let t = 0x10_0500;
        for o in 0x26..0x30 {
            m.write_u8(t + o, 0xAA);
        }
        stop_motion(&mut m, t);
        for o in 0x26..0x30 {
            assert_eq!(m.read_u8(t + o), 0);
        }
    }
}
