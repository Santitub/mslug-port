//! Per-entry palettes and fades.
//!
//! Each entry of the sprite table (`sprites::TABLE`) has its palette (the same
//! position in `palette::SHADOW`). Every frame, before drawing, [`update_all`]
//! goes through the entries and, by their flags, loads the colours from ROM,
//! advances a fade of the entry to other colours or clears the palette. During
//! a full-screen fade (to black or white), the colours are darkened or
//! lightened by each component's level.
//!
//! Original: `PalSlot_UpdateAll_002c86`, `$0133B0` (load), `$0133E6` (clear),
//! `$013408` (fade step of an entry), `$013480` (interpolate), `$013504` (one
//! colour), `$013624` (darken), `$013694` (lighten), `$01387E` (clear the other
//! bank to white).

use super::irq;
use crate::cycles::{dbra, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR, RTS};
use crate::layout::{hw, palette as P, routine, sprites as S};
use crate::mem::{Machine, Memory};
use crate::Flow;

/// Entry `off` (byte offset within the table).
fn flags(m: &mut impl Memory, off: u32) -> u8 {
    m.read_u8(S::TABLE + off)
}

fn set_flags(m: &mut impl Memory, off: u32, f: u8) {
    m.write_u8(S::TABLE + off, f);
}

/// Neo Geo colour of an RGB555 colour (`v`, the original indexes with `add.w`).
fn to_neogeo(m: &mut impl Memory, v: u16) -> u16 {
    m.read_u16(P::RGB555_TO_NEOGEO + u32::from(v.wrapping_mul(2)))
}

/// Joins three components like the original (`lsl.w #5` / `or.b`).
fn pack(r: u8, g: u8, b: u8) -> u16 {
    let v = (u16::from(r) << 5) | u16::from(g);
    (v << 5) | u16::from(b)
}

/// Step `k` of the advance table for a distance `n`.
fn step_value(m: &mut impl Memory, n: u16, k: u8) -> u8 {
    let table = m.read_u32(P::STEP_TABLES + u32::from(n.wrapping_mul(4)));
    m.read_u8(table + u32::from(k))
}

/// Darkens a colour by the fade levels. Original: `$013624`.
fn darken(m: &mut impl Memory, r: u8, g: u8, b: u8) -> u16 {
    // Cycles: without branches (with the `rts`).
    m.spend(370);
    let mut c = [r, g, b];
    for (k, x) in c.iter_mut().enumerate() {
        let level = m.read_u8(P::FADE_LEVEL[k]);
        *x = x.wrapping_sub(step_value(m, u16::from(*x), level));
    }
    let hi = ((u16::from(c[0]) << 5) | u16::from(c[1])) << 5;
    (u16::from(c[2]) & u16::from(P::COMPONENT_MAX)) | hi
}

/// Lightens a colour by the fade levels. Original: `$013694`.
fn lighten(m: &mut impl Memory, r: u8, g: u8, b: u8) -> u16 {
    // Cycles: without branches (with the `rts`).
    m.spend(370);
    let mut c = [r, g, b];
    for (k, x) in c.iter_mut().enumerate() {
        let level = m.read_u8(P::FADE_LEVEL[k]);
        let n = u16::from(P::COMPONENT_MAX.wrapping_sub(*x));
        *x = x.wrapping_add(step_value(m, n, level));
    }
    let hi = ((u16::from(c[0]) << 5) | u16::from(c[1])) << 5;
    (u16::from(c[2]) & u16::from(P::COMPONENT_MAX)) | hi
}

/// Colour `k` (1..15) of the ROM at `colors`.
fn source(m: &mut impl Memory, colors: u32, k: u32) -> (u8, u8, u8) {
    let a = colors + k * P::SOURCE_COLOR_SIZE;
    (m.read_u8(a), m.read_u8(a + 1), m.read_u8(a + 2))
}

/// Palette marked as modified.
fn mark(m: &mut impl Memory, off: u32) {
    m.write_u16(P::SHADOW + off, 1);
}

