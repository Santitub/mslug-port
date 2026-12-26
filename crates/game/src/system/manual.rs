//! Game manual ("how to play"): the screen shown at the start of the mission if
//! the BIOS has it enabled. A task with six phases (the task's routine changes
//! from one to the next): prepares the scene and the icons, raises the
//! brightness of two channels with a sine table, goes through its step script,
//! lowers them, launches a fade and waits for it to end.
//!
//! Every frame, too, the camera follows the players (who give the
//! demonstration) and the task animates its sprite.
//!
//! Original: `Anim_State_F1_08C008` … `Anim_State_F6_08C296` and
//! `Anim_ScriptStep_08bc74`.

use super::{anim, hud, palette, scene, scroll, sound, tasks};
use crate::cycles::{branch, taken, JSR, RTS};
use crate::layout::{manual as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

/// Preparation: sound, sprite, scene, step script, child task, player 1's task
/// and icons; then the first pass of the rise. Original:
/// `Anim_State_F1_08C008`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    sound::reset(m);
    sound::play(m, L::SOUND);
    anim::alloc_entry(m, t, L::GFX);
    anim::start(m, t, L::ANIM);
    m.write_u16(t + L::X, L::POS.0);
    m.write_u16(t + L::Y, L::POS.1);
    m.write_u16(t + L::Z, 0);
    m.write_u16(t + L::FIELD_38, L::FIELD_38_INIT);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | L::FLAGS_12_SET);
    scene::load(m, L::SCENE);
    m.spend(496);

    m.write_u16(t + L::STEP_TIMER, 0);
    m.write_u16(t + L::STEP_VALUE, 0);
    m.write_u32(t + L::STEP_OFFSET, 0);
    m.write_u32(t + L::STEP_SCRIPT, L::STEPS_SCRIPT);
    m.write_u32(t + L::SELF_BLOCK, 0);
    m.write_u32(t + L::SELF_PTR, t + L::SELF_BLOCK);

    let child = tasks::spawn(m, L::CHILD, t);
    m.write_u16(child + L::X, L::CHILD_POS.0);
    m.write_u16(child + L::Y, L::CHILD_POS.1);
    m.write_u8(child + L::CHILD_KIND, L::CHILD_KIND_VALUE);

    m.write_u32(L::PLAYER_TASK + T::HANDLER, L::PLAYER_HANDLER);
    tasks::reset_in_place(m, L::PLAYER_TASK);
    for icon in L::ICONS {
        tasks::spawn(m, icon, t);
    }

    m.write_u8(t + L::LEVEL[0], 0);
    m.write_u8(t + L::LEVEL[1], 0);
    m.write_u16(t + L::PHASE, 0);
    m.write_u32(t + T::HANDLER, L::FADE_IN);
    fade_in(m)
}

/// Value of sine table `table` at the current phase.
fn sine(m: &mut impl Memory, t: u32, table: u32) -> u16 {
    let i = (m.read_u16(t + L::PHASE).wrapping_shl(1) as i16) as i32;
    m.read_u16(table.wrapping_add(i as u32))
}

/// Advances the phase; `true` if it is past the end.
fn advance(m: &mut impl Memory, t: u32, step: u16) -> bool {
    let p = m.read_u16(t + L::PHASE).wrapping_add(step);
    m.write_u16(t + L::PHASE, p);
    p as i16 > L::PHASE_END
}

fn clamp_level(m: &mut impl Memory, v: u16) -> u8 {
    if taken(m, v as i16 > L::LEVEL_MAX as i16, 4) { L::LEVEL_MAX as u8 } else { v as u8 }
}

/// Raises channel 1. Original: `$08C10A` (inside `Anim_State_F1_08C008`).
pub fn fade_in(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62 + 40);
    let v = sine(m, t, L::SINE_UP);
    let v = clamp_level(m, v);
    m.write_u8(t + L::LEVEL[1], v);
    let end = advance(m, t, 8);
    if taken(m, end, 52) {
        m.write_u16(t + L::PHASE, 0);
        m.write_u8(t + L::LEVEL[1], L::LEVEL_MAX as u8);
        m.write_u32(t + T::HANDLER, L::LIGHT_UP);
    }
    frame_tail(m, t, true)
}

/// Raises channel 0 (the phase does not go back to 0). Original:
/// `Anim_State_F2_08C15E`.
pub fn light_up(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62 + 40);
    let v = sine(m, t, L::SINE_UP);
    let v = clamp_level(m, v);
    m.write_u8(t + L::LEVEL[0], v);
    let end = advance(m, t, 4);
    if taken(m, end, 40) {
        m.write_u8(t + L::LEVEL[0], L::LEVEL_MAX as u8);
        m.write_u32(t + T::HANDLER, L::STEPS);
    }
    frame_tail(m, t, true)
}

/// Goes through the step script; at the end clears the text and starts
/// lowering. Original: `Anim_State_F3_08C1AC`.
pub fn steps(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let end = step_script(m, t);
    if taken(m, end, 32) {
        let (at, ch, cols, rows) = L::CLEAR_RECT;
        hud::fill_rect(m, at, ch, cols, rows);
        m.spend(40);
        m.write_u16(t + L::PHASE, 0);
        m.write_u32(t + T::HANDLER, L::DIM);
    }
    frame_tail(m, t, true)
}

