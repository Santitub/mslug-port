//! "MISSION n START" / "MISSION COMPLETE" banner: the root task drops one child
//! task per letter; each letter waits its turn, falls to its place, slows down
//! and blinks on arrival, and attaches to the banner. When all have arrived,
//! the banner waits a little and the letters fly away. In the final mission
//! (scene 5) the banner has one more row.
//!
//! Original: `asm/mission/banner_07a970.s` (`$07A970` … `$07BA28`),
//! `MissionNum_TileByMission_04707e` / `MissionNum_PalByMission_04709e`,
//! `$05E23A` and `Atan2_Angle256_05e018`.

use super::{anim, items, manual_icons, motion, palette, sound, tasks, trig};
use crate::layout::{banner as L, task as T};
use crate::cycles::{branch, taken, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR, RTS};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Machine, h: u32) -> Flow {
    let t = m.task_register();
    m.write_u32(t + T::HANDLER, h);
    Flow::Return
}

fn final_mission(m: &mut impl Memory) -> bool {
    m.read_u8(L::SCENE) == L::FINAL_SCENE
}

/// Sound from `table` by phase (`STAGE` & 7). Original: `$04707E`
/// (`START_SOUNDS`) y `$04709E` (`END_SOUNDS`).
pub fn stage_sound(m: &mut impl Memory, table: u32) {
    m.spend(102);
    let k = u32::from(m.read_u8(L::STAGE) & 7);
    let code = m.read_u16(table + k * 2);
    sound::play(m, code);
}

/// Drops the letters of `layout`, each with its child task. Original:
/// `BannerLayout_*` (`$07ACD0`, `$07AF50`, `$07B28E`, `$07B598`).
pub fn spawn_letters(m: &mut impl Memory, parent: u32, layout: &[L::Letter]) {
    m.spend(RTS);
    for &(glyph, row, delay, x, y) in layout {
        let handler = if glyph.is_some() { L::LETTER_DROP } else { L::DIGIT_DROP };
        m.spend(if glyph.is_some() { LETTER } else { DIGIT });
        let t = tasks::spawn(m, handler, parent);
        anim::copy_sprite_pos(m, parent, t);
        if let Some(g) = glyph {
            m.write_u8(t + L::GLYPH, g);
        }
        m.write_u8(t + L::ROW, row);
        m.write_u16(t + L::DELAY, delay);
        m.write_u16(t + L::TARGET_X, x);
        m.write_u16(t + L::TARGET_Y, y);
    }
}

/// Cycles to create each letter (or the number) of the banner.
const LETTER: u32 = 108;
const DIGIT: u32 = 96;

fn init_root(m: &mut impl Memory, t: u32, complete: bool) {
    m.write_u8(t + L::KIND, u8::from(complete));
    m.write_u16(t + L::X, 0);
    m.write_u16(t + L::Y, L::START_Y);
    m.write_u16(t + L::ATTR, 0xFFFF);
    m.write_u16(t + L::DELAY, 0);
}

/// "MISSION START". Original: `BannerStart_Boot_07A970`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    stage_sound(m, L::START_SOUNDS);
    init_root(m, t, false);
    let last = final_mission(m);
    let layout: &[L::Letter] = if branch(m, !last) {
        m.spend(16);
        &L::START
    } else {
        m.spend(26);
        &L::START_FINAL
    };
    spawn_letters(m, t, layout);
    m.spend(52);
    m.write_u8(t + L::LANDED, 0);
    m.write_u8(t + L::STATE, 0);
    m.write_u32(t + T::HANDLER, L::START_WAIT);
    start_wait(m)
}

/// Waits for all the letters. Original: `$07A9C0`.
pub fn start_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let last = final_mission(m);
    let total = if branch(m, !last) {
        m.spend(4);
        L::START.len()
    } else {
        m.spend(14);
        L::START_FINAL.len()
    } as u8;
    m.spend(12);
    let more = m.read_u8(t + L::LANDED) != total;
    if branch(m, more) {
        m.spend(16);
        return Flow::Return;
    }
    stage_sound(m, L::END_SOUNDS);
    m.spend(44 + 16);
    set_handler(m, L::WAIT)
}

