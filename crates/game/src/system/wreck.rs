//! Collapsing wreckage (templates 23–26): waits for the scroll to bring it to
//! an X set by its record (`+$98` × 8 pixels before the right edge), collapses
//! dropping a piece that describes an arc from it and, at the end, the piece
//! releases a soldier (who jumps or enters jumping, by `+$86`) and disappears.
//! The breaking scripts release splinters through two script calls.
//!
//! Original: `Breakable_Tmpl23_078c98` … `Breakable_Chip_Run_078f2c` in
//! `asm/props/fx_explosions_platforms_crew_076000.s`.

use super::{anim, motion, platforms, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{task as T, wreck as L};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// End of the loops: removed if it has left by the left. Original: `$078C64`.
fn off_left(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(20);
    let x = m.read_u16(t + L::X).wrapping_add(L::OFF_LEFT);
    let out = (x as i16) < 0;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Templates 23–26: `soldier` = the released soldier jumps (`true`) or enters
/// jumping; `left` = facing left. Original: `Breakable_Tmpl23_078c98` (yes,
/// right), `Breakable_Tmpl24_078c78` (yes, left), `Breakable_Tmpl25_078ca2`
/// (no, right) and `Breakable_Tmpl26_078c88` (no, left).
pub fn init(m: &mut impl Machine, leaps: bool, left: bool) -> Flow {
    let t = m.task_register();
    m.spend(if left { 38 } else if leaps { 22 } else { 12 } + 96);
    m.write_u16(t + L::SOLDIER, u16::from(leaps));
    if left {
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f | 1);
    }
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f & !L::SPAWNING);
    anim::alloc_entry(m, t, L::GFX);
    anim::start(m, t, L::A_WAIT);
    set_handler(m, t, L::WAIT_LOOP);
    wait_loop(m)
}

/// Waits for the scroll to bring it to its X. Original:
/// `Breakable_Tmpl25_078ca2+$26`.
pub fn wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let at = L::RIGHT_EDGE.wrapping_sub(u16::from(m.read_u8(t + L::PARAM_A)) << 3);
    let mut r = m.regs();
    r.d[0] = u32::from(at);
    m.set_regs(r);
    let go = at >= m.read_u16(t + L::X);
    when(m, t, go, L::DESTROYED);
    m.spend(10);
    off_left(m, t)
}

/// Collapses and drops the piece. Original: `Breakable_Destroyed_078cf4`.
pub fn destroyed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    anim::start(m, t, L::A_DESTROYED);
    let p = tasks::spawn(m, L::PIECE, t);
    let k = m.read_u16(t + L::SOLDIER);
    m.write_u16(p + L::SOLDIER, k);
    set_handler(m, t, L::DESTROYED_LOOP);
    destroyed_loop(m)
}

/// Original: `Breakable_Destroyed_078cf4+$20`.
pub fn destroyed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FADE_OUT);
    m.spend(10);
    off_left(m, t)
}

/// Blinks for a few frames and is removed. Original:
/// `Breakable_FadeOut_078d2e`.
pub fn fade_out(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::FADE_TIMER, L::FADE_FRAMES);
    set_handler(m, t, L::FADE_OUT_LOOP);
    fade_out_loop(m)
}

/// Original: `Breakable_FadeOut_078d2e+$C`.
pub fn fade_out_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = m.read_u8(t + L::FADE_TIMER) == 0;
    if taken(m, go, 8) {
        return tasks::finish(m);
    }
    m.spend(10);
    off_left(m, t)
}

