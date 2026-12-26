//! Mission 2 boss (template 132): a crane with a moving arm, a body that
//! changes script with the arm and a turret that aims at the player and fires
//! projectiles that burst in a column.
//!
//! Task hierarchy:
//!
//! - the root waits for the scroll to reach the boss, makes the entrance and
//!   waits to be marked as finished (`DONE`);
//! - the arm (child of the root) creates the body and the turret and swings by
//!   the order in `W70` (−1 left, 1 right, 2 far) with the angle in `W72` and
//!   the speed in `W74`; with `PHASE` = $FF it breaks, falls and finishes the
//!   root;
//! - the body and the turret follow the arm's position; the turret aims (giving
//!   the arm its order), fires, recoils and, when destroyed, marks the arm as
//!   broken; its smoke depends on the health left.
//!
//! Original: `M2Boss_Tmpl132_07ba7c` … `M2Boss_Burst_HitboxC_07ce3c`
//! (`asm/enemies/bosses/boss2_crab_carrier_07a00a.s`) and
//! `Viewport_CoordToScreen_096A5A`
//! (`asm/frontend/attract_sub_helpers_0967c0.s`). The decompilation's names mix
//! up the parts: `M2Boss_Body_SpawnTurretAndArm` is the arm and
//! `M2Boss_Turret_DeathSwing`/`DeathFall` its breaking.

use super::{anim, banner, explosion, fort, go_arrow, hits, human_death, items, manual_icons, motion, platforms, player_death, rng, slug, soldier, sound, spawner, tank, tasks, trig};
use crate::layout::{m2_boss as L, task as T};
use crate::mem::{Flow, Machine, Memory};
use L::h as H;

use super::tasks::when;
use crate::cycles::{branch, dbra, taken};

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

fn inc16(m: &mut impl Memory, a: u32) -> u16 {
    let v = m.read_u16(a).wrapping_add(1);
    m.write_u16(a, v);
    v
}

fn layer(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | bits);
}

fn spawn_here(m: &mut impl Memory, t: u32, handler: u32) -> u32 {
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

fn follow(m: &mut impl Memory, t: u32, of: u32) {
    let x = m.read_u16(of + L::X);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(of + L::Y);
    m.write_u16(t + L::Y, y);
}

/// Script from a pointer table by index (`idx` × 4, signed).
fn table_script(m: &mut impl Memory, table: u32, idx: u16) -> u32 {
    m.read_u32(table.wrapping_add((idx << 2) as i16 as i32 as u32))
}

/// Bit 7 of `+$5A` is copied to the parent.
fn mark_owner_5a(m: &mut impl Memory, t: u32) {
    let lit = m.read_u8(t + L::FLAGS_5A) & 0x80 != 0;
    if taken(m, lit, 58) {
        let p = owner(m, t);
        let f = m.read_u8(p + L::FLAGS_5A);
        m.write_u8(p + L::FLAGS_5A, f | 0x80);
    }
}

fn clear_idle(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !L::FLAGS_13_IDLE);
}

/// World coordinate to screen (X − camera + 1, inverted Y + 1). Returns `d0` to
/// `d4` like the original. Original: `Viewport_CoordToScreen_096A5A`.
pub fn coord_to_screen(m: &mut impl Memory, x: u16, y: u16) -> [u16; 5] {
    m.spend(172);
    let cx = (m.read_u32(L::CAMERA_X) as i32 >> 16) as u16;
    let cy = (m.read_u32(L::CAMERA_Y) as i32 >> 16) as u16;
    let d0 = x.wrapping_sub(cx).wrapping_add(1);
    let d4 = 0x180u16.wrapping_sub(y.wrapping_sub(cy));
    [d0, d4.wrapping_add(1), cx, cy, d4]
}

// --- Root -----------------------------------------------------------------

/// Boss root, set at its place in the world. Original: `M2Boss_Tmpl132_07ba7c`.
pub fn tmpl132(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(208);
    anim::alloc_entry(m, t, L::ROOT_GFX);
    let [x, y, ..] = coord_to_screen(m, L::ROOT_POS.0, L::ROOT_POS.1);
    m.write_u16(t + L::X, x.wrapping_sub(1));
    m.write_u16(t + L::Y, y);
    layer(m, t, 0, 0x1C);
    m.write_u8(t + L::PHASE, 1);
    m.write_u8(t + L::DONE, 0);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, H::WAIT_SCROLL);
    Flow::Return
}

/// Creates the arm and waits for the scroll to reach the boss. Original:
/// `M2Boss_WaitScroll_07bace`.
pub fn wait_scroll(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    spawn_here(m, t, H::ARM);
    anim::start(m, t, L::S_WAIT);
    set_handler(m, t, H::WAIT_SCROLL_LOOP);
    wait_scroll_loop(m)
}

/// Original: `M2Boss_WaitScroll_07bace+$22`.
pub fn wait_scroll_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let far = m.read_u16(L::SCROLL_STOP) as i16 > m.read_u16(L::CAMERA_X) as i16;
    if branch(m, far) {
        return Flow::Return;
    }
    m.spend(44);
    m.write_u8(L::BOSS_BUSY, 0);
    set_handler(m, t, H::INTRO);
    Flow::Return
}

/// Entrance. Original: `M2Boss_IntroAnim_07bb1a`.
pub fn intro(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::SND_INTRO);
    anim::start(m, t, L::S_INTRO);
    set_handler(m, t, H::INTRO_LOOP);
    intro_loop(m)
}