/// Loads colours 1..15 from ROM as they are. Original: `$0133B0`.
pub fn load(m: &mut impl Memory, off: u32) {
    m.spend(24 + 15 * 116 + dbra(15) + 18 + 8 + RTS);
    let colors = m.read_u32(S::TABLE + off + P::ENTRY_COLORS);
    for k in 1..P::COLORS {
        let (r, g, b) = source(m, colors, k);
        let c = to_neogeo(m, pack(r, g, b));
        m.write_u16(P::SHADOW + off + k * 2, c);
    }
    let f = flags(m, off);
    set_flags(m, off, f & !P::E_LOAD);
    mark(m, off);
}

/// Loads colours 1..15 passed through the screen fade. Original: loops of
/// `PalSlot_UpdateAll` (`+$178`, `+$24A`).
fn load_faded(m: &mut impl Memory, off: u32, white: bool) {
    // Cycles: preparing (24), each colour (reading it and the `jsr`, 48;
    // converting it 44 to black, 26 to white) and marking (18 + 8).
    // Lightening/darkening count their own.
    m.spend(24 + 15 * (48 + if white { 26 } else { 44 }) + dbra(15) + 18 + 8);
    let colors = m.read_u32(S::TABLE + off + P::ENTRY_COLORS);
    for k in 1..P::COLORS {
        let (r, g, b) = source(m, colors, k);
        let v = if white { lighten(m, r, g, b) } else { darken(m, r, g, b) };
        let c = to_neogeo(m, v);
        m.write_u16(P::SHADOW + off + k * 2, c);
    }
    let f = flags(m, off);
    set_flags(m, off, f & !P::E_LOAD);
    mark(m, off);
}

/// Clears the palette (colours to 0) and leaves the entry unused. Original:
/// `$0133E6`.
pub fn clear(m: &mut impl Memory, off: u32) {
    m.spend(4 + 8 + 4 + 8 + 7 * 12 + 14 + 8 + RTS);
    for k in 1..P::COLORS {
        m.write_u16(P::SHADOW + off + k * 2, 0);
    }
    set_flags(m, off, P::E_CLEARED);
    mark(m, off);
}

/// A colour partway between `src` and `dst` at step `k`; also says whether it
/// has arrived. Original: a third of `$013504`.
fn approach(m: &mut impl Memory, src: u8, dst: u8, k: u8) -> (u8, bool) {
    // Cycles: reading both (36), subtracting and, if they differ, the sign, the
    // table (60) and the result.
    let diff = u16::from(dst).wrapping_sub(u16::from(src));
    if diff == 0 {
        m.spend(36 + BT + 12);
        return (dst, true);
    }
    let (n, neg) = if (diff as i16) < 0 { (diff.wrapping_neg(), true) } else { (diff, false) };
    let mut q = step_value(m, n, k);
    if neg {
        q = q.wrapping_neg();
    }
    let v = src.wrapping_add(q);
    let sign = if neg { BN + 8 + 60 + BN + 4 } else { BT + 60 + BT };
    m.spend(36 + BN + sign + 8 + if v == dst { BN + 12 } else { BT + 4 });
    if v == dst {
        (dst, true)
    } else {
        (v, false)
    }
}

