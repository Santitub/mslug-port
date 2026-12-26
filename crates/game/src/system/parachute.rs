//! Parachute with which the player reappears: the child task that follows the
//! soldier, picks the frame by the horizontal speed, folds on touching ground
//! (or if the soldier stops parachuting) and goes.
//!
//! Original: `$038CF6` … `$038E6A`, `$038E9A` (`asm/player/`) and `$05E4EE`.

use crate::cycles::{branch, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JMP_ABS, JSR, RTS};
use super::{anim, fort, platforms, tasks};
use crate::layout::{parachute as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Machine, h: u32) -> Flow {
    let t = m.task_register();
    m.write_u32(t + T::HANDLER, h);
    Flow::Return
}

/// Goes to `h` if `cond` holds (branch, `lea` and `move.l a1,(a6)`).
fn change_if(m: &mut impl Machine, cond: bool, h: u32) {
    if !branch(m, !cond) {
        m.spend(28);
        set_handler(m, h);
    }
}

fn owner(m: &mut impl Machine) -> u32 {
    let t = m.task_register();
    m.read_u32(t + T::OWNER)
}

/// Copies position and attributes from the parent. Original: `$05E4EE`.
pub fn follow_owner(m: &mut impl Memory, t: u32) {
    m.spend(92);
    let o = m.read_u32(t + T::OWNER);
    for f in [L::X, L::Y, L::ATTR] {
        let v = m.read_u16(o + f);
        m.write_u16(t + f, v);
    }
}

/// Frame (0–9) by the soldier's horizontal speed. Original: `$038E9A`.
pub fn frame_for_speed(m: &mut impl Memory, t: u32) -> u16 {
    let o = m.read_u32(t + T::OWNER);
    let vx = m.read_u16(o + L::VEL_X);
    let d1 = vx.wrapping_add(L::SPEED_BIAS);
    let d0 = L::SPEED_BIAS * 2;
    let d2 = ((d0 as i16) >> 5) as u16;
    let n = d0.wrapping_add(d2).wrapping_sub(d1.wrapping_add(d2)) >> 8;
    m.spend(110 + if n < L::FRAMES { BT } else { BN + 8 } + RTS);
    if n < L::FRAMES { n } else { n & 7 }
}

/// Starts the animation of `table` for the current frame.
fn pick_frame(m: &mut impl Memory, t: u32, table: u32) {
    let k = frame_for_speed(m, t);
    let script = m.read_u32(table + u32::from(k) * 4);
    m.spend(58);
    if !branch(m, script == T::NIL) {
        m.spend(JSR);
        anim::start(m, t, script);
    }
}

/// Alta. Original: `$038CF6`.
pub fn init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u32(t + L::LINK, L::NO_LINK);
    m.write_u32(t + T::HANDLER, L::OPEN);
    open(m)
}

/// Open, coming down with the soldier. Original: `$038D08`.
pub fn open(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    m.write_u32(t + T::HANDLER, L::OPEN_RUN);
    open_run(m)
}

/// Original: `$038D0E`.
pub fn open_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow_owner(m, t);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a.wrapping_sub(L::DEPTH_BEHIND));
    pick_frame(m, t, L::OPEN_FRAMES);
    m.spend(2 * JSR);
    anim::step(m, t);
    let dead = fort::dead(m, t);
    change_if(m, dead, L::RELEASE);
    let o = owner(m);
    let sway = m.read_u8(o + L::OWNER_FLAGS) & L::OWNER_SWAY != 0;
    m.spend(32);
    change_if(m, sway, L::SWAY);
    let landed = m.read_u8(o + L::OWNER_STATE) != L::STATE_PARACHUTE;
    m.spend(16);
    change_if(m, landed, L::FOLD);
    let gone = m.read_u8(o + L::OWNER_DEAD) & 1 != 0;
    m.spend(16);
    change_if(m, gone, L::RELEASE);
    m.spend(RTS);
    Flow::Return
}

/// Swinging. Original: `$038D88`.
pub fn sway(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    pick_frame(m, t, L::SWAY_FRAMES);
    m.spend(28);
    m.write_u32(t + T::HANDLER, L::SWAY_RUN);
    sway_run(m)
}

/// Original: `$038DB0`.
pub fn sway_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    follow_owner(m, t);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a.wrapping_sub(1));
    let ended = anim::step(m, t);
    change_if(m, ended, L::OPEN);
    m.spend(JSR);
    let dead = fort::dead(m, t);
    change_if(m, dead, L::RELEASE);
    let o = owner(m);
    // Exactly like the original: here it folds if the state is STILL the
    // parachute one (the `STATE_GONE` check is never met).
    let state = m.read_u8(o + L::OWNER_STATE);
    m.spend(32);
    if !branch(m, state != L::STATE_PARACHUTE) {
        m.spend(28 + 16);
        set_handler(m, L::FOLD);
        change_if(m, state == L::STATE_GONE, L::RELEASE);
    }
    let gone = m.read_u8(o + L::OWNER_DEAD) & 1 != 0;
    m.spend(16);
    change_if(m, gone, L::RELEASE);
    m.spend(RTS);
    Flow::Return
}

/// Folds on landing. Original: `$038E10`.
pub fn fold(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let o = owner(m);
    let f = m.read_u8(o + L::FACING) ^ 1;
    m.write_u8(t + L::FACING, f);
    anim::start(m, t, L::FOLD_SCRIPT);
    m.write_u32(t + T::HANDLER, L::FOLD_RUN);
    fold_run(m)
}

/// Original: `$038E32`.
pub fn fold_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(2 * JSR);
    follow_owner(m, t);
    if anim::step(m, t) {
        m.spend(BN + JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(BT + RTS);
    Flow::Return
}

/// Comes loose and falls on its own. Original: `$038E4A`.
pub fn release(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    let o = owner(m);
    let f = m.read_u8(o + L::FACING);
    m.write_u8(t + L::FACING, f);
    m.write_u8(t + L::BLINK, 0);
    anim::start(m, t, L::RELEASE_SCRIPT);
    m.write_u32(t + T::HANDLER, L::RELEASE_RUN);
    release_run(m)
}

/// Falls with the scene; blinks if `BLINK` asks for it. Original: `$038E6A`.
pub fn release_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR + 16);
    platforms::move_with_scene(m, t);
    let steady = m.read_u8(t + L::BLINK) == 0;
    let mut skip = false;
    if !branch(m, steady) {
        skip = m.read_u8(crate::layout::system::FRAME_COUNTER) & 1 != 0;
        m.spend(24);
        branch(m, skip);
    }
    if !skip {
        m.spend(JSR);
    }
    if !skip && anim::step(m, t) {
        m.spend(BN + JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(BT + RTS);
    Flow::Return
}