/// Original: `M2Boss_IntroAnim_07bb1a+$1C`.
pub fn intro_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::WAIT_DEATH);
    m.write_u8(L::BOSS_BUSY, 0);
    Flow::Return
}

/// Waits for the fallen arm to finish it. Original: `M2Boss_WaitDeath_07bb54`.
pub fn wait_death(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    platforms::move_with_scene(m, t);
    let alive = m.read_u8(t + L::DONE) == 0;
    if branch(m, alive) {
        m.spend(32);
        m.write_u8(L::BOSS_BUSY, 0);
        return Flow::Return;
    }
    m.spend(24);
    let f = m.read_u8(t + L::FLAGS);
    m.write_u8(t + L::FLAGS, f & !L::FLAGS_SOLID);
    tasks::finish(m)
}

// --- Body ---------------------------------------------------------------

/// Body: follows the arm and changes script with its state; with the arm broken
/// and past X $140, sinks (debris and smoke). Original:
/// `M2Boss_Body_Init_07bb78`.
pub fn body(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180);
    anim::alloc_entry(m, t, L::PART_GFX);
    m.write_u16(t + L::TIMER_1C, 4);
    slug::add_timer(m, t);
    layer(m, t, 0, 0x08);
    m.write_u16(t + L::HP, 1);
    manual_icons::stop_motion(m, t);
    m.write_u8(t + L::DONE, 0);
    m.write_u16(t + L::W7C, 0xFFFF);
    set_handler(m, t, H::BODY_LOOP);
    body_loop(m)
}

/// Original: `M2Boss_Body_Init_07bb78+$48`.
pub fn body_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(236);
    let arm = owner(m, t);
    follow(m, t, arm);
    let s = m.read_u16(arm + L::W7C);
    let changed = s != m.read_u16(t + L::W7C);
    if taken(m, changed, 52 + 12) {
        let script = table_script(m, L::BODY_SCRIPTS, s);
        if taken(m, script != T::NIL, 16) {
            anim::start(m, t, script);
        }
    }
    m.write_u16(t + L::W7C, s);
    let lit = m.read_u8(arm + L::FLAGS_5A) & 0x80 != 0;
    if taken(m, lit, 16) {
        let f = m.read_u8(t + L::FLAGS_5A);
        m.write_u8(t + L::FLAGS_5A, f | 1);
    }
    anim::step(m, t);
    let broken = m.read_u8(arm + L::PHASE) == 0xFF;
    let inside = m.read_u16(t + L::X) as i16 > L::BODY_WRECK_X as i16;
    let first = m.read_u8(t + L::DONE) == 0;
    // With the lone `rts` at `$0434CE`.
    if taken(m, broken, 16) && taken(m, inside, 12) && taken(m, first, 158 + 16) {
        m.write_u8(L::BOSS_DOWN, 1);
        m.write_u8(t + L::DONE, 0xFF);
        let c = spawner::install(m, t, L::BODY_WRECK);
        m.write_u16(c + L::ATTR, L::WRECK_ATTR);
        let x = m.read_u16(t + L::X);
        m.write_u16(t + L::X, x.wrapping_sub(0x20));
        tank::smoke_burst(m);
        m.write_u16(t + L::X, x);
    }
    let go = m.read_u8(arm + L::DONE) == 0xFF;
    when(m, t, go, H::FINISH);
    Flow::Return
}

// --- Arm ----------------------------------------------------------------

/// Arm position: the root's minus $60 plus the table offset by the angle's high
/// byte. Original: `M2Boss_Arm_PosFromAngle_07bef4`.
pub fn arm_pos(m: &mut impl Memory, t: u32) {
    m.spend(222);
    let root = owner(m, t);
    follow(m, t, root);
    add16(m, t + L::X, L::ARM_DX.wrapping_neg());
    let i = u32::from(m.read_u16(t + L::W72) >> 8) * 2;
    let dx = u16::from(m.read_u8(L::ARM_TABLE + i));
    add16(m, t + L::X, dx);
    let dy = u16::from(m.read_u8(L::ARM_TABLE + i + 1));
    add16(m, t + L::Y, dy.wrapping_neg());
}

/// Arm: creates the body and the turret and waits for orders. Original:
/// `M2Boss_Body_SpawnTurretAndArm_07bc8e`.
pub fn arm(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(196);
    m.write_u8(t + L::PHASE, 0);
    m.write_u8(t + L::DONE, 0);
    for f in [L::W70, L::W72, L::W74, L::W76, L::W78, L::W7A] {
        m.write_u16(t + f, 0);
    }
    spawn_here(m, t, H::BODY);
    spawn_here(m, t, H::TURRET);
    arm_idle_at(m, t)
}

/// Original: `M2Boss_Body_SpawnTurretAndArm_07bc8e__L07bcd0`.
pub fn arm_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    arm_idle_at(m, t)
}

fn arm_idle_at(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(40);
    m.write_u16(t + L::W7C, 0);
    set_handler(m, t, H::ARM_IDLE_LOOP);
    arm_idle_loop(m)
}

/// Original: `M2Boss_Body_SpawnTurretAndArm_07bc8e+$4E`.
pub fn arm_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    arm_pos(m, t);
    m.spend(64);
    let order = m.read_u16(t + L::W70);
    when(m, t, order == 0xFFFF, H::ARM_LEFT);
    when(m, t, order == 1, H::ARM_RIGHT);
    when(m, t, order == 2, H::ARM_FAR);
    arm_break_check(m, t)
}

