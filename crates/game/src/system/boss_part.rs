//! Part of a big enemy that follows its parent: with half its health, sticks to
//! its position and shares its hit state; when the parent drops below the
//! part's health, the part becomes damaged (health halved again, occasional
//! smoke) and then critical (more smoke). Leaves with the parent.
//!
//! The smoke rises at random speeds, swaying by the sine table, and goes out
//! when its life or script ends.
//!
//! Original: `FinalBoss_LimbPart_Init_0723d2` … `FinalBoss_SmokeA_072606`
//! (`asm/enemies/bosses/m5tank_finalboss_scriptedprop_071ffc.s`) and
//! `FinalBoss_ResetParts_0716b6` / `$0716E2` / `$0716F2`
//! (`asm/enemies/bosses/gunship_m5boss_finalboss_06dfe8.s`).

use super::{anim, items, manual_icons, motion, rng, tasks};
use crate::layout::{boss_part as L, task as T};
use crate::mem::{Flow, Machine, Memory};

use super::tasks::when;
use crate::cycles::{branch, taken};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

/// Is the parent gone (free routine, ending or waiting)? Original:
/// `Parent_IsFreed_05e45a` (C).
pub fn parent_gone(m: &mut impl Memory, t: u32) -> bool {
    let p = owner(m, t);
    let h = m.read_u32(p + T::HANDLER);
    m.spend(16);
    let gone = L::PARENT_GONE.into_iter().any(|g| {
        m.spend(16);
        branch(m, h == g)
    });
    m.spend(20 + crate::cycles::RTS);
    gone
}

/// Original: `Entity_IsMagic52A_0007b2` (C).
pub fn parent_finishing(m: &mut impl Memory, t: u32) -> bool {
    use crate::cycles::RTS;
    let p = owner(m, t);
    let yes = m.read_u32(p + T::HANDLER) == L::PARENT_FINISHING;
    m.spend(16 + 16);
    branch(m, yes);
    m.spend(20 + RTS);
    yes
}

/// Sticks to the parent (scale, position with `DY`, attribute and hit state)
/// and tells whether the parent still has more health than the part; with
/// `FOLLOW_FINISH`, if the parent is ending the part dies (and the answer is
/// "no"). Original: `FinalBoss_LimbPart_SyncWithParent_0724dc`.
pub fn sync(m: &mut impl Memory, t: u32) -> bool {
    m.spend(188);
    let p = owner(m, t);
    for f in L::SCALE {
        let v = m.read_u8(p + f);
        m.write_u8(t + f, v);
    }
    let x = m.read_u16(p + L::X);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(p + L::Y).wrapping_add(m.read_u16(t + L::DY));
    m.write_u16(t + L::Y, y);
    let a = m.read_u16(p + L::ATTR) & L::ATTR_KEEP;
    m.write_u16(t + L::ATTR, a);
    let f = m.read_u8(p + L::FLAGS2);
    m.write_u8(t + L::FLAGS2, f);
    let follow = m.read_u8(t + L::FOLLOW_FINISH) != 0;
    if taken(m, follow, 32) {
        m.write_u8(t + L::FLAGS2, f & !L::DEAD);
        let finishing = parent_finishing(m, t);
        if taken(m, finishing, 32) {
            // `bset` leaves Z = 1: the caller's `bgt` does not branch.
            m.write_u8(t + L::FLAGS2, (f & !L::DEAD) | L::DEAD);
            return false;
        }
    }
    m.spend(40);
    m.read_u16(p + L::HP) as i16 > m.read_u16(t + L::HP) as i16
}

/// Dead or without a parent: removed on the next pass.
fn quit_check(m: &mut impl Memory, t: u32) {
    m.spend(48);
    let go = m.read_u8(t + L::FLAGS2) & L::DEAD != 0;
    when(m, t, go, L::GONE);
    let go = parent_gone(m, t);
    when(m, t, go, L::GONE);
}