/// Writes to the palette the 16 colours partway between the entry's and the
/// destination ones at step `step`; returns whether they have all arrived.
/// Original: `$013480` + `$013504`.
fn interpolate(m: &mut impl Memory, off: u32, step: u8) -> bool {
    let src = m.read_u32(S::TABLE + off + P::ENTRY_COLORS);
    let dst = m.read_u32(S::TABLE + off + P::ENTRY_TARGET);
    let mode = m.read_u8(P::FADE_MODE);
    let mut all = true;
    // Cycles: entry (56) and exit (70); per colour the `jsr` to `$013504`, its
    // entry (34) and exit (48), the `jsr` to lighten/darken or join (40) and
    // writing (70 + `dbra`).
    m.spend(56 + dbra(P::COLORS) + 70);
    // With step 0 the original computes nothing (repeats the previous colour).
    let mut c = [0u8; 3];
    for k in 0..P::COLORS {
        let mut done = false;
        m.spend(JSR + 34 + 24 + 16 + 70);
        m.spend(match mode {
            0 => BT + 40,
            P::FADE_TO_WHITE => BN + 20 + BT + JSR + BRA,
            _ => BN + 20 + BN + JSR + BRA,
        });
        if step == 0 {
            m.spend(BT + 48);
        }
        if step != 0 {
            let k5 = (step & P::COMPONENT_MAX).wrapping_sub(1);
            let mut reached = 0;
            for i in 0..3 {
                let a = src + k * P::SOURCE_COLOR_SIZE + i;
                let b = dst + k * P::SOURCE_COLOR_SIZE + i;
                let (s, d) = (m.read_u8(a), m.read_u8(b));
                let (v, r) = approach(m, s, d, k5);
                c[i as usize] = v;
                reached += u8::from(r);
            }
            done = reached == 3;
            m.spend(BN + 16 + 24 + if done { BN + 48 } else { BT + 48 });
        }
        let [r, g, b] = c.map(|x| x & P::COMPONENT_MAX);
        let v = match mode {
            0 => pack(r, g, b),
            P::FADE_TO_WHITE => lighten(m, r, g, b),
            _ => darken(m, r, g, b),
        };
        let color = m.read_u16(P::RGB555_TO_NEOGEO + u32::from(v) * 2);
        m.write_u16(P::SHADOW + off + k * 2, color);
        all &= done;
    }
    mark(m, off);
    all
}

/// Advances an entry's fade to its destination colours; at the end, those
/// become its own and are loaded. Original: `$013408`.
pub fn fade_step(m: &mut impl Memory, off: u32) {
    let e = S::TABLE + off;
    m.spend(20 + 14 + 8);
    let finished = 'step: {
        if m.read_u16(e + P::ENTRY_PERIOD) == P::NO_FADE {
            m.spend(BT);
            break 'step true;
        }
        let t = m.read_u16(e + P::ENTRY_TIMER).wrapping_sub(1);
        m.write_u16(e + P::ENTRY_TIMER, t);
        m.spend(BN + 14 + 14);
        if t != 0 {
            m.spend(BT + 20 + RTS);
            break 'step false;
        }
        let period = m.read_u16(e + P::ENTRY_PERIOD);
        m.write_u16(e + P::ENTRY_TIMER, period);
        let raw = m.read_u8(e + P::ENTRY_STEP_INC);
        let inc = match raw {
            0 => 1,
            x => x,
        };
        let step = m.read_u8(e + P::ENTRY_STEP).wrapping_add(inc);
        m.write_u8(e + P::ENTRY_STEP, step);
        m.spend(BN + 14 + 14 + 14 + if raw == 0 { BN + 4 } else { BT } + 14 + 18);
        if step as i8 >= P::FADE_STEPS {
            m.spend(BT);
            break 'step true;
        }
        m.spend(BN + 18 + 18 + 14 + JSR);
        let all = interpolate(m, off, step);
        m.spend(4 + if all { BT } else { BN + 20 + RTS });
        all
    };
    if finished {
        m.spend(18 + 18 + 18 + 18 + 14 + 20 + RTS);
        let target = m.read_u32(e + P::ENTRY_TARGET);
        m.write_u32(e + P::ENTRY_COLORS, target);
        let f = flags(m, off);
        set_flags(m, off, (f & !P::E_FADING) | P::E_LOAD);
        m.write_u16(e + P::ENTRY_PERIOD, 0);
    }
}