fn arm_break_check(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    let go = m.read_u8(t + L::PHASE) == 0xFF;
    when(m, t, go, H::ARM_BREAK);
    Flow::Return
}

/// Accelerates (`W74` += $40 up to `top`) or brakes (`W74` −= $A0; when
/// stopped, waits for orders).
fn arm_speed(m: &mut impl Memory, t: u32, accel: bool, top: u16) {
    if accel {
        m.spend(32);
        let v = m.read_u16(t + L::W74).wrapping_add(L::ARM_ACCEL);
        taken(m, v as i16 >= top as i16, 12);
        m.write_u16(t + L::W74, if (v as i16) < top as i16 { v } else { top });
    } else {
        m.spend(16);
        let v = m.read_u16(t + L::W74).wrapping_sub(L::ARM_BRAKE);
        m.write_u16(t + L::W74, v);
        if taken(m, (v as i16) < 0, 50) {
            m.write_u16(t + L::W74, 0);
            set_handler(m, t, H::ARM_IDLE);
        }
    }
}

/// Order to go on towards `want`: the active order clears the "bounce" `W78`.
fn arm_wants(m: &mut impl Memory, t: u32, want: u16) -> bool {
    m.spend(16);
    m.spend(12);
    let active = m.read_u16(t + L::W70) == want;
    if branch(m, active) {
        m.write_u16(t + L::W78, 0);
        return true;
    }
    let bounce = m.read_u16(t + L::W78) != 0;
    branch(m, bounce)
}

/// End of travel: after $14 frames, bounces to the other side.
fn arm_hold(m: &mut impl Memory, t: u32, other: u32) {
    let n = inc16(m, t + L::W76) as i16;
    if taken(m, n >= L::ARM_HOLD as i16, 78) {
        m.write_u16(t + L::W74, 0);
        m.write_u16(t + L::W76, 0);
        m.write_u16(t + L::W78, 0xFFFF);
        set_handler(m, t, other);
    }
}

fn arm_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    arm_pos(m, t);
    anim::step(m, t);
    arm_break_check(m, t)
}

/// Turns left (angle towards 0). Original: `M2Boss_Arm_SwingLeft_07bd22`.
pub fn arm_left(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::W7C, 1);
    set_handler(m, t, H::ARM_LEFT_LOOP);
    arm_left_loop(m)
}

/// Original: `M2Boss_Arm_SwingLeft_07bd22+$0C`.
pub fn arm_left_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let accel = arm_wants(m, t, 0xFFFF);
    arm_speed(m, t, accel, L::ARM_TOP_SPEED);
    let v = m.read_u16(t + L::W74);
    let a = m.read_u16(t + L::W72).wrapping_sub(v);
    m.write_u16(t + L::W72, a);
    if !branch(m, a as i16 >= 0) {
        m.spend(40);
        m.write_u16(t + L::W72, 0);
        arm_hold(m, t, H::ARM_RIGHT);
    } else {
        m.spend(12);
        m.write_u16(t + L::W76, 0);
    }
    arm_tail(m, t)
}

/// Turns right (angle towards $7E00). Original: `M2Boss_Arm_SwingRight_07bdcc`.
pub fn arm_right(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::W7C, 2);
    set_handler(m, t, H::ARM_RIGHT_LOOP);
    arm_right_loop(m)
}

/// Original: `M2Boss_Arm_SwingRight_07bdcc+$0C`.
pub fn arm_right_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    let accel = arm_wants(m, t, 1);
    arm_speed(m, t, accel, L::ARM_TOP_SPEED);
    let v = m.read_u16(t + L::W74);
    let a = m.read_u16(t + L::W72).wrapping_add(v);
    m.write_u16(t + L::W72, a);
    if !branch(m, a as i16 <= L::ARM_MAX as i16) {
        m.spend(40);
        m.write_u16(t + L::W72, L::ARM_MAX);
        arm_hold(m, t, H::ARM_LEFT);
    } else {
        m.spend(12);
        m.write_u16(t + L::W76, 0);
    }
    arm_tail(m, t)
}

/// Stretches far out, more slowly and without bouncing. Original:
/// `M2Boss_Arm_SwingFar_07be7c`.
pub fn arm_far(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::W7C, 2);
    set_handler(m, t, H::ARM_FAR_LOOP);
    arm_far_loop(m)
}

/// Original: `M2Boss_Arm_SwingFar_07be7c+$0C`.
pub fn arm_far_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let accel = m.read_u16(t + L::W70) == 2;
    branch(m, accel);
    arm_speed(m, t, accel, L::ARM_FAR_SPEED);
    let v = m.read_u16(t + L::W74);
    let a = m.read_u16(t + L::W72).wrapping_add(v);
    m.write_u16(t + L::W72, a);
    if taken(m, a as i16 > L::ARM_MAX as i16, 12) {
        m.write_u16(t + L::W72, L::ARM_MAX);
    }
    arm_tail(m, t)
}

