//! Internal sound test: four channels with a code (`$20`..`$FF`) and a bank
//! each; pad 1 edits the chosen channel and sends system commands C/D, pad 2
//! changes channel, edits with repeat and plays each channel with A/B/C/D. Two
//! 16-orientation sprites follow the sound driver's reply. Only reachable with
//! the debug flags. Original: `SoundTest_Init_07a456`, `SoundTest_Run_07a4f6`
//! (`asm/enemies/bosses/boss2_crab_carrier_07a00a.s`),
//! `Heading16Sprite_Handler_0433BE`.

use crate::cycles::{branch, taken, RTS};
use super::{anim, hud, platforms, sound, tasks};
use crate::layout::{sound_test as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn bit(v: u8, b: u8) -> bool {
    v & (1 << b) != 0
}

/// Is bit `b` of `v` set? Counts the `btst` and the branch (the body falls
/// through).
fn test(m: &mut impl Memory, v: u8, b: u8) -> bool {
    m.spend(8);
    taken(m, bit(v, b), 0)
}

fn channel(m: &mut impl Memory, t: u32) -> u32 {
    u32::from(m.read_u16(t + L::CHANNEL))
}

fn set_channel(m: &mut impl Memory, t: u32, ch: u16) {
    m.write_u16(t + L::CHANNEL, ch & (L::CHANNELS - 1));
}

/// Code played by channel `k`: its own plus its bank's offset.
fn code(m: &mut impl Memory, t: u32, k: u32) -> u16 {
    let bank = u32::from(m.read_u16(t + L::BANKS + 2 * k));
    let off = m.read_u16(L::BANK_OFFSETS + 2 * bank);
    m.read_u16(t + L::CODES + 2 * k).wrapping_add(off)
}

/// Chosen channel's code +1/-1, wrapping between `$20` and `$FF`.
fn step_code(m: &mut impl Memory, t: u32, up: bool) {
    m.spend(48);
    let a = t + L::CODES + 2 * channel(m, t);
    let v = m.read_u16(a) as i16;
    let v = if up {
        let v = v.wrapping_add(1);
        if taken(m, v > L::CODE_MAX, 24) { L::CODE_MIN } else { v }
    } else {
        let v = v.wrapping_sub(1);
        if taken(m, v < L::CODE_MIN, 24) { L::CODE_MAX } else { v }
    };
    m.write_u16(a, v as u16);
}

/// Chosen channel's code ±`$10`; on going out of range keeps the low digit.
fn step_code16(m: &mut impl Memory, t: u32, up: bool) {
    m.spend(52);
    let a = t + L::CODES + 2 * channel(m, t);
    let v = m.read_u16(a) as i16;
    let v = if up {
        let v = v.wrapping_add(0x10);
        if taken(m, v > L::CODE_MAX, 36) { (v & 0xF).wrapping_add(L::CODE_MIN) } else { v }
    } else {
        let v = v.wrapping_sub(0x10);
        if taken(m, v < L::CODE_MIN, 46) { (v & 0xF).wrapping_add(0xF0) } else { v }
    };
    m.write_u16(a, v as u16);
}

fn play(m: &mut impl Memory, t: u32, k: u32) {
    m.spend(108);
    let c = code(m, t, k);
    sound::play_always(m, c);
}

/// Prepares the screen, the channels and both sprites. Original:
/// `SoundTest_Init_07a456`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    for (at, text) in L::TEXTS {
        m.spend(40);
        hud::draw_text(m, at, text, L::ATTR);
    }
    m.spend(264);
    for k in 0..u32::from(L::CHANNELS) {
        m.write_u16(t + L::CODES + 2 * k, L::CODE_MIN as u16);
    }
    for k in 0..u32::from(L::CHANNELS) {
        m.write_u16(t + L::BANKS + 2 * k, 0);
    }
    m.write_u16(t + L::CHANNEL, 0);
    for (x, y, flip) in L::MARKERS {
        let c = tasks::spawn(m, L::MARKER, t);
        m.write_u16(c + T::POS_X, x);
        m.write_u16(c + T::POS_Y, y);
        m.write_u8(c + L::M_FLIP, flip);
    }
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// One frame of the test: reads both pads, plays what is asked and redraws the
/// codes and the channel. Original: `SoundTest_Run_07a4f6`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    hud::draw_text(m, L::TITLE.0, L::TITLE.1, L::ATTR);
    m.spend(16);

    // Pad 1.
    let p1 = m.read_u8(L::P1_PRESSED);
    if test(m, p1, L::B_C) {
        m.spend(30);
        sound::push(m, L::CMD_C);
    } else if test(m, p1, L::B_D) {
        m.spend(30);
        sound::push(m, L::CMD_D);
    } else {
        if test(m, p1, L::B_UP) {
            step_code(m, t, true);
        } else if test(m, p1, L::B_DOWN) {
            step_code(m, t, false);
        } else if test(m, p1, L::B_LEFT) {
            step_code16(m, t, false);
        } else if test(m, p1, L::B_RIGHT) {
            step_code16(m, t, true);
        }
        if test(m, p1, L::B_B) {
            m.spend(48);
            let a = t + L::BANKS + 2 * channel(m, t);
            let b = (m.read_u16(a) as i16).wrapping_add(1);
            taken(m, b >= L::BANK_COUNT as i16, 14);
            m.write_u16(a, if b < L::BANK_COUNT as i16 { b as u16 } else { 0 });
        }
        if test(m, p1, L::B_A) {
            m.spend(28);
            let ch = m.read_u16(t + L::CHANNEL).wrapping_add(1);
            set_channel(m, t, ch);
        }
    }

    // Pad 2. The original keeps checking B/C/D in the last byte read: after the
    // repeated one (left/right) they are that byte's bits.
    m.spend(16);
    let mut d0 = m.read_u8(L::P2_PRESSED);
    if test(m, d0, L::B_UP) {
        m.spend(38);
        let ch = m.read_u16(t + L::CHANNEL).wrapping_sub(1);
        set_channel(m, t, ch);
    } else if test(m, d0, L::B_DOWN) {
        m.spend(38);
        let ch = m.read_u16(t + L::CHANNEL).wrapping_add(1);
        set_channel(m, t, ch);
    } else {
        m.spend(16);
        d0 = m.read_u8(L::P2_REPEAT);
        if test(m, d0, L::B_RIGHT) {
            step_code(m, t, true);
        } else if test(m, d0, L::B_LEFT) {
            step_code(m, t, false);
        } else {
            m.spend(16);
            d0 = m.read_u8(L::P2_PRESSED);
            if test(m, d0, L::B_A) {
                play(m, t, 0);
            }
        }
    }
    for (k, b) in [(1, L::B_B), (2, L::B_C), (3, L::B_D)] {
        if test(m, d0, b) {
            play(m, t, k);
        }
    }

    for k in 0..u32::from(L::CHANNELS) {
        m.spend(90);
        let c = code(m, t, k);
        hud::put_hex4(m, L::CODE_AT + 2 * k as u16, c);
    }
    m.spend(78);
    let ch = channel(m, t);
    let name = m.read_u32(L::CHANNEL_NAMES + 4 * ch);
    hud::draw_text(m, L::CHANNEL_NAME_AT, name, L::ATTR);
    m.spend(RTS);
    Flow::Return
}