/// Entries checked: the first `SCANNED` and then the background one. Cycles:
/// preparing (28), per entry `addi` + `dbra`, and between the two passes `tst`
/// + `bne` and preparing the background one (`between` is what comes before the
/// `tst`: 16 in the passes with a fade).
fn for_each_entry<M: Memory>(m: &mut M, between: u32, mut f: impl FnMut(&mut M, u32)) {
    m.spend(28 + P::SCANNED * 8 + dbra(P::SCANNED));
    for i in 0..P::SCANNED {
        f(m, i * S::SIZE);
    }
    m.write_u8(P::BACKDROP_PASS, 0xFF);
    m.spend(between + 16 + BN + 16 + 20 + 4 + 4 + BRA + 8 + dbra(1) + between + 16 + BT);
    f(m, P::BACKDROP * S::SIZE);
}

/// Without a screen fade: entry fades, loads and clears.
fn update_plain(m: &mut impl Memory, off: u32) {
    // Cycles: each `btst` 18 plus its branch; before each `jsr` preparing its
    // registers and afterwards marking (16).
    let f = flags(m, off);
    if f & P::E_SKIP != 0 {
        m.spend(18 + BT);
        return;
    }
    m.spend(18 + BN + 18);
    if f & P::E_FADING != 0 {
        m.spend(BN + JSR);
        fade_step(m, off);
        m.write_u8(P::ANY_DIRTY, 0xFF);
        m.spend(16);
    } else {
        m.spend(BT);
    }
    m.spend(18);
    if flags(m, off) & P::E_LOAD != 0 {
        m.spend(BN + 18 + 20 + 8 + JSR);
        load(m, off);
        m.write_u8(P::ANY_DIRTY, 0xFF);
        m.spend(16);
    } else {
        m.spend(BT);
    }
    m.spend(18);
    if flags(m, off) & P::E_CLEAR != 0 {
        m.spend(BN + 20 + 8 + JSR);
        clear(m, off);
        m.write_u8(P::ANY_DIRTY, 0xFF);
        m.spend(16);
    } else {
        m.spend(BT);
    }
}

/// With a screen fade: all the palettes are recomputed every frame (except
/// those that do not follow it, which only load if due).
fn update_faded(m: &mut impl Memory, off: u32, white: bool) {
    // Cycles: as in [`update_plain`]; the branches with a call end with a `bra`
    // to the end of the entry.
    if flags(m, off) & P::E_SKIP != 0 {
        m.spend(18 + BT);
        return;
    }
    m.spend(18 + BN + 18);
    if flags(m, off) & P::E_FADING != 0 {
        m.spend(BN + JSR);
        fade_step(m, off);
    } else {
        m.spend(BT);
    }
    let f = flags(m, off);
    m.spend(18);
    if f & P::E_FADING != 0 {
        m.spend(BT);
        return;
    }
    m.spend(BN + 18 + 20 + 8 + 18);
    if f & P::E_CLEAR != 0 {
        m.spend(BN + JSR + BRA);
        clear(m, off);
    } else if f & P::E_NO_SCREEN_FADE != 0 {
        m.spend(BT + 18 + BN + 18);
        if f & P::E_LOAD != 0 {
            m.spend(BN + JSR + BRA);
            load(m, off);
        } else {
            m.spend(BT);
        }
    } else {
        m.spend(BT + 18 + BT);
        load_faded(m, off, white);
    }
}

