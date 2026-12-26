//! Title screen: the logo (four animated sprites), the copyright, the blinking
//! message by the credits and the arcade countdown.
//!
//! Each piece is a child task of the logo's task (a coroutine: the task's
//! routine changes when going from one phase to another).
//!
//! Original: `$091330` and following (called `Continue_*` in the decompilation,
//! but it is the title task created by `AttractHandler_00109C`) and `$052328`
//! (credit state).

use crate::cycles::{branch, taken, BRA, JSR, RTS};
use super::{anim, hud, tasks};
use crate::layout::{bios, bios_ram, credits, title as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

/// First pass of the logo task: it starts on the next one. Original:
/// `TaskTpl_091330`.
pub fn begin(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    m.write_u32(t + T::HANDLER, L::START);
    Flow::Return
}

/// Places the logo task and creates its four sprites (in place).
fn spawn_sprites(m: &mut impl Machine, t: u32) {
    for (handler, ..) in L::SPRITES {
        m.spend(16 + JSR);
        let child = tasks::spawn(m, handler, t);
        m.spend(JSR);
        anim::copy_sprite_pos(m, t, child);
    }
}

fn place(m: &mut impl Memory, t: u32) {
    m.write_u16(t + anim_x(), L::POS.0);
    m.write_u16(t + anim_y(), L::POS.1);
    for off in L::STATE {
        m.write_u8(t + off, 0);
    }
}

fn anim_x() -> u32 {
    crate::layout::anim::X
}

fn anim_y() -> u32 {
    crate::layout::anim::Y
}

/// Complete title: countdown, message, logo and copyright. Original:
/// `Continue_Spawn_091338`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    place(m, t);
    m.spend(4 * 12 + 16 + JSR);
    tasks::spawn(m, L::COUNTDOWN, t);
    m.spend(16 + JSR);
    tasks::spawn(m, L::TEXT, t);
    spawn_sprites(m, t);
    m.spend(JSR);
    draw_copyright(m);
    m.write_u32(t + T::HANDLER, L::IDLE);
    m.spend(16 + 12 + RTS);
    Flow::Return
}

/// Difficulty level 0–7: the setting's (4 in the demo), one more if the Slug is
/// being driven. Original: `$0799A4` (which also copies byte `+$68` of `a0` to
/// the task if that setting is on). Original: `Continue_Tpl_0913ac`.
pub fn start_logo_only(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    place(m, t);
    m.spend(4 * 12);
    spawn_sprites(m, t);
    m.write_u32(t + T::HANDLER, L::IDLE);
    m.spend(16 + 12 + BRA + RTS);
    Flow::Return
}

/// The logo task does nothing more (its children go on). Original: `$0913AA`.
pub fn idle(m: &mut impl Machine) -> Flow {
    m.spend(16);
    Flow::Return
}

/// Logo sprite `k`: graphics, position, attributes and animation script; then
/// animated every frame. Original: `Continue_Sprite_Left_09148c`,
/// `_Right_09144a`, `_Mid_091408`, `_MidB_0914ce`.
pub fn sprite(m: &mut impl Machine, k: usize) -> bool {
    let t = m.task_register();
    m.spend(if k == 3 { 160 } else { 170 });
    let (_, gfx, x, y, attr, script) = L::SPRITES[k];
    anim::alloc_entry(m, t, gfx);
    m.write_u16(t + anim_x(), x);
    m.write_u16(t + anim_y(), y);
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + T::SPRITE_ATTR);
    m.write_u16(t + T::SPRITE_ATTR, a & T::SPRITE_ATTR_KEEP);
    anim::start(m, t, script);
    m.write_u32(t + T::HANDLER, L::SPRITE_ANIM);
    animate(m)
}

/// One frame of the sprite's animation. Returns the C flag. Original:
/// `JsrAbsThunk_09150c`.
pub fn animate(m: &mut impl Machine) -> bool {
    let t = m.task_register();
    m.spend(32);
    anim::step(m, t)
}

/// "©1996 NAZCA" (or whatever the ROM says) on the fix layer. Original:
/// `Continue_Text_DrawTitle_091618`.
pub fn draw_copyright(m: &mut impl Memory) {
    m.spend(44);
    hud::draw_text(m, L::COPYRIGHT_POS, L::COPYRIGHT_TEXT, L::COPYRIGHT_ATTR);
    m.spend(16);
}

/// Message task: starts hidden. Original: `Continue_Text_Init_091514`.
pub fn text(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u16(t + L::BLINK_TIMER, 1);
    m.write_u16(t + L::BLINK_PERIOD_FIELD, L::BLINK_PERIOD);
    m.write_u16(t + L::BLINK_AUX, 0);
    m.write_u32(t + T::HANDLER, L::TEXT_HIDDEN);
    text_hidden(m)
}

/// Counts one blinking frame; at the end of the period goes to `next`.
fn blink_step(m: &mut impl Machine, next: u32) {
    let t = m.task_register();
    let n = m.read_u16(t + L::BLINK_TIMER).wrapping_sub(1);
    m.write_u16(t + L::BLINK_TIMER, n);
    if taken(m, n == 0, 48) {
        let p = m.read_u16(t + L::BLINK_PERIOD_FIELD);
        m.write_u16(t + L::BLINK_TIMER, p);
        m.write_u32(t + T::HANDLER, next);
    }
}

/// Hidden message: clears its area. Original: `Continue_Text_Clear_09152c`.
pub fn text_hidden(m: &mut impl Machine) -> Flow {
    m.spend(4 + 4 + 4 + 4 + JSR);
    hud::fill_rect(m, L::MESSAGE_POS, L::MESSAGE_BLANK, L::MESSAGE_COLS, 2);
    m.spend(12);
    blink_step(m, L::TEXT_SHOWN);
    m.spend(16);
    Flow::Return
}