/// "MISSION COMPLETE". Original: `BannerComplete_Boot_07A9F0`.
pub fn complete(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    sound::play(m, L::COMPLETE_SOUND);
    init_root(m, t, true);
    let last = final_mission(m);
    let layout: &[L::Letter] = if branch(m, !last) {
        m.spend(16);
        &L::COMPLETE
    } else {
        m.spend(26);
        &L::COMPLETE_FINAL
    };
    spawn_letters(m, t, layout);
    m.spend(52);
    m.write_u8(t + L::LANDED, 0);
    m.write_u8(t + L::STATE, 0);
    m.write_u32(t + T::HANDLER, L::COMPLETE_WAIT);
    complete_wait(m)
}

/// Original: `$07AA44`.
pub fn complete_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let last = final_mission(m);
    let total = if branch(m, !last) {
        m.spend(4);
        L::COMPLETE.len()
    } else {
        m.spend(14);
        L::COMPLETE_FINAL.len()
    } as u8;
    m.spend(12);
    let more = m.read_u8(t + L::LANDED) != total;
    if branch(m, more) {
        m.spend(16);
        return Flow::Return;
    }
    sound::play(m, L::COMPLETE_DONE_SOUND);
    m.spend(48 + 16);
    set_handler(m, L::WAIT)
}

/// Pause with the banner complete. Original: `Banner_Wait26_07AA78`.
pub fn wait(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let t = m.task_register();
    m.write_u32(t + T::HANDLER, L::WAIT_RUN);
    wait_run(m)
}

/// Original: `$07AA7E`.
pub fn wait_run(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let t = m.task_register();
    let n = m.read_u16(t + L::DELAY).wrapping_add(1);
    m.write_u16(t + L::DELAY, n);
    if branch(m, (n as i16) < L::HOLD_FRAMES) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(28 + 16);
    set_handler(m, L::CLOSE)
}

/// The letters fly away; "START" tells the parent and ends, "COMPLETE" fades to
/// black and waits. Original: `Banner_Close_07AA94`.
pub fn close(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let t = m.task_register();
    m.write_u8(t + L::STATE, L::CLOSING);
    let complete = m.read_u8(t + L::KIND) != 0;
    if !branch(m, complete) {
        m.spend(36);
        let parent = m.read_u32(t + T::OWNER);
        m.write_u8(parent + L::OWNER_BUSY, 0);
        return tasks::finish(m);
    }
    m.spend(60);
    palette::spawn_fade(m, L::FADE_KIND, t, L::FADE_PARAM);
    m.write_u16(t + L::DELAY, L::CLOSE_FRAMES);
    m.write_u32(t + T::HANDLER, L::CLOSE_RUN);
    close_run(m)
}

/// Original: `$07AACA`.
pub fn close_run(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let t = m.task_register();
    let n = m.read_u16(t + L::DELAY).wrapping_sub(1);
    m.write_u16(t + L::DELAY, n);
    if branch(m, (n as i16) >= 0) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(24);
    m.write_u8(L::SCENE_BUSY, 0);
    tasks::finish(m)
}

/// When its turn comes, the letter starts to fall. Returns `false` if still
/// waiting.
fn release_letter(m: &mut impl Machine, t: u32) -> bool {
    m.spend(12);
    let n = m.read_u16(t + L::DELAY).wrapping_sub(1);
    m.write_u16(t + L::DELAY, n);
    if !branch(m, (n as i16) < 0) {
        m.spend(16);
        return false;
    }
    anim::alloc_entry(m, t, L::GFX);
    let f = m.read_u8(t + L::FLIP);
    m.write_u8(t + L::FLIP, f | 1);
    m.write_u16(t + L::BLINK, L::BLINK_START);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    m.write_u8(t + L::LANDED_SOUND, 0);
    true
}

fn start_glyph(m: &mut impl Memory, t: u32, table: u32, k: u8) {
    m.spend(38);
    let script = m.read_u32(table + u32::from(k) * 4);
    if taken(m, script != T::NIL, 16) {
        anim::start(m, t, script);
    }
}