/// Updates all the palettes for this frame. Original:
/// `PalSlot_UpdateAll_002c86`.
pub fn update_all(m: &mut impl Machine) {
    m.spend(20);
    if m.read_u8(P::FADE_STEP) != P::FADE_STEP_DONE {
        m.spend(BN + 20 + JSR);
        let t = m.task_register();
        irq::defer(m, routine::PAL_BANK_CLEAR_STEP, t);
    } else {
        m.spend(BT);
    }
    m.write_u8(P::BACKDROP_PASS, 0);
    m.write_u8(P::ANY_DIRTY, 0);
    // At the end: copying the mode (28) and `rts`.
    m.spend(4 + 16 + 16 + 16 + 28 + RTS);
    let mut mode = m.read_u8(P::FADE_MODE);
    if mode == 0 {
        let prev = m.read_u8(P::FADE_MODE_PREV);
        m.spend(BN + 16);
        if prev == 0 || prev == P::FADE_PREV_IGNORED {
            m.spend(if prev == 0 { BT } else { BN + 8 + BT });
            for_each_entry(m, 0, |m, off| update_plain(m, off));
            let mode = m.read_u8(P::FADE_MODE);
            m.write_u8(P::FADE_MODE_PREV, mode);
            return;
        }
        m.spend(BN + 8 + BN + 4 + 16 + 16 + 16 + BRA);
        // A fade has just ended: one more pass with the levels at 0 (the
        // colours go back to the ROM ones).
        for a in P::FADE_LEVEL {
            m.write_u8(a, 0);
        }
        mode = prev;
    } else {
        m.spend(BT);
    }
    let white = mode == P::FADE_TO_WHITE;
    m.spend(8 + if white { BT } else { BN });
    for_each_entry(m, 16, |m, off| {
        update_faded(m, off, white);
    });
    // The original marks it after each pass (the normal one and the background
    // one).
    m.write_u8(P::ANY_DIRTY, 0xFF);
    let mode = m.read_u8(P::FADE_MODE);
    m.write_u8(P::FADE_MODE_PREV, mode);
}

/// Has the clearing of the other bank ended (or was there none)? Original:
/// `$0138E6` (returns C = yes).
pub fn bank_clear_done(m: &mut impl Memory) -> bool {
    let done = m.read_u8(P::FADE_STEP) == P::FADE_STEP_DONE;
    m.spend(20 + 36);
    crate::cycles::branch(m, done)
}

/// Clears to white 16 palettes of the other palette RAM bank (one batch per
/// vblank, up to 256). Original: `$01387E`.
pub fn clear_bank_step(m: &mut impl Memory) {
    m.write_u8(hw::PAL_BANK0, 1);
    m.spend(90);
    let step = u32::from(m.read_u8(P::FADE_STEP));
    let base = hw::PALETTE_RAM + step * P::BANK_CLEAR_PALETTES * P::SIZE;
    for p in 0..P::BANK_CLEAR_PALETTES {
        for k in (0..P::COLORS).step_by(2) {
            let c = if k == 0 { 0 } else { P::WHITE };
            m.write_u32(base + p * P::SIZE + k * 2, (u32::from(c) << 16) | u32::from(P::WHITE));
            m.spend(12);
        }
        m.spend(crate::cycles::dbra_step(p, P::BANK_CLEAR_PALETTES));
    }
    m.write_u8(hw::PAL_BANK1, 1);
    m.spend(52 + 16);
    let n = m.read_u8(P::FADE_STEP).wrapping_add(1);
    let more = (n as i8) < P::BANK_CLEAR_STEPS as i8;
    crate::cycles::taken(m, !more, 16);
    m.write_u8(P::FADE_STEP, if more { n } else { P::FADE_STEP_DONE });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn load_converts_and_marks() {
        let mut m = TestMachine::default();
        let off = 3 * S::SIZE;
        m.write_u32(S::TABLE + off + P::ENTRY_COLORS, 0x20_0000);
        // Colour 1 = (1, 2, 3); the conversion table returns 0xABCD.
        m.write_u8(0x20_0004, 1);
        m.write_u8(0x20_0005, 2);
        m.write_u8(0x20_0006, 3);
        m.write_u16(P::RGB555_TO_NEOGEO + u32::from(pack(1, 2, 3)) * 2, 0xABCD);
        set_flags(&mut m, off, P::E_LOAD);
        load(&mut m, off);
        assert_eq!(m.read_u16(P::SHADOW + off + 2), 0xABCD);
        assert_eq!(m.read_u16(P::SHADOW + off), 1);
        assert_eq!(flags(&mut m, off), 0);
    }

    #[test]
    fn bank_clear_ends_after_sixteen_steps() {
        let mut m = TestMachine::default();
        m.write_u8(P::FADE_STEP, 15);
        clear_bank_step(&mut m);
        assert_eq!(m.read_u8(P::FADE_STEP), P::FADE_STEP_DONE);
        assert_eq!(m.read_u16(hw::PALETTE_RAM + 15 * 16 * P::SIZE + 2), P::WHITE);
    }
}