/// Broken: releases two corpses and comes off turning to $AF00. Original:
/// `M2Boss_Turret_DeathSwing_07c374`.
pub fn arm_break(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(168);
    for (dx, dy) in L::ARM_CORPSE_D {
        let c = human_death::spawn_corpse(m, t, crate::layout::human_death::CORPSE_A);
        add16(m, c + L::X, dx);
        add16(m, c + L::Y, dy);
    }
    m.write_u16(t + L::W80, 0);
    sound::play(m, L::SND_ARM_BREAK);
    m.write_u16(t + L::W7C, 2);
    set_handler(m, t, H::ARM_BREAK_LOOP);
    arm_break_loop(m)
}

/// Original: `M2Boss_Turret_DeathSwing_07c374+$40`.
pub fn arm_break_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    let v = m.read_u16(t + L::W74).wrapping_add(L::ARM_ACCEL);
    let v = if (v as i16) < L::ARM_TOP_SPEED as i16 { v } else { L::ARM_TOP_SPEED };
    taken(m, v == L::ARM_TOP_SPEED, 12);
    m.write_u16(t + L::W74, v);
    let a = m.read_u16(t + L::W72).wrapping_add(v);
    taken(m, a > L::ARM_DEATH_MAX, 12);
    m.write_u16(t + L::W72, a.min(L::ARM_DEATH_MAX));
    arm_pos(m, t);
    let n = inc16(m, t + L::W80);
    for at in L::ARM_CREAK_AT {
        if taken(m, n == at, 20) {
            sound::play(m, L::SND_ARM_CREAK);
        }
    }
    let go = m.read_u16(t + L::W72) >= L::ARM_DEATH_MAX;
    when(m, t, go, H::ARM_FALL);
    Flow::Return
}

/// Falls off the screen. Original: `M2Boss_Turret_DeathFall_07c424`.
pub fn arm_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    let (vx, vy, ay) = L::ARM_FALL_VEL;
    let vx = player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
    for s in L::SND_ARM_FALL {
        sound::play(m, s);
    }
    m.write_u16(t + L::W7C, 2);
    set_handler(m, t, H::ARM_FALL_LOOP);
    arm_fall_loop(m)
}

/// Original: `M2Boss_Turret_DeathFall_07c424+$40` (with
/// `M2Boss_Turret_OffWorldBox_07c628`).
pub fn arm_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    let out = items::out_of_view(m, t, Some(L::ARM_OFF_BOX));
    branch(m, !out);
    when(m, t, out, H::ARM_GONE);
    Flow::Return
}

/// Finishes the arm and the root. Original:
/// `M2Boss_Turret_FreeWithParent_07c644`.
pub fn arm_gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    m.write_u8(t + L::DONE, 0xFF);
    let root = owner(m, t);
    m.write_u8(root + L::DONE, 0xFF);
    tasks::finish(m)
}

// --- Torreta ----------------------------------------------------------------

/// Turret: health by difficulty (in `HP` and `W7C`), initial frame 3 and its
/// smoke. Original: `M2Boss_Turret_Init_07bf36`.
pub fn turret(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(420);
    anim::alloc_entry(m, t, L::PART_GFX);
    m.write_u16(t + L::TIMER_1C, 4);
    slug::add_timer(m, t);
    let f = m.read_u8(t + L::FLAGS);
    m.write_u8(t + L::FLAGS, f | L::FLAGS_SOLID);
    layer(m, t, 0, 0x14);
    let hp = soldier::by_difficulty(m, t, L::TURRET_HP);
    m.write_u16(t + L::HP, hp);
    m.write_u16(t + L::W7C, hp);
    manual_icons::stop_motion(m, t);
    m.write_u8(t + L::PHASE, 0);
    m.write_u8(t + L::DONE, 0);
    m.write_u16(t + L::W70, L::TURRET_START_FRAME);
    for f in [L::W72, L::W74, L::W76, L::W78, L::W7A, L::W7E, L::W80, L::W82] {
        m.write_u16(t + f, 0);
    }
    spawn_here(m, t, H::SMOKE);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f | L::FLAGS_13_IDLE);
    set_handler(m, t, H::TURRET_LOOP);
    turret_loop(m)
}

/// Frame by `W70` and the root's order: 0 = aim and fire, 2 = stretch the arm,
/// 3 = sweep to frame 6 and fire. Original: `M2Boss_Turret_Init_07bf36+$98`
/// (with `M2Boss_Turret_ParentPhase_07c070`).
pub fn turret_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(206);
    let arm = owner(m, t);
    follow(m, t, arm);
    let f = m.read_u16(t + L::W70);
    let s = table_script(m, L::TURRET_SCRIPTS, f);
    anim::start(m, t, s);
    anim::step(m, t);
    mark_owner_5a(m, t);
    let root = owner(m, arm);
    let led = m.read_u8(root + L::PHASE) != 0;
    if branch(m, led) {
        return root_phase(m, t, root);
    }
    m.spend(148);
    clear_idle(m, t);
    let go = aim(m, t);
    when(m, t, go, H::RECOIL);
    fort::hit_side(m, t);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    let go = fort::dead(m, t);
    when(m, t, go, H::TURRET_WRECK);
    let go = m.read_u8(arm + L::DONE) == 0xFF;
    when(m, t, go, H::FINISH);
    Flow::Return
}

