//! Path interpreter: moves an entity along a script of commands (heading,
//! straight legs, arcs, waits, writes to the task, calls and sounds) at the
//! speed in `+$36`, in polar coordinates.
//!
//! The script lives in `+$90`; `+$94`.l accumulates the distance of the current
//! leg (in 1/256, without the low byte) and `+$94`.w is the counter of the wait
//! command. Every frame advances `+$36` pixels: if a leg ends sooner, the rest
//! goes to the next command.
//!
//! Original: `PathScript_StepCtx_078f8a`, `PathScript_Step_078f90` and its
//! commands `PathScript_Op*` (`$079000`–`$0791E0`)
//! (`asm/props/fx_explosions_platforms_crew_076000.s`).

use super::{platforms, sound};
use crate::layout::{path_script as L, trig};
use crate::cycles::{branch, taken};
use crate::mem::Machine;

/// Adds `v` (16.16, already rounded) to a 16.8 coordinate: the low byte of
/// `v`'s integer part goes to the fraction and the carry to the coordinate
/// (`add.b` + `addx.w`).
fn add_fixed(m: &mut impl Machine, t: u32, pos: u32, sub: u32, v: i32) {
    let (f, carry) = m.read_u8(t + sub).overflowing_add((v >> 8) as u8);
    m.write_u8(t + sub, f);
    let p = m.read_u16(t + pos).wrapping_add((v >> 16) as u16).wrapping_add(u16::from(carry));
    m.write_u16(t + pos, p);
}

/// Advances `dist` pixels with heading `angle` (1/256 of a turn), rounding away
/// from zero. Original: `PathScript_IntegratePolar_0791e0`.
pub fn integrate(m: &mut impl Machine, t: u32, dist: u16, angle: u8) {
    let i = u32::from(angle) * 2;
    let s = m.read_u16(trig::SIN + i) as i16;
    let c = m.read_u16(trig::COS + i) as i16;
    m.spend(232 + 16 + 160);
    let mut round = |v: i32| v.wrapping_add(if taken(m, v < 0, 4) { 0x80 } else { 0x7F });
    let dy = round(i32::from(s) * i32::from(dist as i16));
    let dx = round(i32::from(c) * i32::from(dist as i16));
    add_fixed(m, t, L::Y, L::SUB_Y, dy);
    add_fixed(m, t, L::X, L::SUB_X, dx);
}

/// Covers a leg that ends when the accumulated distance reaches `target`. If
/// what is left fits in `d5`, covers it, empties the accumulator and returns
/// how much it spent; otherwise covers the whole `d5` and accumulates it.
/// Original: the common end of `PathScript_OpMoveLen_079106` and
/// `PathScript_OpArc_07917a` (`$07915C`).
fn segment(m: &mut impl Machine, t: u32, target: u32, d5: u16) -> Option<u16> {
    let done = m.read_u32(t + L::DIST) & 0xFFFF_FF00;
    let left = target.wrapping_sub(done);
    let far = branch(m, left >= 0x100_0000);
    if !far {
        m.spend(26);
    }
    if !far && !branch(m, d5 < (left >> 8) as u16) {
        let left = (left >> 8) as u16;
        m.write_u8(t + L::DIST_FRAC, 0);
        m.write_u16(t + L::DIST, 0);
        let a = m.read_u8(t + L::ANGLE);
        integrate(m, t, left, a);
        return Some(left);
    }
    m.spend(82 + 36);
    let acc = m.read_u32(t + L::DIST).wrapping_add(u32::from(d5) << 8);
    m.write_u32(t + L::DIST, acc);
    let a = m.read_u8(t + L::ANGLE);
    integrate(m, t, d5, a);
    None
}

/// Task field written by commands 5 to 7 (the original stops with `trap #15`
/// past `+$A0`).
fn field(t: u32, off: u16) -> u32 {
    assert!(off < L::FIELDS, "path command with a field outside the task");
    t + u32::from(off)
}