/// Creates a palette fade task of type `kind` (see `fade::SPAWNERS`), child of
/// `parent`, with its parameter. Returns the task. Original: `$05239E`,
/// `$0523B2`, `$0523C6`, `$0523DA`.
pub fn spawn_fade(m: &mut impl Memory, kind: usize, parent: u32, param: u16) -> u32 {
    m.spend(86);
    use crate::layout::fade as FD;
    let t = super::tasks::spawn(m, FD::SPAWNERS[kind].1, parent);
    m.write_u16(t + FD::PARAM, param);
    t
}

/// Full-screen fade tasks: with `out` the level goes from 0 to `$1F` (and the
/// mode stays), otherwise it goes from `$1F` to 0 and the mode is removed at
/// the end. `white` picks the colour. Original: `$0523EE`, `$0523FA` (out) and
/// `$0524AA`, `$0524B6` (in).
pub fn fade_task(m: &mut impl Machine, out: bool, white: bool) -> Flow {
    use crate::layout::fade as FD;
    let t = m.task_register();
    m.spend(if white { 16 } else { 26 } + 88 + if out { 72 } else { 88 });
    m.write_u8(P::FADE_MODE, if white { FD::MODE_WHITE } else { FD::MODE_BLACK });
    let start = if out { 0 } else { FD::LEVEL_MAX as u8 };
    for l in P::FADE_LEVEL {
        m.write_u8(l, start);
    }
    m.write_u8(FD::READY, 0);
    let mut step = 1;
    let rate = m.read_u16(t + FD::RATE);
    if crate::cycles::taken(m, rate <= FD::SPEEDS_LAST, 72) {
        let e = FD::SPEEDS + u32::from(rate) * 4;
        step = m.read_u16(e);
        let r = m.read_u16(e + 2);
        m.write_u16(t + FD::RATE, r);
    }
    let r = m.read_u16(t + FD::RATE);
    m.write_u16(t + FD::WAIT, r);
    m.write_u16(t + FD::DONE, 0);
    m.write_u16(t + FD::STEP, step);
    if out {
        m.write_u32(t + crate::layout::task::HANDLER, FD::LOOP_OUT);
        fade_loop(m, true)
    } else {
        m.write_u32(t + crate::layout::task::HANDLER, FD::LOOP_IN);
        Flow::Return
    }
}

/// Every `RATE` frames moves the level one step; at the end leaves the fade
/// ready and the task is removed. Original: `$052454` / `$052514`.
pub fn fade_loop(m: &mut impl Machine, out: bool) -> Flow {
    use crate::layout::fade as FD;
    let t = m.task_register();
    m.spend(12);
    let w = m.read_u16(t + FD::WAIT).wrapping_sub(1);
    m.write_u16(t + FD::WAIT, w);
    if crate::cycles::branch(m, w != 0) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(108);
    let r = m.read_u16(t + FD::RATE);
    m.write_u16(t + FD::WAIT, r);
    let step = m.read_u16(t + FD::STEP);
    for l in P::FADE_LEVEL {
        let v = m.read_u8(l);
        m.write_u8(l, if out { v.wrapping_add(step as u8) } else { v.wrapping_sub(step as u8) });
    }
    let done = m.read_u16(t + FD::DONE).wrapping_add(step);
    m.write_u16(t + FD::DONE, done);
    if crate::cycles::branch(m, (done as i16) < FD::LEVEL_MAX as i16) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(if out { 76 } else { 92 });
    if out {
        for l in P::FADE_LEVEL {
            m.write_u8(l, FD::LEVEL_MAX as u8);
        }
    } else {
        m.write_u8(P::FADE_MODE, 0);
        for l in P::FADE_LEVEL {
            m.write_u8(l, 0);
        }
    }
    m.write_u8(FD::READY, 0xFF);
    super::tasks::finish(m)
}