/// Letter. Original: `BannerLetter_Drop_07AAE0`.
pub fn letter_drop(m: &mut impl Machine) -> Flow {
    m.spend(48);
    let t = m.task_register();
    let d = m.read_u16(t + L::DELAY);
    m.write_u16(t + L::START_DELAY, d);
    m.write_u32(t + T::HANDLER, L::LETTER_DROP_RUN);
    letter_drop_run(m)
}

/// Original: `$07AAEC`.
pub fn letter_drop_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if !release_letter(m, t) {
        return Flow::Return;
    }
    m.spend(124);
    m.write_u16(t + L::ATTR, 0xFFFF);
    manual_icons::stop_motion(m, t);
    let g = m.read_u8(t + L::GLYPH);
    taken(m, g > L::LAST_LETTER, 4);
    let g = if g <= L::LAST_LETTER { g } else { 0 };
    start_glyph(m, t, L::LETTERS, g);
    m.spend(38);
    m.write_u32(t + T::HANDLER, L::LETTER_TICK);
    letter_tick(m)
}

/// Original: `BannerDigit_Drop_07AB5C`.
pub fn digit_drop(m: &mut impl Machine) -> Flow {
    m.spend(48);
    let t = m.task_register();
    let d = m.read_u16(t + L::DELAY);
    m.write_u16(t + L::START_DELAY, d);
    m.write_u32(t + T::HANDLER, L::DIGIT_DROP_RUN);
    digit_drop_run(m)
}

/// Original: `$07AB68`.
pub fn digit_drop_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if !release_letter(m, t) {
        return Flow::Return;
    }
    m.spend(116);
    manual_icons::stop_motion(m, t);
    let s = m.read_u8(L::SCENE);
    taken(m, s > L::LAST_DIGIT, 4);
    let s = if s <= L::LAST_DIGIT { s } else { 0 };
    start_glyph(m, t, L::DIGITS, s);
    m.spend(28);
    m.write_u32(t + T::HANDLER, L::LETTER_TICK);
    letter_tick(m)
}