/// One frame of `t`'s path. Returns `true` (the original's C) when the script
/// ends (command 10). Original: `PathScript_Step_078f90`.
pub fn step(m: &mut impl Machine, t: u32) -> bool {
    m.spend(28);
    let mut d5 = m.read_u16(t + L::SPEED);
    let mut a0 = m.read_u32(t + L::SCRIPT);
    loop {
        let op = m.read_u8(a0);
        assert!(op < L::OPS, "path command {op} (the original stops with trap #15)");
        m.spend(32 + 10 + 44);
        let next = match op {
            // Heading (word: high byte = angle).
            0 => {
                m.spend(80);
                let a = m.read_u8(a0 + 1);
                m.write_u16(t + L::ANGLE, u16::from(a) << 8);
                a0 + 2
            }
            // Straight leg of `w2` × 256 (in 1/256 of a pixel).
            1 => {
                m.spend(8);
                if branch(m, d5 == 0) {
                    m.spend(36);
                    return false;
                }
                m.spend(60);
                let target = u32::from(m.read_u16(a0 + 2)) << 16;
                match segment(m, t, target, d5) {
                    Some(used) => d5 -= used,
                    None => return false,
                }
                m.spend(130);
                a0 + 4
            }
            // Arc: legs of `w4` pixels turning by `b1` up to heading `b2`.
            2 => {
                m.spend(8);
                if branch(m, d5 == 0) {
                    m.spend(36);
                    return false;
                }
                m.spend(82);
                let target = u32::from(m.read_u16(a0 + 4)) << 8;
                match segment(m, t, target, d5) {
                    Some(used) => d5 -= used,
                    None => return false,
                }
                m.spend(144);
                let a = m.read_u8(t + L::ANGLE).wrapping_add(m.read_u8(a0 + 1));
                m.write_u8(t + L::ANGLE, a);
                let more = a != m.read_u8(a0 + 2);
                m.spend(10);
                if branch(m, more) {
                    // Goes on along the same arc with what is left.
                    continue;
                }
                m.spend(24);
                a0 + 6
            }
            // Waits `w2` frames.
            3 => {
                m.spend(36 + 36);
                let n = m.read_u16(t + L::DIST).wrapping_add(1);
                m.write_u16(t + L::DIST, n);
                let wait = m.read_u16(a0 + 2) > n;
                if branch(m, wait) {
                    return false;
                }
                m.spend(36);
                m.write_u16(t + L::DIST, 0);
                m.write_u32(t + L::SCRIPT, a0 + 4);
                return false;
            }
            // Jump.
            4 => {
                m.spend(42);
                a0 = m.read_u32(a0 + 2);
                m.write_u32(t + L::SCRIPT, a0);
                continue;
            }
            // Writes to the task: long, word and byte.
            5 => {
                m.spend(36 + 10 + 52);
                let v = m.read_u32(a0 + 4);
                let f = field(t, m.read_u16(a0 + 2));
                m.write_u32(f, v);
                a0 + 8
            }
            6 => {
                m.spend(32 + 10 + 48);
                let v = m.read_u16(a0 + 2);
                let f = field(t, m.read_u16(a0 + 4));
                m.write_u16(f, v);
                a0 + 6
            }
            7 => {
                m.spend(32 + 10 + 48);
                let v = m.read_u8(a0 + 1);
                let f = field(t, m.read_u16(a0 + 2));
                m.write_u8(f, v);
                a0 + 4
            }
            // Call to a routine with `a6` = the task.
            8 => {
                m.spend(106);
                let routine = m.read_u32(a0 + 2);
                let mut r = m.regs();
                r.a[6] = t;
                r.a[0] = a0;
                r.d[5] = (r.d[5] & 0xFFFF_0000) | u32::from(d5);
                m.call_original(routine, &mut r);
                a0 + 6
            }
            // Sound.
            9 => {
                m.spend(102);
                let code = m.read_u16(a0 + 2);
                sound::play(m, code);
                a0 + 4
            }
            // End: advances what is left and finishes.
            _ => {
                m.spend(68);
                let a = m.read_u8(t + L::ANGLE);
                integrate(m, t, d5, a);
                return true;
            }
        };
        a0 = next;
        m.write_u32(t + L::SCRIPT, a0);
    }
}

/// Follows the scenery and takes one step of the path. Original:
/// `PathScript_StepCtx_078f8a`.
pub fn step_ctx(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16);
    platforms::move_with_scene(m, t);
    step(m, t)
}