/// 16-orientation sprite: prepares the graphic and the still script. Original:
/// `Heading16Sprite_Handler_0433BE`.
pub fn marker(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 132);
    let flip = m.read_u8(t + L::M_FLIP) != 0;
    if taken(m, flip, 16) {
        let f = m.read_u8(t + T::FACING) | 1;
        m.write_u8(t + T::FACING, f);
    }
    anim::set_attr(m, t, L::M_ATTR);
    let a = (m.read_u16(t + T::SPRITE_ATTR) & L::M_PRIO_MASK) | L::M_PRIO;
    m.write_u16(t + T::SPRITE_ATTR, a);
    anim::alloc_entry(m, t, L::M_GFX);
    anim::start(m, t, L::M_IDLE);
    m.write_u32(t + T::HANDLER, L::M_LOOP);
    marker_loop(m)
}

/// Sprite loop: with the command at 0 it spins; positive, takes the orientation
/// from the low nibble; negative, stays. Removed out of view. Original:
/// `Heading16Sprite_Handler_0433BE` (`$0433FC`).
pub fn marker_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let c = m.read_u8(L::M_CMD) as i8;
    if !branch(m, c < 0) {
        branch(m, c > 0);
    }
    if c == 0 {
        m.spend(58);
        let f = m.read_u8(t + T::FACING) ^ 1;
        m.write_u8(t + T::FACING, f);
        anim::start(m, t, L::M_IDLE);
    } else if c > 0 {
        m.spend(88);
        let h = u32::from(m.read_u8(L::M_HEADING) & 0xF);
        let s = m.read_u32(L::M_HEADINGS + 4 * h);
        anim::start(m, t, s);
    }
    m.spend(60);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let out = m.read_u16(t + T::POS_X).wrapping_add(L::M_CULL_PAD) >= L::M_CULL_W;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}