fn halve_hp(m: &mut impl Memory, t: u32, from: u32) {
    let hp = m.read_u16(from + L::HP) >> 1;
    m.write_u16(t + L::HP, hp);
}

fn start(m: &mut impl Machine, follow_finish: u8) -> Flow {
    let t = m.task_register();
    m.spend(if follow_finish == 0 { 22 + 128 } else { 12 + 128 });
    m.write_u8(t + L::FOLLOW_FINISH, follow_finish);
    let p = owner(m, t);
    halve_hp(m, t, p);
    anim::start(m, t, L::SCRIPT);
    anim::step(m, t);
    set_handler(m, t, L::LOOP);
    part_loop(m)
}

/// Setup: half the parent's health. Original: `FinalBoss_LimbPart_Init_0723d2`.
pub fn part(m: &mut impl Machine) -> Flow {
    start(m, 0)
}

/// Setup of the one that dies with the parent. Original:
/// `FinalBoss_LimbPart_Init_0723d2+$08`.
pub fn part_b(m: &mut impl Machine) -> Flow {
    start(m, 1)
}

/// Original: `FinalBoss_LimbPart_Init_0723d2+$34`.
pub fn part_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = !sync(m, t);
    when(m, t, go, L::DAMAGED);
    quit_check(m, t);
    Flow::Return
}

/// Damaged: health halved. Original: `FinalBoss_LimbPart_Damaged_072436`.
pub fn damaged(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    halve_hp(m, t, t);
    set_handler(m, t, L::DAMAGED_LOOP);
    damaged_loop(m)
}

fn tick(m: &mut impl Memory, t: u32) -> u8 {
    let n = m.read_u8(t + L::TICKS).wrapping_add(1);
    m.write_u8(t + L::TICKS, n);
    n
}

/// Small smoke every 8 frames; with the parent below it, critical. Original:
/// `FinalBoss_LimbPart_Damaged_072436+$10`.
pub fn damaged_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let go = !sync(m, t);
    when(m, t, go, L::CRITICAL);
    let n = tick(m, t);
    if taken(m, n & 7 == 0, 16) {
        spawn_smoke(m, t, L::SMOKE_B);
    }
    quit_check(m, t);
    Flow::Return
}

/// Critical: big smoke every 16 frames and small every 4. Original:
/// `FinalBoss_LimbPart_Critical_07248a`.
pub fn critical(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    sync(m, t);
    let n = tick(m, t);
    if taken(m, n & 0xF == 0, 26) {
        spawn_smoke(m, t, L::SMOKE_A);
    } else {
        m.spend(8);
        if taken(m, n & 3 == 0, 16) {
            spawn_smoke(m, t, L::SMOKE_B);
        }
    }
    quit_check(m, t);
    Flow::Return
}

/// Random offset scaled by the part's scale `s` (`$FF` = unscaled): `muls` and
/// `asr.w #8` of the low word, like the original.
fn scaled(d: u16, s: u8) -> u16 {
    if s == L::NO_SCALE {
        return d;
    }
    let p = i32::from(d as i16) * (i32::from(s) + 1);
    ((p as u16 as i16) >> 8) as u16
}

/// Smoke (`handler` = `SMOKE_A` or `SMOKE_B`) at a random point of the part,
/// with its scale. Original: `FinalBoss_SpawnSmokeA_072540` (and `$072554`).
pub fn spawn_smoke(m: &mut impl Machine, t: u32, handler: u32) -> u32 {
    m.spend(if handler == L::SMOKE_A { 58 } else { 48 } + 60 + 56 + 68);
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    m.write_u16(c + L::TICKS, L::SMOKE_LIFE);
    let dx = (rng::next_regs(m) & 0x3F).wrapping_sub(0x20);
    let sx = m.read_u8(t + L::SCALE[0]);
    taken(m, sx != L::NO_SCALE, 116);
    add16(m, c + L::X, scaled(dx, sx));
    let dy = (rng::next_regs(m) & 0x1F).wrapping_add(8);
    let sy = m.read_u8(t + L::SCALE[1]);
    taken(m, sy != L::NO_SCALE, 116);
    add16(m, c + L::Y, scaled(dy, sy));
    m.write_u8(c + L::SCALE[0], sx);
    m.write_u8(c + L::SCALE[1], sy);
    c
}

