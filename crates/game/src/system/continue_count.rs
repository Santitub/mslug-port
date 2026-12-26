//! CONTINUE screen: the big countdown in the centre (9 → 0, with the "CONTINUE"
//! sign and one tick per second; each digit shrinks into place) and the small
//! digits next to each player's "CONTINUE". If the player presses START while
//! able to continue, the digit skips to the next one; when the count ends, they
//! tell their parent.
//!
//! Original: `ContinueDigits_P1P2_Task_0466f6`, `ContinueBig_Init_0467f6`,
//! `ContinueBig_Countdown_046878`, `ContinueBig_ClearAndExit_04692e`,
//! `Continue_IsStart*_04694a…0469e0`
//! (`asm/enemies/vehicles/enemy46_drops_banners_046260.s`), the big characters
//! `$047822`/`$04784C` and `PalSlot_SetBit3_002c66`.

use crate::cycles::{branch, taken, BRA, JMP_ABS, JSR};
use super::{anim, hud, player_hud, sound, tasks};
use crate::layout::{continue_count as L, player_hud as H, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

/// Big (2×2) character of byte `code` with palette `pal`. Original: `$047822`.
pub fn big_glyph(m: &mut impl Memory, at: u16, code: u16, pal: u16) {
    m.spend(120);
    let ch = ((code & L::GLYPH_HIGH) << 5) + L::GLYPH_BASE + ((code & L::GLYPH_LOW) << 1);
    hud::fill_tiles(m, at, ch | (pal << 12), 2, 2);
    m.spend(16);
}

/// Text in big characters (bytes up to `END`). Original:
/// `List_ApplyWithSentinelFF_04784C` (misnamed).
pub fn big_text(m: &mut impl Memory, at: u16, text: u32, pal: u16) {
    m.spend(12);
    let mut at = at;
    let mut p = text;
    loop {
        m.spend(16);
        let c = m.read_u8(p);
        p += 1;
        if branch(m, c == L::END) {
            m.spend(16);
            return;
        }
        m.spend(24);
        big_glyph(m, at, u16::from(c), pal);
        m.spend(26);
        at = at.wrapping_add(L::GLYPH_STEP);
    }
}

/// Entry `k` of the sprite table is not repositioned. Original:
/// `PalSlot_SetBit3_002c66`.
pub fn pin_sprite(m: &mut impl Memory, k: u16) {
    m.spend(70);
    let a = sprite_entry(k);
    let v = m.read_u8(a);
    m.write_u8(a, v | L::SPRITE_FIXED);
}

/// Deshace [`pin_sprite`]. Original: `$002C76`.
pub fn unpin_sprite(m: &mut impl Memory, k: u16) {
    m.spend(70);
    let a = sprite_entry(k);
    let v = m.read_u8(a);
    m.write_u8(a, v & !L::SPRITE_FIXED);
}

/// Entry `k` of the sprite table (signed index, as in the original).
fn sprite_entry(k: u16) -> u32 {
    let off = k.wrapping_mul(L::SPRITE_SIZE) as i16;
    L::SPRITE_TABLE.wrapping_add(off as i32 as u32)
}

/// Is player `p` pressing START while still able to continue? Original:
/// `Continue_IsStartP1_04694a` / `Continue_IsStartP2_04698c` (C).
pub fn start_pressed(m: &mut impl Memory, t: u32, p: usize) -> bool {
    m.spend(20);
    let waiting = m.read_u8(L::BIOS_STATE[p]) == L::WAITING;
    let pressed = branch(m, waiting) && {
        m.spend(16);
        let open = m.read_u16(t + L::DIGIT) <= L::LAST_DIGIT;
        branch(m, open) && {
            m.spend(24);
            let none = m.read_u8(L::PAD_EDGE[p]) & L::START_KEYS == 0;
            !branch(m, none)
        }
    };
    m.spend(36);
    pressed
}

/// Original: `Continue_IsStartAny_0469ce` (C).
pub fn start_any(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    let first = start_pressed(m, t, 0);
    let any = !branch(m, !first) || {
        m.spend(16);
        start_pressed(m, t, 1)
    };
    m.spend(16);
    any
}

/// Advances the count (at once when START is pressed). Returns `None` if the
/// digit stays, `Some(true)` if it changes and `Some(false)` if it has run out
/// (and tells the parent). `clear`: cost of recording the press.
fn count(m: &mut impl Memory, t: u32, pressed: bool, clear: u32) -> Option<bool> {
    if taken(m, pressed, clear) {
        m.write_u16(t + L::TIMER, 0);
    }
    m.spend(28);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if branch(m, n as i16 > 0) {
        return None;
    }
    m.spend(28);
    let d = m.read_u16(t + L::DIGIT).wrapping_sub(1);
    m.write_u16(t + L::DIGIT, d);
    if !branch(m, (d as i16) >= 0) {
        let o = owner(m, t);
        m.write_u8(o + L::OWNER_EXPIRED, 0);
        return Some(false);
    }
    Some(true)
}

// --- large count

/// Original: `ContinueBig_Init_0467f6` (`player` = 0) y `+$A` (1).
pub fn big(m: &mut impl Machine, player: u16) -> Flow {
    let t = m.task_register();
    m.spend(228 + if player == 0 { 22 } else { 12 });
    m.write_u16(t + L::PLAYER, player);
    m.write_u16(t + L::ATTR, L::BIG_ATTR);
    let f = m.read_u8(t + L::FLAGS);
    m.write_u8(t + L::FLAGS, f | L::FIXED_POS);
    anim::alloc_entry(m, t, L::BIG_GFX);
    let k = m.read_u16(t + L::SPRITE);
    pin_sprite(m, k);
    anim::start(m, t, L::BIG_SCRIPT);
    m.write_u16(t + L::X, L::BIG_POS.0);
    m.write_u16(t + L::Y, L::BIG_POS.1);
    m.write_u16(t + L::SUB, 0);
    m.write_u16(t + L::DIGIT, L::START_DIGIT);
    m.write_u16(t + L::TIMER, L::DIGIT_FRAMES);
    m.write_u8(t + L::PRESSED, 0xFF);
    big_text(m, L::SIGN_AT, L::SIGN_TEXT, L::SIGN_PALETTE);
    m.spend(16 + 12 + 4 + JSR);
    set_handler(m, t, L::BIG_RUN);
    sound::play(m, L::TICK_SOUND);
    big_run(m)
}

/// Every frame of the big count. Original: `ContinueBig_Countdown_046878`.
pub fn big_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let o = owner(m, t);
    let active = m.read_u8(o + L::OWNER_ACTIVE) != 0;
    if !branch(m, active) {
        m.spend(10);
        return big_exit(m);
    }
    m.spend(16);
    let pressed = start_any(m, t);
    if pressed {
        m.write_u8(t + L::PRESSED, 0xFF);
    }
    match count(m, t, pressed, 24) {
        Some(false) => {
            m.spend(38);
            return big_exit(m);
        }
        Some(true) => {
            m.spend(108);
            sound::play(m, L::TICK_SOUND);
            m.write_u16(t + L::TIMER, L::DIGIT_FRAMES);
            let d = u32::from(m.read_u16(t + L::DIGIT));
            let script = m.read_u32(L::BIG_DIGITS + d * 4);
            anim::start(m, t, script);
        }
        None => {}
    }
    m.spend(62);
    let timer = m.read_u16(t + L::TIMER);
    let scale = m.read_u8(L::BIG_SCALE + u32::from(timer));
    if !branch(m, (timer as i16) <= L::BIG_SHRINK_FROM) {
        m.spend(16);
        let pressed = m.read_u8(t + L::PRESSED) != 0;
        let s = if branch(m, pressed) {
            m.spend(12 + 10);
            0xFF
        } else {
            m.spend(22 + 10);
            scale
        };
        m.write_u8(t + L::SCALE, s);
    } else {
        m.spend(24);
        m.write_u8(t + L::PRESSED, 0);
        m.write_u8(t + L::SCALE, scale);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Clears the sign and ends. Original: `ContinueBig_ClearAndExit_04692e`.
pub fn big_exit(m: &mut impl Machine) -> Flow {
    m.spend(4 + 20 + 4 + JSR);
    big_text(m, L::SIGN_AT, L::SIGN_CLEAR, L::SIGN_PALETTE);
    m.spend(JMP_ABS);
    tasks::finish(m)
}

// --- small digits

fn small_digit(m: &mut impl Memory, t: u32) {
    m.spend(12 + 12 + 8);
    let at = m.read_u16(t + L::X);
    let ch = m.read_u16(t + L::DIGIT).wrapping_add(L::SMALL_CHAR);
    hud::put_then(m, at, ch, 4 + 8);
    hud::put_then(m, at.wrapping_add(1), ch.wrapping_add(L::SMALL_ROW), 0);
}

/// Original: `ContinueDigits_P1P2_Task_0466f6` (1P) y `+$1E` (2P).
pub fn small(m: &mut impl Machine, p: usize) -> Flow {
    let t = m.task_register();
    m.spend(12 + 4 + 12 + JSR);
    m.write_u16(t + L::PLAYER, p as u16);
    m.write_u16(t + L::X, L::SMALL_AT[p]);
    player_hud::clear_message(m, p);
    m.spend(JSR);
    player_hud::draw_message(m, p, H::TEXT_CONTINUE);
    m.spend(if p == 0 { BRA } else { 24 } + 24);
    m.write_u16(t + L::DIGIT, L::START_DIGIT);
    m.write_u16(t + L::TIMER, L::DIGIT_FRAMES);
    small_digit(m, t);
    set_handler(m, t, L::SMALL_RUN);
    m.spend(16 + 12);
    small_run(m)
}

/// Original: `ContinueDigits_P1P2_Task_0466f6+$78`.
pub fn small_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let o = owner(m, t);
    let active = m.read_u8(o + L::OWNER_ACTIVE) != 0;
    if !branch(m, active) {
        m.spend(8);
        return tasks::finish(m);
    }
    let p = usize::from(m.read_u16(t + L::PLAYER) != 0);
    m.spend(16);
    let cost = if branch(m, p != 0) { 16 } else { 26 };
    m.spend(cost);
    let pressed = start_pressed(m, t, p);
    match count(m, t, pressed, 12) {
        Some(false) => {
            m.spend(36);
            return tasks::finish(m);
        }
        Some(true) => {
            small_digit(m, t);
            m.write_u16(t + L::TIMER, L::DIGIT_FRAMES);
            m.spend(12);
        }
        None => {}
    }
    m.spend(16);
    Flow::Return
}