/// Original: `M2Boss_Turret_ParentPhase_07c070`.
fn root_phase(m: &mut impl Machine, t: u32, root: u32) -> Flow {
    m.spend(16);
    let phase = m.read_u8(root + L::PHASE);
    if branch(m, phase == 1) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(130);
    clear_idle(m, t);
    // Invulnerable while the root is in command: gets the initial health back.
    let hp = m.read_u16(t + L::W7C);
    m.write_u16(t + L::HP, hp);
    fort::hit_side(m, t);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    let arm = owner(m, t);
    if branch(m, phase != 2) {
        m.spend(16 + 16);
        branch(m, phase != 3);
    } else {
        m.spend(44);
    }
    match phase {
        2 => m.write_u16(arm + L::W70, 2),
        3 => {
            m.spend(40 + 32);
            m.write_u16(arm + L::W70, 0);
            let quiet = m.read_u16(t + L::W80) == 0;
            if taken(m, quiet, 32) {
                m.write_u16(t + L::W80, 0xFFFF);
                sound::play(m, L::SND_TURRET_SWEEP);
            }
            let n = inc16(m, t + L::W7A) as i16;
            if taken(m, n >= L::TURRET_FRAME_RATE as i16, 40) {
                m.write_u16(t + L::W7A, 0);
                let f = inc16(m, t + L::W70) as i16;
                // This exit has its own `rts`.
                if taken(m, f >= 7, 56 - 16) {
                    m.write_u16(t + L::W70, L::TURRET_LAST_FRAME);
                    set_handler(m, t, H::RECOIL);
                }
            }
        }
        _ => {}
    }
    Flow::Return
}

/// Aims at the player (or alternates between both every $C8 frames if both are
/// there): picks the angle's sector, moves the frame one closer every 5 frames
/// and asks the arm to turn. Returns whether it fires (aligned and reloaded),
/// leaving the angle in `W72`. Original: `M2Boss_Turret_AimAtPlayer_07c512`
/// (with `M2Boss_Turret_LatchAngle_07c618` and `Target_DeltaThenAtan2_05e070`).
pub fn aim(m: &mut impl Memory, t: u32) -> bool {
    m.spend(44);
    let mask = go_arrow::players_mask(m);
    let only1 = branch(m, mask == 0) || {
        m.spend(8);
        branch(m, mask == 1)
    };
    let target = if only1 {
        L::P1
    } else {
        m.spend(28);
        if branch(m, mask == 2) {
            L::P2
        } else {
            m.spend(28 + 58);
            let n = inc16(m, t + L::W76) as i16;
            if taken(m, n >= L::TARGET_SWAP as i16, 40) {
                m.write_u16(t + L::W76, 0);
                let w = m.read_u16(t + L::W78).wrapping_add(1) & 1;
                m.write_u16(t + L::W78, w);
            }
            let w = m.read_u16(t + L::W78);
            table_script(m, L::TARGETS, w)
        }
    };
    m.spend(12);
    let reloading = m.read_u16(t + L::W82) != 0;
    if taken(m, reloading, 12) {
        add16(m, t + L::W82, 0xFFFF);
    }
    // With the body of `$05E070`.
    m.spend(44 + 80);
    let dx = m.read_u16(target + L::X).wrapping_sub(m.read_u16(t + L::X));
    let dy = m.read_u16(target + L::Y).wrapping_sub(m.read_u16(t + L::Y));
    let angle = u16::from(banner::atan2(m, dx, dy));
    let mut row = None;
    for i in 0..L::SECTOR_COUNT {
        let r = L::SECTORS + i * 8;
        m.spend(14);
        let below = (angle as i16) < m.read_u16(r) as i16;
        if !branch(m, below) {
            m.spend(14);
            let inside = (angle as i16) < m.read_u16(r + 2) as i16;
            if branch(m, inside) {
                row = Some(r);
                break;
            }
        }
        m.spend(4 + if i + 1 < L::SECTOR_COUNT { 10 } else { dbra(1) });
    }
    let Some(row) = row else {
        m.spend(16);
        return false;
    };
    m.spend(26 + 46);
    let frame = m.read_u16(row + 6);
    let cur = m.read_u16(t + L::W70);
    if !branch(m, frame == cur) {
        m.spend(28);
        let up = !branch(m, (frame as i16) < cur as i16);
        let n = inc16(m, t + L::W7A) as i16;
        if taken(m, n >= L::TURRET_FRAME_RATE as i16, if up { 34 } else { 24 }) {
            m.write_u16(t + L::W7A, 0);
            add16(m, t + L::W70, if up { 1 } else { 0xFFFF });
        }
    }
    let arm = owner(m, t);
    m.write_u16(arm + L::W70, 0);
    let d = m.read_u16(row + 4).wrapping_sub(angle) as i16;
    let right = !branch(m, d >= 0);
    m.spend(if right { 12 } else { 8 });
    if !branch(m, d.unsigned_abs() <= L::AIM_SLACK) {
        m.spend(if right { 22 + 36 } else { 12 + 36 });
        m.write_u16(arm + L::W70, if right { 1 } else { 0xFFFF });
        return false;
    }
    m.spend(12);
    let reloading = m.read_u16(t + L::W82) != 0;
    if branch(m, reloading) {
        m.spend(36);
        return false;
    }
    m.spend(48);
    m.write_u16(t + L::W72, angle);
    true
}

/// Recoil of the shot: the frame's script and the reload by difficulty.
/// Original: `M2Boss_Turret_Recoil_07c106`.
pub fn recoil(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(166);
    let f = m.read_u16(t + L::W70);
    let s = table_script(m, L::RECOIL_SCRIPTS, f);
    anim::start(m, t, s);
    let r = soldier::by_difficulty(m, t, L::TURRET_RELOAD);
    m.write_u16(t + L::W82, r);
    clear_idle(m, t);
    set_handler(m, t, H::RECOIL_LOOP);
    recoil_loop(m)
}