/// The piece: copies the parameters and facing of the wreckage and follows a
/// fixed arc relative to it. Original: `Breakable_Wreck_Fall_078d58`.
pub fn piece(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(344);
    anim::set_attr(m, t, L::ATTR_PIECE);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::PRIORITY);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | L::SPAWNING);
    anim::alloc_entry(m, t, L::PIECE_GFX);
    anim::start(m, t, L::A_PIECE);
    let o = m.read_u32(t + T::OWNER);
    for i in 0..L::PARAMS_LEN {
        let b = m.read_u8(o + L::PARAM_A + i);
        m.write_u8(t + L::PARAM_A + i, b);
    }
    let f = m.read_u16(o + L::FACING);
    m.write_u16(t + L::FACING, f);
    m.write_u32(t + L::PATH, L::PATH_START);
    set_handler(m, t, L::PIECE_LOOP);
    piece_loop(m)
}

/// Original: `Breakable_Wreck_Fall_078d58+$60`.
pub fn piece_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let p = m.read_u32(t + L::PATH);
    let mut dx = m.read_u16(p);
    let dy = m.read_u16(p + 2);
    let p = p + 4;
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, left, 4) {
        dx = dx.wrapping_neg();
    }
    let o = m.read_u32(t + T::OWNER);
    m.spend(86);
    let x = dx.wrapping_add(m.read_u16(o + L::X));
    let y = dy.wrapping_add(m.read_u16(o + L::Y));
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    m.write_u32(t + L::PATH, p);
    let mut r = m.regs();
    r.a[0] = p;
    r.a[1] = o;
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(x);
    r.d[1] = (r.d[1] & 0xFFFF_0000) | u32::from(y);
    m.set_regs(r);
    let end = branch(m, p >= L::PATH_END);
    m.spend(if end { 36 } else { 32 });
    anim::step(m, t);
    if !end {
        return Flow::Return;
    }
    // End of the arc: releases the soldier and is removed.
    let leap = m.read_u16(t + L::SOLDIER) == 1;
    let set = if branch(m, !leap) { 52 } else { 62 };
    m.spend(set + 124);
    let h = if leap { L::SOLDIER_LEAP } else { L::SOLDIER_JUMP_IN };
    let s = tasks::spawn_marked(m, h);
    anim::copy_sprite_pos(m, t, s);
    for i in 1..L::PARAMS_LEN {
        let b = m.read_u8(t + L::PARAM_A + i);
        m.write_u8(s + L::PARAM_A + i, b);
    }
    tasks::finish(m)
}

/// Script call: releases a splinter at `+$74`/`+$78` (relative to it, X
/// reversed if facing left) with its facing (or the opposite if `flip`).
/// Returns the splinter. Original: `Breakable_Cb_SpawnChip_078ede` /
/// `Breakable_Cb_SpawnChipFlip_078f14`.
pub fn spawn_chip(m: &mut impl Memory, t: u32, flip: bool) -> (u32, u16, u16) {
    m.spend(if flip { 74 } else { 52 } + 40);
    let c = tasks::spawn(m, L::CHIP, t);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(c + L::FACING, if flip { f ^ 1 } else { f });
    let mut dx = m.read_u16(t + L::CHIP_DX);
    let dy = m.read_u16(t + L::CHIP_DY);
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, left, 4) {
        dx = dx.wrapping_neg();
    }
    m.spend(64);
    let x = dx.wrapping_add(m.read_u16(t + L::X));
    let y = dy.wrapping_add(m.read_u16(t + L::Y));
    m.write_u16(c + L::X, x);
    m.write_u16(c + L::Y, y);
    (c, x, y)
}

/// Splinter: falls with a script and is removed on touching something or at the
/// script's end. Original: `Breakable_Chip_Run_078f2c`.
pub fn chip(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::ACC_Y, L::CHIP_ACC_Y);
    anim::start(m, t, L::A_CHIP);
    set_handler(m, t, L::CHIP_LOOP);
    chip_loop(m)
}

/// Original: `Breakable_Chip_Run_078f2c+$20`.
pub fn chip_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let mut r = m.regs();
    r.a[5] = crate::layout::collision::SCRATCH_BASE;
    m.set_regs(r);
    let at = (r.d[3] as u16, r.d[4] as u16);
    let hit = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    if taken(m, hit, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    let end = anim::step(m, t);
    if taken(m, end, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}