/// Movement step with collision (the original ignores the result). Original:
/// `$027CEE`.
fn move_step(m: &mut impl Machine, t: u32) {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

/// Towards its place: speed = distance × 64. Returns whether it is there.
/// Original: `BannerLetter_Seek_07B960`.
pub fn seek(m: &mut impl Machine, t: u32) -> bool {
    let dx = m.read_u16(t + L::TARGET_X).wrapping_sub(m.read_u16(t + L::X));
    let dy = m.read_u16(t + L::TARGET_Y).wrapping_sub(m.read_u16(t + L::Y));
    m.spend(4 * 12 + 8);
    if dx != 0 {
        m.spend(BT);
    } else {
        m.spend(BN + 8);
        if dy == 0 {
            m.spend(BT + 20 + RTS);
            return true;
        }
        m.spend(BN);
    }
    m.spend(18 + 18 + 12 + 12 + 16 + JSR);
    m.write_u16(t + L::VEL_X, dx << 6);
    m.write_u16(t + L::VEL_Y, dy << 6);
    let f = m.read_u8(t + T::FLAGS2);
    m.write_u8(t + T::FLAGS2, f | T::FLAGS2_FRESH);
    move_step(m, t);
    m.spend(20 + RTS);
    false
}

/// Cycles of [`distance`] from `$05E23A`.
pub fn distance_cycles(a: (u16, u16), b: (u16, u16)) -> u32 {
    let dx = a.0.wrapping_sub(b.0) as i16;
    let dy = a.1.wrapping_sub(b.1) as i16;
    let (ax, ay) = (dx.wrapping_abs(), dy.wrapping_abs());
    4 + 4 + 8 + if dx >= 0 { BT } else { BN + 4 } + 8 + if dy >= 0 { BT } else { BN + 4 } + 4
        + if ax > ay { BT } else { BN + 6 } + 8 + 4 + RTS
}

/// Approximate distance (larger + smaller / 2). Original: `$05E23A`.
pub fn distance(a: (u16, u16), b: (u16, u16)) -> u16 {
    let dx = (a.0.wrapping_sub(b.0) as i16).wrapping_abs() as u16;
    let dy = (a.1.wrapping_sub(b.1) as i16).wrapping_abs() as u16;
    let (big, small) = if (dx as i16) > (dy as i16) { (dx, dy) } else { (dy, dx) };
    big.wrapping_add(small >> 1)
}

/// Has the letter arrived (blinking over)? Original:
/// `BannerLetter_CheckSettle_07B9A4`.
pub fn settle(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    if m.read_u16(t + L::BLINK) == 0 {
        m.spend(BN + 20 + RTS);
        return true;
    }
    m.spend(BT);
    approach(m, t)
}

/// Near the destination, the blinking fades out. Original:
/// `BannerLetter_Approach_07B9B4`.
pub fn approach(m: &mut impl Memory, t: u32) -> bool {
    let target = (m.read_u16(t + L::TARGET_X), m.read_u16(t + L::TARGET_Y));
    let at = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.spend(4 * 12 + JSR + distance_cycles(at, target) + 8);
    if (distance(at, target) as i16) <= L::NEAR {
        let b = m.read_u16(t + L::BLINK).wrapping_sub(L::BLINK_STEP);
        m.write_u16(t + L::BLINK, b);
        m.spend(BN + 4 + 12);
        if (b as i16) < 0 {
            m.spend(BN + 12 + 20 + RTS);
            m.write_u16(t + L::BLINK, 0);
            return true;
        }
    }
    m.spend(BT);
    blink(m, t)
}

/// Blinking scale and, the first time it shrinks, the arrival sound. Original:
/// `BannerLetter_Blink_07B9EA` (always "not arrived").
pub fn blink(m: &mut impl Memory, t: u32) -> bool {
    let b = m.read_u16(t + L::BLINK);
    let lo = b as u8;
    let shrinking = b & L::BLINK_GROW == 0;
    m.spend(12 + 8 + if shrinking { BN + 4 } else { BT } + 12 + 12 + 8);
    m.write_u8(t + L::SHRINK_Y, if shrinking { lo.wrapping_neg() } else { lo });
    if shrinking {
        m.spend(BN + 16);
        if m.read_u8(t + L::LANDED_SOUND) == 0 {
            m.spend(BN + 4 + JSR);
            anim::alloc_entry(m, t, L::LANDED_GFX);
            m.spend(12 + 12);
            m.write_u8(t + L::LANDED_SOUND, 0xFF);
            m.write_u8(t + L::FLIP, 0);
        } else {
            m.spend(BT);
        }
    } else {
        m.spend(BT);
    }
    m.spend(20 + RTS);
    false
}

/// Original: `BannerLetter_Tick_07ABD0`.
pub fn letter_tick(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    seek(m, t);
    m.spend(JSR);
    anim::step(m, t);
    m.spend(JSR);
    if !settle(m, t) {
        m.spend(BT + RTS);
        return Flow::Return;
    }
    m.spend(BN + 4 + JSR);
    anim::alloc_entry(m, t, 0);
    m.spend(16 + 12 + RTS);
    set_handler(m, L::ATTACH)
}

/// In place: tells the banner and waits for it to close (the number row
/// blinks). Original: `Banner_Attach_07ABF4`.
pub fn attach(m: &mut impl Machine) -> Flow {
    m.spend(100);
    let t = m.task_register();
    let v = m.read_u16(t + L::PALETTE_SRC);
    m.write_u16(t + L::PALETTE, v);
    let parent = m.read_u32(t + T::OWNER);
    let n = m.read_u8(parent + L::LANDED).wrapping_add(1);
    m.write_u8(parent + L::LANDED, n);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u32(t + T::HANDLER, L::ATTACH_RUN);
    attach_run(m)
}

/// Original: `$07AC14`.
pub fn attach_run(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let t = m.task_register();
    let parent = m.read_u32(t + T::OWNER);
    let blinks = m.read_u8(t + L::ROW) != 0;
    let hidden = !branch(m, !blinks) && {
        m.spend(36);
        let off = m.read_u16(parent + L::DELAY) & L::ROW_BLINK != 0;
        branch(m, off)
    };
    if !hidden {
        m.spend(16);
        anim::step(m, t);
    }
    m.spend(32 + 16);
    let stay = m.read_u8(parent + L::STATE) != L::CLOSING;
    if branch(m, stay) {
        return Flow::Return;
    }
    m.spend(28);
    set_handler(m, L::FLY_OFF)
}

/// Flies away from a point below the screen, faster and faster. Original:
/// `BannerLetter_FlyOff_07AC4A`.
pub fn fly_off(m: &mut impl Machine) -> Flow {
    m.spend(40);
    let t = m.task_register();
    m.write_u16(t + L::SPEED, 0);
    m.write_u32(t + T::HANDLER, L::FLY_OFF_RUN);
    fly_off_run(m)
}

/// Original: `$07AC56`.
pub fn fly_off_run(m: &mut impl Machine) -> Flow {
    m.spend(40);
    let t = m.task_register();
    let mut speed = m.read_u16(t + L::SPEED).wrapping_add(L::SPEED_STEP);
    if taken(m, speed & 0x8000 != 0, 12) {
        speed = 0x7FFF;
    }
    m.write_u16(t + L::SPEED, speed);
    m.spend(204);
    let dx = L::AWAY_FROM.0.wrapping_sub(m.read_u16(t + L::X));
    let dy = L::AWAY_FROM.1.wrapping_sub(m.read_u16(t + L::Y));
    let a = atan2(m, dx, dy).wrapping_add(0x7F);
    let (vx, vy) = trig::polar(m, u16::from(a), speed as i16);
    m.write_u16(t + L::VEL_X, vx as u16);
    m.write_u16(t + L::VEL_Y, vy as u16);
    let f = m.read_u8(t + T::FLAGS2);
    m.write_u8(t + T::FLAGS2, f | T::FLAGS2_FRESH);
    move_step(m, t);
    anim::step(m, t);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Angle (1/256 of a turn) of vector (`dx`, `dy`) with the ROM tables.
/// Original: `Atan2_Angle256_05e018`.
pub fn atan2(m: &mut impl Memory, dx: u16, dy: u16) -> u8 {
    let x = (dx as i16) >> 1;
    let y = (dy as i16) >> 1;
    let sx: u8 = if x < 0 { 0xFF } else { 0 };
    let sy: u8 = if y < 0 { 0xFF } else { 0 };
    let mut a = u16::from(x as u8 ^ sx);
    let mut b = u16::from(y as u8 ^ sy);
    let s4: u8 = if (a as u8).wrapping_sub(b as u8) & 0x80 != 0 { 0xFF } else { 0 };
    // `a` = the smaller, `b` = the larger.
    m.spend(8 + 4 + 4 + 8 + 4 + 4 + 4 + 4 + 4 + 4 + 4 + if (a as u8) >= (b as u8) { BN + 6 } else { BT } + 4);
    if a >= b {
        core::mem::swap(&mut a, &mut b);
    }
    m.spend(if a == 0 { BN + 4 + 8 + BRA } else { BT + 16 + 14 + 14 + 16 + 14 + 4 + 4 + 8 } + 4 + 4 + 4 + 8 + 4 + RTS);
    let mut r: u8 = if a == 0 {
        s4 & 0x40
    } else {
        let la = m.read_u8(L::LOG + u32::from(a));
        let lb = m.read_u8(L::LOG + u32::from(b));
        let e = m.read_u8(L::EXP + u32::from(la.wrapping_sub(lb)));
        (e ^ s4).wrapping_sub(s4).wrapping_add(0x20)
    };
    let s3 = sx ^ sy;
    m.note_d3_d4(Some((u32::from(s3), 0xFF)), Some((u32::from(s4), 0xFFFF)));
    r = (r ^ s3).wrapping_sub(s3);
    r.wrapping_add(sx & 0x80)
}