/// Original: `M2Boss_Turret_Recoil_07c106+$34`.
pub fn recoil_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(248);
    let arm = owner(m, t);
    follow(m, t, arm);
    let go = anim::step(m, t);
    when(m, t, go, H::TURRET_LOOP);
    mark_owner_5a(m, t);
    clear_idle(m, t);
    let root = owner(m, arm);
    let led = m.read_u8(root + L::PHASE) != 0;
    if taken(m, led, 20) {
        let hp = m.read_u16(t + L::W7C);
        m.write_u16(t + L::HP, hp);
    }
    fort::hit_side(m, t);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    let go = m.read_u8(arm + L::DONE) == 0xFF;
    when(m, t, go, H::FINISH);
    Flow::Return
}

/// Destroyed: debris, marks the arm as broken and stays in place. Original:
/// `M2Boss_Turret_Destroyed_07c47a`.
pub fn turret_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(172);
    spawner::install(m, t, L::TURRET_WRECK[0]);
    let c = spawner::install(m, t, L::TURRET_WRECK[1]);
    m.write_u16(c + L::ATTR, L::WRECK_ATTR);
    let arm = owner(m, t);
    m.write_u8(arm + L::PHASE, 0xFF);
    let f = m.read_u8(t + L::FLAGS);
    m.write_u8(t + L::FLAGS, f & !L::FLAGS_SOLID);
    m.write_u8(L::BOSS_DOWN, 1);
    set_handler(m, t, H::TURRET_WRECK_LOOP);
    turret_wreck_loop(m)
}

/// Original: `M2Boss_Turret_Destroyed_07c47a+$3C`.
pub fn turret_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(210);
    let arm = owner(m, t);
    follow(m, t, arm);
    let f = m.read_u16(t + L::W70);
    let s = table_script(m, L::TURRET_SCRIPTS, f);
    anim::start(m, t, s);
    anim::step(m, t);
    mark_owner_5a(m, t);
    let go = m.read_u8(arm + L::DONE) == 0xFF;
    when(m, t, go, H::FINISH);
    Flow::Return
}

/// Fires from the muzzle of frame `W70` (if the root is not in command) and
/// releases the spark. Called from the turret's script. Original:
/// `M2Boss_Shell_Spawn_07c918`. Returns the spark (`a0`).
pub fn shoot(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(200);
    let arm = owner(m, t);
    let root = owner(m, arm);
    let i = u32::from(m.read_u16(t + L::W70).wrapping_mul(4)) as i16 as i32 as u32;
    let at = L::MUZZLE_OFFSETS.wrapping_add(i);
    let free = m.read_u8(root + L::PHASE) == 0;
    if taken(m, free, 180) {
        sound::play(m, L::SND_SHOT);
        let c = spawn_here(m, t, H::SHOT);
        let a = m.read_u16(t + L::W72);
        m.write_u16(c + L::W72, a);
        let (dx, dy) = (m.read_u16(at), m.read_u16(at + 2));
        add16(m, c + L::X, dx);
        add16(m, c + L::Y, dy);
    }
    let c = spawn_here(m, t, H::SPARK);
    let (dx, dy) = (m.read_u16(at), m.read_u16(at + 2));
    add16(m, c + L::X, dx);
    add16(m, c + L::Y, dy);
    c
}

// --- Turret smoke -----------------------------------------------------------

/// Original: `M2Boss_Smoke_Init_07c1b6`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    m.write_u16(t + L::W70, 0);
    m.write_u16(t + L::W72, 5);
    m.write_u16(t + L::W74, 0);
    set_handler(m, t, H::SMOKE_LOOP);
    smoke_loop(m)
}

/// Puffs to the left and right, more frequent the less health the turret has
/// left. Original: `M2Boss_Smoke_Init_07c1b6+$16`.
pub fn smoke_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(288);
    let turret = owner(m, t);
    follow(m, t, turret);
    layer(m, t, 0, L::SMOKE_LAYER);
    let arm = owner(m, turret);
    let go = m.read_u8(arm + L::PHASE) == 0xFF;
    when(m, t, go, H::FINISH);
    // `mulu`/`divu`: health × 10 / initial health (if the quotient does not
    // fit, the original leaves the product).
    let p = u32::from(m.read_u16(turret + L::HP)) * 10;
    let q = p.checked_div(u32::from(m.read_u16(turret + L::W7C))).unwrap_or(p);
    m.spend(if q > 0xFFFF { 76 } else { 140 });
    let d0 = if q > 0xFFFF { p } else { q } as u16;
    let at = L::SMOKE_RATES.wrapping_add(d0.wrapping_mul(2) as i16 as i32 as u32);
    let rate = m.read_u16(at);
    if branch(m, rate == 0) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(58 + 36 + 16);
    m.write_u16(t + L::W74, rate);
    for (w, puff) in [(L::W70, H::PUFF_LEFT), (L::W72, H::PUFF_RIGHT)] {
        let due = inc16(m, t + w) as i16 >= m.read_u16(t + L::W74) as i16;
        if taken(m, due, 80) {
            m.write_u16(t + w, 0);
            let c = spawn_here(m, t, puff);
            let a = m.read_u16(t + L::ATTR);
            m.write_u16(c + L::ATTR, a);
        }
    }
    Flow::Return
}