/// Visible message: the one matching the credits. Original:
/// `Continue_Text_Blink_091558`.
pub fn text_shown(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    let s = credit_state(m);
    m.spend(JSR);
    draw_message(m, s);
    m.spend(12);
    blink_step(m, L::TEXT_HIDDEN);
    m.spend(16);
    Flow::Return
}

/// Credit state: on console `credits::CONSOLE`; on arcade asks the BIOS whether
/// each player has credit (`credits::P1`/`P2`). Original: `$052328`.
pub fn credit_state(m: &mut impl Machine) -> u16 {
    m.spend(20);
    let arcade = m.read_u8(bios_ram::MVS_FLAG) != 0;
    if !branch(m, arcade) {
        m.spend(24);
        return credits::CONSOLE;
    }
    m.spend(122);
    for (addr, v) in bios_ram::CREDIT_REQUEST.into_iter().zip([1u8, 1, 0, 0]) {
        m.write_u8(addr, v);
    }
    m.call(bios::CREDIT_CHECK);
    let mut s = 0;
    let p1 = m.read_u8(bios_ram::CREDIT_REQUEST[0]) != 0;
    if taken(m, p1, 8) {
        s |= credits::P1;
    }
    m.spend(16);
    let p2 = m.read_u8(bios_ram::CREDIT_REQUEST[1]) != 0;
    if taken(m, p2, 8) {
        s |= credits::P2;
    }
    m.spend(16);
    s
}

/// Draws the message of state `state`: a ROM list with the first character of
/// each column (blocks of 1×2). Original: `Continue_Text_DrawRows_0915dc`.
pub fn draw_message(m: &mut impl Memory, state: u16) {
    m.spend(54);
    use crate::layout::fix::LIST_END;
    let list = m.read_u32(L::MESSAGES + u32::from(state.wrapping_mul(4)));
    let mut at = L::MESSAGE_POS;
    let mut p = list;
    loop {
        m.spend(22);
        let ch = m.read_u16(p);
        if branch(m, ch == LIST_END) {
            m.spend(16);
            return;
        }
        m.spend(38);
        hud::fill_tiles(m, at, ch, 1, 2);
        m.spend(34);
        at = at.wrapping_add(crate::layout::hud::COLUMN);
        p += 2;
    }
}

/// Countdown task: label and then the digits every frame. Original:
/// `Continue_Text_Countdown_091578`.
pub fn countdown(m: &mut impl Machine) -> Flow {
    m.spend(4 + 20 + 4 + JSR);
    hud::draw_text(m, L::TIMER_LABEL_POS, L::TIMER_LABEL, L::TIMER_ATTR);
    let t = m.task_register();
    m.spend(16 + 12);
    m.write_u32(t + T::HANDLER, L::COUNTDOWN_TICK);
    countdown_tick(m)
}

/// The two digits (BCD) of the BIOS timer. Original: `$091594`.
pub fn countdown_tick(m: &mut impl Machine) -> Flow {
    let v = m.read_u8(bios_ram::COMPULSION_TIMER);
    for ((at, digit), prep) in L::TIMER_DIGITS.into_iter().zip([v >> 4, v & 0xF]).zip([92, 64]) {
        m.spend(prep);
        hud::fill_tiles(m, at, L::TIMER_ATTR | u16::from(b'0' + digit), 1, 1);
    }
    m.spend(16);
    Flow::Return
}

/// Task of the large title sign in the alternate mode: two blocks of
/// characters; no longer counts as marked and goes on like the message.
/// Original: `Continue_Text_DrawCredits_091630`.
pub fn banner(m: &mut impl Machine) -> Flow {
    for (at, ch) in L::BANNER {
        m.spend(32);
        hud::fill_tiles(m, at, ch, L::BANNER_SIZE.0, L::BANNER_SIZE.1);
    }
    let t = m.task_register();
    m.spend(60);
    let f = m.read_u8(t + T::FLAGS);
    m.write_u8(t + T::FLAGS, f & !T::FLAGS_MARKED);
    m.write_u32(t + T::HANDLER, L::TEXT);
    Flow::Return
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn message_blinks_every_period() {
        let mut m = TestMachine::default();
        let t = 0x10_1000;
        m.write_u8(bios_ram::MVS_FLAG, 0);
        // Console message: one column.
        m.write_u32(L::MESSAGES + 4 * u32::from(credits::CONSOLE), 0x20_0000);
        m.write_u16(0x20_0000, 0x1234);
        m.write_u16(0x20_0002, 0xFFFF);
        m.set_task_register(t);
        text(&mut m);
        // Timer 1: becomes visible on the first frame.
        assert_eq!(m.read_u32(t + T::HANDLER), L::TEXT_SHOWN);
        for _ in 0..L::BLINK_PERIOD - 1 {
            text_shown(&mut m);
            assert_eq!(m.read_u32(t + T::HANDLER), L::TEXT_SHOWN);
        }
        text_shown(&mut m);
        assert_eq!(m.read_u32(t + T::HANDLER), L::TEXT_HIDDEN);
    }

    #[test]
    fn arcade_asks_the_bios_for_credits() {
        let mut m = TestMachine::default();
        m.write_u8(bios_ram::MVS_FLAG, 1);
        let s = credit_state(&mut m);
        assert_eq!(m.calls, vec![bios::CREDIT_CHECK]);
        // The test machine does not change the request: both have credit.
        assert_eq!(s, credits::P1 | credits::P2);
    }
}