/// One frame of the step script: when the step's time runs out, loads the next
/// one (value and two bytes). Returns `true` when the script had already ended.
/// Original: `Anim_ScriptStep_08bc74`.
pub fn step_script(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 16);
    let ended = m.read_u16(t + L::STEP_TIMER) == L::STEP_END;
    if branch(m, ended) {
        m.spend(20);
        return true;
    }
    let left = m.read_u16(t + L::STEP_TIMER).wrapping_sub(1);
    m.write_u16(t + L::STEP_TIMER, left);
    m.spend(28 + 30);
    if branch(m, left as i16 > 0) {
        m.spend(12);
        m.write_u8(t + L::STEP_BYTES[1], 0);
        return false;
    }
    let p = m.read_u32(t + L::STEP_SCRIPT).wrapping_add(m.read_u32(t + L::STEP_OFFSET));
    let frames = m.read_u16(p);
    m.write_u16(t + L::STEP_TIMER, frames);
    m.spend(68 + 10);
    if branch(m, frames == L::STEP_END) {
        m.spend(36);
        m.write_u16(t + L::STEP_VALUE, 0);
        m.write_u8(t + L::STEP_BYTES[0], 0);
        m.write_u8(t + L::STEP_BYTES[1], 0);
    } else {
        m.spend(86);
        let v = m.read_u16(p + 2);
        m.write_u16(t + L::STEP_VALUE, v);
        for i in 0..2 {
            let b = m.read_u8(p + 4 + i as u32);
            m.write_u8(t + L::STEP_BYTES[i], b);
        }
        let off = m.read_u32(t + L::STEP_OFFSET).wrapping_add(L::STEP_SIZE);
        m.write_u32(t + L::STEP_OFFSET, off);
    }
    false
}

/// Lowers channel 0. Original: `Anim_State_F4_08C1EA`.
pub fn dim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58 + 40);
    let v = sine(m, t, L::SINE_DOWN);
    taken(m, v == 0, 4);
    let v = v.saturating_sub(1);
    m.write_u8(t + L::LEVEL[0], v as u8);
    let end = advance(m, t, 4);
    if taken(m, end, 52) {
        m.write_u8(t + L::LEVEL[0], 0);
        m.write_u16(t + L::PHASE, 0);
        m.write_u32(t + T::HANDLER, L::FADE_OUT);
    }
    frame_tail(m, t, true)
}

/// Lowers channel 1; at the end, sound setting, fade and wait. Original:
/// `Anim_State_F5_08C23A`.
pub fn fade_out(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(54 + 40);
    let v = sine(m, t, L::SINE_DOWN);
    m.write_u8(t + L::LEVEL[1], v as u8);
    let end = advance(m, t, 8);
    if taken(m, end, 92) {
        sound::setting(m, false, L::END_SETTING);
        palette::spawn_fade(m, 0, t, L::END_FADE);
        m.write_u16(t + L::TIMER, L::END_WAIT);
        m.write_u8(t + L::LEVEL[1], 0);
        m.write_u32(t + T::HANDLER, L::WAIT_END);
    }
    frame_tail(m, t, true)
}

/// Countdown; at 0 the scene stops waiting. Original: `Anim_State_F6_08C296`.
pub fn wait_end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let left = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, left);
    if taken(m, left as i16 <= 0, 16) {
        m.write_u8(crate::layout::script::SCENE_BUSY, 0);
    }
    frame_tail(m, t, false)
}

/// What every phase does at the end: the camera follows the players (and the
/// scroll script runs) and, except in the last one, the sprite is animated.
fn frame_tail(m: &mut impl Machine, t: u32, animate: bool) -> Flow {
    m.spend(JSR);
    let (a, b) = scroll::focus(m);
    m.spend(JSR);
    scroll::follow(m, a, b);
    if animate {
        m.spend(JSR);
        anim::step(m, t);
    }
    m.spend(RTS);
    Flow::Return
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestRam;

    #[test]
    fn step_script_walks_records() {
        let mut m = TestRam::default();
        let t = 0x10_0300;
        let s = 0x10_2000;
        m.write_u32(t + L::STEP_SCRIPT, s);
        // Step of 2 frames with value 7 and bytes (1, 2); end.
        for (i, w) in [2u16, 7, 0x0102, 0, L::STEP_END].iter().enumerate() {
            m.write_u16(s + 2 * i as u32, *w);
        }
        m.write_u16(t + L::STEP_TIMER, 1);
        assert!(!step_script(&mut m, t));
        assert_eq!(m.read_u16(t + L::STEP_VALUE), 7);
        assert_eq!(m.read_u8(t + L::STEP_BYTES[1]), 2);
        assert!(!step_script(&mut m, t));
        assert_eq!(m.read_u8(t + L::STEP_BYTES[1]), 0);
        assert!(!step_script(&mut m, t));
        assert_eq!(m.read_u16(t + L::STEP_TIMER), L::STEP_END);
        assert!(step_script(&mut m, t));
    }
}