/// Creates, as a child of `parent`, the task that fades the whole screen to
/// colour `(r, g, b)` (levels from 0 to `$1F`) in `frames` frames. Returns the
/// task. Original: `$052580`.
pub fn spawn_to_color(m: &mut impl Memory, parent: u32, color: (u16, u16, u16), frames: u16) -> u32 {
    m.spend(136);
    use crate::layout::fade as FD;
    let t = super::tasks::spawn(m, FD::TO_COLOR_TASK, parent);
    for (f, v) in FD::TC_TARGET.into_iter().zip([color.0, color.1, color.2]) {
        m.write_u16(t + f, v);
    }
    m.write_u16(t + FD::TC_FRAMES, frames);
    t
}

/// Fade to a colour: takes the starting levels and computes each component's
/// step (signed 8.8). Original: `PalFade_ToColor_Task_0525a4`.
pub fn to_color(m: &mut impl Machine) -> Flow {
    use crate::layout::fade as FD;
    let t = m.task_register();
    m.spend(942 - 3 * 140);
    m.write_u8(P::FADE_MODE, FD::MODE_COLOR);
    for k in 0..3 {
        let v = m.read_u8(P::FADE_LEVEL[k]);
        m.write_u8(t + FD::TC_START[k], v);
    }
    for f in FD::TC_ACC {
        m.write_u16(t + f, 0);
    }
    let frames = i32::from(m.read_u16(t + FD::TC_FRAMES) as i16);
    for k in 0..3 {
        let level = u16::from(m.read_u8(P::FADE_LEVEL[k])) << 8;
        let target = m.read_u16(t + FD::TC_TARGET[k]) << 8;
        let d = i32::from(level.wrapping_sub(target) as i16);
        // `divs.w`: if the quotient does not fit (or it divides by 0) the
        // dividend stays.
        let q = if frames != 0 { d / frames } else { d };
        m.spend(if (-0x8000..0x8000).contains(&q) { 140 } else { 76 });
        let step = if (-0x8000..0x8000).contains(&q) { q as u16 } else { d as u16 };
        m.write_u16(t + FD::TC_STEP[k], step);
    }
    m.write_u32(t + crate::layout::task::HANDLER, FD::TO_COLOR_LOOP);
    to_color_loop(m)
}

/// Every frame advances the levels; on the last one sets the exact colour and
/// goes to the end. Original: `PalFade_ToColor_Task_0525a4+$88`.
pub fn to_color_loop(m: &mut impl Machine) -> Flow {
    use crate::layout::fade as FD;
    let t = m.task_register();
    m.spend(12);
    let n = m.read_u16(t + FD::TC_FRAMES).wrapping_sub(1);
    m.write_u16(t + FD::TC_FRAMES, n);
    if crate::cycles::branch(m, n == 0) {
        m.spend(128);
        for k in 0..3 {
            let v = m.read_u16(t + FD::TC_TARGET[k]) as u8;
            m.write_u8(P::FADE_LEVEL[k], v);
        }
        m.write_u32(t + crate::layout::task::HANDLER, FD::TO_COLOR_END);
        return Flow::Return;
    }
    m.spend(286);
    for k in 0..3 {
        let a = m.read_u16(t + FD::TC_ACC[k]).wrapping_add(m.read_u16(t + FD::TC_STEP[k]));
        m.write_u16(t + FD::TC_ACC[k], a);
    }
    for k in 0..3 {
        let a = ((m.read_u16(t + FD::TC_ACC[k]) as i16) >> 8) as u8;
        let s = m.read_u8(t + FD::TC_START[k]);
        m.write_u8(P::FADE_LEVEL[k], s.wrapping_sub(a));
    }
    Flow::Return
}

/// Removes the fade mode and ends. Original: `$0526AA`.
pub fn to_color_end(m: &mut impl Machine) -> Flow {
    m.spend(24);
    m.write_u8(P::FADE_MODE, 0);
    super::tasks::finish(m)
}