fn puff(m: &mut impl Machine, t: u32, vx: u16) -> Flow {
    let vx = player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_X, vx);
    let (vy, ay, ax) = L::PUFF_VEL;
    m.write_u16(t + L::VEL_Y, vy.wrapping_neg());
    let r = rng::next_regs(m);
    m.write_u16(t + L::ACC_Y, ay.wrapping_neg().wrapping_add((r & 0x3F).wrapping_sub(0x1F)));
    m.write_u16(t + L::ACC_X, ax);
    anim::start(m, t, L::S_PUFF);
    set_handler(m, t, H::PUFF_LOOP);
    puff_loop(m)
}

/// Original: `M2Boss_SmokePuff_Left_07c284`.
pub fn puff_left(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(262);
    anim::alloc_entry(m, t, L::PUFF_GFX);
    add16(m, t + L::X, 0xFFE0);
    add16(m, t + L::Y, 0x10);
    puff(m, t, L::PUFF_VX[0])
}

/// Original: `M2Boss_SmokePuff_Right_07c2ea`.
pub fn puff_right(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(236);
    anim::alloc_entry(m, t, L::PUFF_GFX);
    add16(m, t + L::X, 0x20);
    puff(m, t, L::PUFF_VX[1])
}

/// Original: `M2Boss_SmokePuff_Run_07c346`.
pub fn puff_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    let row = m.regs().d[4] as u16;
    motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    let go = anim::step(m, t);
    when(m, t, go, H::FINISH);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, H::FINISH);
    Flow::Return
}

// --- Projectile ------------------------------------------------------------

/// Projectile with angle `W72` and speed by difficulty. Original:
/// `M2Boss_Shell_Init_07c664`.
pub fn shot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(288);
    anim::alloc_entry(m, t, L::SHOT_GFX);
    let speed = soldier::by_difficulty(m, t, L::SHOT_SPEED);
    m.write_u16(t + L::VEL_X, speed);
    let a = m.read_u16(t + L::W72);
    let (vx, vy) = trig::polar(m, a, speed as i16);
    m.write_u16(t + L::VEL_X, vx as u16);
    m.write_u16(t + L::VEL_Y, vy as u16);
    m.write_u16(t + L::HP, 1);
    layer(m, t, 0xD000, 0x10);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::FLAGS_6B_SHOT);
    m.write_u16(t + L::W70, 0);
    anim::start(m, t, L::S_SHOT);
    set_handler(m, t, H::SHOT_LOOP);
    shot_loop(m)
}

/// Flies leaving a trail; bursts on hitting or touching something and goes out
/// if the arm is broken. Original: `M2Boss_Shell_Init_07c664+$68`.
pub fn shot_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let hit = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    when(m, t, hit, H::IMPACT);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let burst = m.read_u8(t + L::FLAGS_13) & L::FLAGS_13_BURST != 0;
    when(m, t, burst, H::SHOT_BURST);
    let n = inc16(m, t + L::W70) as i16;
    if taken(m, n >= L::SHOT_TRAIL_EVERY as i16, 60) {
        m.write_u16(t + L::W70, 0);
        spawn_here(m, t, H::FLASH);
    }
    // Looks at the arm (the turret's parent), not the root.
    let turret = owner(m, t);
    let arm = owner(m, turret);
    let broken = m.read_u8(arm + L::PHASE) == 0xFF;
    if taken(m, broken, 64) {
        m.write_u32(t + L::ANIM_BASE, T::NIL);
        set_handler(m, t, H::EXPLOSION);
    }
    let out = items::out_of_view_seen(m, t, None);
    when(m, t, out, H::FINISH);
    Flow::Return
}

/// Ground impact: column of flashes and explosion. Original:
/// `M2Boss_Shell_Impact_07c754`.
pub fn impact(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(488);
    sound::play(m, L::SND_IMPACT);
    spawner::install(m, t, L::IMPACT_FX);
    spawn_here(m, t, H::TRAIL);
    for (dy, delay) in L::IMPACT_COLUMN {
        let c = spawn_here(m, t, H::FLASH_DELAY);
        add16(m, c + L::Y, dy);
        m.write_u16(c + L::DELAY, delay);
        m.write_u16(c + L::ATTR, L::IMPACT_ATTR);
    }
    shot_burst(m)
}

/// Original: `M2Boss_Shell_Impact_07c754+$B4`.
pub fn shot_burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    m.write_u16(t + L::ATTR, L::IMPACT_ATTR);
    explosion::start(m, 8)
}

/// Delayed flash (with a slight offset in X). Original:
/// `M2Boss_Shell_FlashDelay_07c814`.
pub fn flash_delay(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let d = m.read_u16(t + L::DELAY).wrapping_sub(1);
    m.write_u16(t + L::DELAY, d);
    if taken(m, d == 0, 76) {
        let r = rng::next_regs(m);
        add16(m, t + L::X, (r & 0x2F).wrapping_sub(0x1F));
        set_handler(m, t, H::EXPLOSION);
    }
    Flow::Return
}

/// Trail of the impact (it hits). Original: `M2Boss_Shell_Trail_07c838`.
pub fn trail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_TRAIL);
    set_handler(m, t, H::TRAIL_LOOP);
    trail_loop(m)
}