/// Large smoke. Original: `FinalBoss_SmokeA_072606`.
pub fn smoke_a(m: &mut impl Machine) -> Flow {
    smoke(m, 0)
}

/// Small smoke. Original: `FinalBoss_SmokeB_0725f6`.
pub fn smoke_b(m: &mut impl Machine) -> Flow {
    smoke(m, 1)
}

fn smoke(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 36 + 48 } else { 46 + 48 });
    anim::start(m, t, L::SMOKE_SCRIPTS[k]);
    anim::alloc_entry(m, t, L::SMOKE_GFX);
    add16(m, t + L::ATTR, 1);
    let scaled = m.read_u8(t + L::SCALE[1]) != L::NO_SCALE;
    branch(m, scaled);
    // `cmpi.b #$FF,$33; bne` branches to the next instruction.
    smoke_launch(m, t)
}

/// Repositions the smoke: another random life and X, one layer below. Original:
/// `FinalBoss_Smoke_Reposition_0725ca`.
pub fn smoke_reposition(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(110);
    let life = (rng::next_regs(m) & 0x1F).wrapping_add(0x14);
    m.write_u16(t + L::TICKS, life);
    let dx = (rng::next_regs(m) & 0x3F).wrapping_sub(0x20);
    add16(m, t + L::X, dx);
    add16(m, t + L::ATTR, 0xFFFF);
    smoke_launch(m, t)
}

fn smoke_launch(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(150);
    manual_icons::stop_motion(m, t);
    let v = (rng::next_regs(m) & 0xFF).wrapping_add(0x40);
    m.write_u16(t + L::VEL_Y, v);
    m.write_u16(t + L::GRAVITY, (v >> 6).wrapping_neg());
    m.write_u16(t + L::WOBBLE, 0);
    let short = m.read_u16(t + L::TICKS) as i16 <= L::SMOKE_MIN_LIFE;
    if taken(m, short, 12) {
        m.write_u16(t + L::TICKS, L::SMOKE_MIN_LIFE as u16);
    }
    set_handler(m, t, L::SMOKE_LOOP);
    smoke_loop(m)
}

/// Rises swaying (the phase advances at random and the X speed comes from the
/// sine table by its high byte); goes out when the script or its life ends, or
/// out of view. Original: `FinalBoss_SmokeA_072606+$5E`.
pub fn smoke_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(206);
    let r = rng::next_regs(m);
    let mut d = r & 0x3FF;
    if taken(m, r as i16 <= 0, 4) {
        d = d.wrapping_neg();
    }
    add16(m, t + L::WOBBLE, d);
    let k = u32::from(m.read_u8(t + L::WOBBLE)) * 2;
    let vx = m.read_u16(L::SINES + k) << 1;
    m.write_u16(t + L::VEL_X, vx);
    let regs = m.regs();
    let at = (regs.d[3] as u16, regs.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    let go = anim::step(m, t);
    when(m, t, go, L::SMOKE_GONE);
    let life = m.read_u16(t + L::TICKS).wrapping_sub(1);
    m.write_u16(t + L::TICKS, life);
    let go = life as i16 <= 0;
    when(m, t, go, L::SMOKE_GONE);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::SMOKE_GONE);
    Flow::Return
}

/// Kills its children and is removed. Original: `$0716F2`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Final boss parts to their initial state; removed on the next pass. Original:
/// `FinalBoss_ResetParts_0716b6`.
pub fn reset_parts(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    let f = m.read_u8(t + L::FLAGS);
    m.write_u8(t + L::FLAGS, f & !L::SOLID);
    for a in L::PART_STATES {
        m.write_u8(t + a, L::PART_RESET);
    }
    set_handler(m, t, L::RESET_GONE);
    Flow::Return
}