/// Original: `M2Boss_Shell_Trail_07c838+$12`.
pub fn trail_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::FINISH);
    hits::run_attack_list(m, t);
    Flow::Return
}

/// Glint of the projectile's trail. Original: `M2Boss_Shell_Flash_07c868`.
pub fn flash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    anim::alloc_entry(m, t, L::SHOT_GFX);
    layer(m, t, 0x4000, 0x10);
    anim::start(m, t, L::S_FLASH);
    set_handler(m, t, H::FLASH_LOOP);
    flash_loop(m)
}

/// Original: `M2Boss_Shell_Flash_07c868+$32`.
pub fn flash_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    let go = anim::step(m, t);
    when(m, t, go, H::FINISH);
    Flow::Return
}

/// Spark at the cannon's muzzle. Original: `M2Boss_Shell_Spark_07c8b2`.
pub fn spark(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    anim::alloc_entry(m, t, L::SPARK_GFX);
    layer(m, t, 0x4000, 0x14);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::S_SPARK);
    set_handler(m, t, H::SPARK_LOOP);
    spark_loop(m)
}

/// Original: `M2Boss_Shell_Spark_07c8b2+$38`.
pub fn spark_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::FINISH);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, H::FINISH);
    Flow::Return
}

// --- Debris and final explosion --------------------------------------------

/// Piece thrown in a random direction at a random speed. Original:
/// `M2Boss_Debris_Init_07c996`.
pub fn debris(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(602);
    let r = rng::next_regs(m);
    let s = table_script(m, L::DEBRIS_SCRIPTS, r & 7);
    if taken(m, s != T::NIL, 16) {
        anim::start(m, t, s);
    }
    anim::alloc_entry(m, t, L::DEBRIS_GFX);
    let r = rng::next_regs(m);
    let i = u32::from((r & 0x3E).wrapping_sub(0x20) & 0xFF) * 2;
    let c = m.read_u16(L::DEBRIS_COS + i) as i16;
    let s = m.read_u16(L::DEBRIS_SIN + i);
    let k = ((r & 7) + 1) as i16;
    m.write_u16(t + L::VEL_Y, (i32::from(c) * i32::from(k)) as u16);
    m.write_u16(t + L::VEL_X, s << 2);
    // `muls` and `asr.w`: the shift only touches the low word.
    for f in [L::VEL_X, L::VEL_Y] {
        let k = ((rng::next_regs(m) & 3) + 2) as i16;
        let v = m.read_u16(t + f) as i16;
        let p = (i32::from(v) * i32::from(k)) as u16;
        m.write_u16(t + f, ((p as i16) >> 1) as u16);
    }
    set_handler(m, t, H::DEBRIS_LOOP);
    debris_loop(m)
}

/// Original: `M2Boss_Debris_Init_07c996+$A6`.
pub fn debris_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    anim::step(m, t);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, H::FINISH);
    Flow::Return
}

/// Three pieces of the wreck with the same offset (called from the script).
/// Returns the last one (`a0`). Original: `M2Boss_Wreck_Spawn0_07ca60` …
/// `M2Boss_Wreck_Spawn8_07ccb6`.
pub fn wreck(m: &mut impl Memory, t: u32, k: usize) -> u32 {
    m.spend(if k == 0 || k == 8 { 236 } else { 220 });
    let (descs, (dx, dy)) = L::WRECKS[k];
    let mut c = 0;
    for d in descs {
        c = if d == 0 { spawn_here(m, t, H::EXPLOSION_B) } else { spawner::install(m, t, d) };
        add16(m, c + L::X, dx);
        add16(m, c + L::Y, dy);
    }
    c
}

/// Hit of the final explosion (called from the script). Returns the created
/// task (`a0`). Original: `M2Boss_Burst_Spawn0_07cd06` …
/// `M2Boss_Burst_Spawn8_07cdf6`.
pub fn burst(m: &mut impl Memory, t: u32, k: usize) -> u32 {
    m.spend(96);
    let (b, dx, dy) = L::BURSTS[k];
    let c = spawn_here(m, t, H::BURST[b]);
    add16(m, c + L::X, dx);
    add16(m, c + L::Y, dy);
    c
}

/// One-frame hit box. Original: `M2Boss_Burst_HitboxA_07ce14` /
/// `HitboxB_07ce28` / `HitboxC_07ce3c`.
pub fn burst_hit(m: &mut impl Machine, b: usize) -> Flow {
    let t = m.task_register();
    m.spend(if b == 2 { 52 + 164 } else { 62 + 164 });
    m.write_u32(t + L::HITBOX, L::BURST_BOXES[b]);
    slug::clear_flags13(m, t);
    anim::alloc_entry(m, t, L::SHOT_GFX);
    manual_icons::stop_motion(m, t);
    layer(m, t, L::BURST_ATTR, 0x10);
    anim::start(m, t, L::S_BURST);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    tasks::finish(m)
}

/// Paints map piece `n` (0–7) of the boss's table (called by the script as the
/// scenery breaks). Original: `M2Boss_LeaSprite0..6_07ce92-07cece` (and the
/// eighth, `$07CED8`), which load `a2` and go on in `SdsRts_07cede`
/// (`jsr $05022A`).
pub fn wall_blit(m: &mut impl Memory, n: u32) {
    m.spend(if n < 7 { 30 + 16 } else { 20 + 16 });
    super::layer::blit(m, L::WALL_BLITS + n * L::WALL_BLIT_SIZE);
    m.spend(16);
}
