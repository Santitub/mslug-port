//! Stopped Slug: entering the wait (with the script that matches the slope) and
//! the stopped loop, which goes to the tilted wait if the wheels are not level,
//! to the jump if it loses the ground, to "ridden" if a player falls on it, to
//! the explosion if destroyed, or is removed if it leaves the screen; and the
//! tilted wait, which follows the slope until back on the flat.
//!
//! Original: `Slug_IdleEnterA_02dd20`, `Slug_IdleEnterB_02dd74`,
//! `Slug_IdleEnterC_02ddc8`, `Slug_Idle_02de18`, `Slug_IdleAngled_02deb4`
//! (`asm/slug/vehicle_02dd20.s`), `Slug_PhysicsF_02a824`,
//! `Slug_CheckPlayersNear_02acb8`, `Slug_SetField89_02aca2`,
//! `Slug_TryStartDestroyed_02a664` (`asm/slug/helpers_0295a6.s`), `$0304C4`,
//! `$02788C`, `$03076A`, `$03EECC`, `$03EF14` and `$032D6C`.

use super::{anim, fort, pickup, player, slope, slug, slug_attack, slug_jump, tasks};
use crate::cycles::{branch, BRA, JMP_ABS, JSR, RTS};
use crate::layout::{slug_idle as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn wheels(m: &mut impl Memory, t: u32) -> (u32, u32) {
    (m.read_u32(t + L::WHEEL_FRONT), m.read_u32(t + L::WHEEL_REAR))
}

/// Enters the wait with script set `scripts` (A or B): script by slope, `+$20`,
/// no acceleration or extra routine, waiting hit box, and goes on in the
/// stopped loop. Original: `Slug_IdleEnterA_02dd20` / `B_02dd74` / `C_02ddc8`.
pub fn enter(m: &mut impl Machine, scripts: u32, jump: u32) -> Flow {
    let t = m.task_register();
    m.spend(70 + 130 + jump);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    let idx = slug::slope_anim_idx(m, t);
    let script = m.read_u32(scripts + u32::from(idx) * 4);
    slug::start_script(m, t, script);
    m.write_u8(t + L::BYTE_20, L::BYTE_20_BASE.wrapping_add(idx as u8));
    m.write_u16(t + L::ACC_X, 0);
    m.write_u32(t + L::HANDLER_60, L::NO_HANDLER);
    m.write_u32(t + L::HITBOX_CB, L::IDLE_HITBOX);
    m.write_u32(t + T::HANDLER, L::IDLE);
    idle(m)
}

/// Stopped loop. Original: `Slug_Idle_02de18`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    slug::update_anim(m, t);
    leave_chassis_regs(m, t);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_4 | L::MANNED, true);
    m.write_u16(t + L::VEL_X, 0);
    let level = physics(m, t);
    slug::go_if(m, t, !level, L::ANGLED);
    m.spend(48);
    slug::update_steering(m, t);
    anim::step(m, t);
    let air = slug::ground_contact(m, t).in_air;
    slug::go_if(m, t, air, L::JUMP);
    m.spend(JSR);
    let boarded = players_board(m, t);
    slug::go_if(m, t, boarded, L::HUNKER);
    m.spend(JSR);
    let dead = try_destroy(m, t);
    slug::go_if(m, t, dead, L::DEATH_EXPLODE);
    slug::view_tail_flagged(m, t)
}

/// Registers left by [`slug::update_anim`] and used by the original afterwards:
/// `d3` = -1 if the front wheel stands higher than the rear one (0 otherwise)
/// and `d4` = ground under the rear one.
pub fn leave_chassis_regs(m: &mut impl Machine, t: u32) {
    let (a, b) = wheels(m, t);
    let (ga, gb) = (m.read_u16(a + L::WHEEL_GROUND), m.read_u16(b + L::WHEEL_GROUND));
    let mut r = m.regs();
    r.d[3] = if (ga.wrapping_sub(gb) as i16) < 0 { 0xFFFF_FFFF } else { r.d[3] & 0xFFFF_0000 };
    r.d[4] = (r.d[4] & 0xFFFF_0000) | u32::from(gb);
    m.set_regs(r);
}

/// One frame's physics while stopped: level bits, stop against walls, step with
/// the base Y and the arrows. Returns whether the wheels are still level (the
/// original leaves C = no). Original: `Slug_PhysicsF_02a824`.
pub fn physics(m: &mut impl Machine, t: u32) -> bool {
    m.spend(JSR);
    update_level_bits(m, t);
    slug::block_walls(m, t);
    m.spend(3 * JSR);
    step_on_base(m, t);
    player::dir_flags(m, t);
    level_result(m, t)
}

/// [`wheels_level`] and the exit of the physics with C = not level.
pub(super) fn level_result(m: &mut impl Memory, t: u32) -> bool {
    let level = wheels_level(m, t);
    branch(m, level);
    m.spend(20 + RTS);
    level
}

/// Bits 4 and 5 of `+$13`: cleared if both wheels are at the same height or
/// either has counter `+$8E` running; otherwise, set. Original: `$0304C4`.
pub fn update_level_bits(m: &mut impl Memory, t: u32) {
    let (a, b) = wheels(m, t);
    m.spend(56);
    let same = m.read_u16(a + L::WHEEL_Y) == m.read_u16(b + L::WHEEL_Y);
    let mut on = false;
    if !branch(m, same) {
        on = (m.read_u16(b + L::WHEEL_PULSE) | m.read_u16(a + L::WHEEL_PULSE)) == 0;
        m.spend(56);
        branch(m, on);
    }
    m.spend(if on { 32 } else { 32 + BRA } + RTS);
    set_bits(m, t + L::FLAGS_13, L::LEVEL_BITS, on);
}

/// Movement step ([`slope::move_b`]) with the base Y (`+$82`) instead of the
/// sprite's, and the depth shading. Returns the C of `move_b`. Original:
/// `$02788C`.
pub fn step_on_base(m: &mut impl Machine, t: u32) -> bool {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::BASE_Y));
    m.write_u16(L::WORK_POS[0], x);
    m.write_u16(L::WORK_POS[1], y);
    for (w, k) in L::WORK_SUB.into_iter().zip(0..) {
        let v = m.read_u8(t + L::SUB + k);
        m.write_u8(w, v);
    }
    m.spend(100);
    let c = slope::move_b(m, t, at);
    branch(m, !c);
    m.spend(148);
    let (x, y) = (m.read_u16(L::WORK_POS[0]), m.read_u16(L::WORK_POS[1]));
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::BASE_Y, y & L::BASE_Y_MASK);
    for (w, k) in L::WORK_SUB.into_iter().zip(0..) {
        let v = m.read_u8(w);
        m.write_u8(t + L::SUB + k, v);
    }
    anim::apply_depth(m, t);
    c
}

/// Are the front and rear wheels level? Yes if either stands on soft ground or
/// the height difference is one of `LEVEL_DIFFS`. Original: `$03076A` (Z =
/// yes).
pub fn wheels_level(m: &mut impl Memory, t: u32) -> bool {
    let (a, b) = wheels(m, t);
    let soft = (m.read_u8(a + L::WHEEL_STATE) | m.read_u8(b + L::WHEEL_STATE)) & L::WHEEL_SOFT != 0;
    m.spend(64);
    if branch(m, soft) {
        m.spend(4 + RTS);
        return true;
    }
    let (ya, yb) = (m.read_u16(a + L::WHEEL_Y), m.read_u16(b + L::WHEEL_Y));
    let d = if ya < yb { yb - ya } else { ya - yb };
    m.spend(40);
    for diff in L::LEVEL_DIFFS {
        m.spend(8);
        if branch(m, d == diff) {
            m.spend(4 + RTS);
            return true;
        }
    }
    m.spend(RTS);
    false
}

/// Active player `p` (0 or 1) touching the Slug's boarding box. Original:
/// `$03EECC` (p = 0) / `$03EF14` (p = 1).
pub fn player_near(m: &mut impl Memory, t: u32, p: u32) -> Option<u32> {
    const OUT: u32 = 20 + RTS;
    let enabled = m.read_u8(L::ENABLED) != 0;
    m.spend(16);
    if !branch(m, enabled) {
        m.spend(OUT);
        return None;
    }
    m.spend(34);
    let mut e = tasks::player_task_if_alive(m, p);
    if !branch(m, e.is_none()) {
        m.spend(34);
        e = e.filter(|&e| pickup::touches(m, t, e, L::BOARD_BOX));
        if !branch(m, e.is_none()) {
            m.spend(12);
        }
    }
    m.spend(20);
    branch(m, e.is_some());
    m.spend(OUT);
    e
}

/// Player `n` (1 or 2) gets in if falling onto the Slug and not already riding:
/// the Slug becomes theirs and the riding is signalled. Original: `$032D6C` (C
/// = got in).
pub fn board(m: &mut impl Memory, t: u32, n: u8) -> bool {
    use crate::cycles::{branch, BRA, RTS};
    const NO: u32 = 20 + RTS;
    for k in 1..=2 {
        m.spend(8);
        if !branch(m, n != k) {
            m.spend(20 + BRA);
            break;
        }
    }
    let Some(&p) = L::PLAYERS.get(usize::from(n).wrapping_sub(1)) else {
        m.spend(BRA + NO);
        return false;
    };
    let status = m.read_u8(p + L::P_STATUS);
    let air = m.read_u8(p + L::P_AIR);
    let vy = m.read_u16(p + L::P_VEL_Y) as i16;
    for no in [status & L::P_RIDING != 0, air & L::P_DESCENDING == 0, air & L::P_IN_AIR == 0, vy >= 0] {
        m.spend(16);
        if branch(m, no) {
            m.spend(NO);
            return false;
        }
    }
    m.spend(104);
    m.write_u8(t + L::CONTROLLER, n);
    m.write_u8(p + L::P_STATUS, status | L::P_RIDING);
    let pilot = m.read_u8(p + L::PILOT);
    m.write_u8(t + L::PILOT, pilot);
    mark_boarded(m);
    true
}

/// Original: `Slug_SetField89_02aca2`.
pub fn mark_boarded(m: &mut impl Memory) {
    m.spend(72 + crate::cycles::RTS);
    m.write_u8(L::SLUG + L::BOARDED, L::BOARDED_ON);
}

/// Has any player got in (first 1, then 2)? Original:
/// `Slug_CheckPlayersNear_02acb8`.
pub fn players_board(m: &mut impl Memory, t: u32) -> bool {
    const OUT: u32 = 20 + RTS;
    let loaded = m.read_u8(L::SCENE_LOADED) != 0;
    m.spend(20);
    if !branch(m, loaded) {
        m.spend(BRA + OUT);
        return false;
    }
    for p in 0..2u8 {
        m.spend(JSR);
        let near = player_near(m, t, u32::from(p)).is_some();
        if !branch(m, !near) {
            m.spend(JSR);
            let boarded = board(m, t, p + 1);
            if branch(m, boarded) {
                m.spend(OUT);
                return true;
            }
        }
    }
    m.spend(OUT);
    false
}

/// Without a driver and without the range timer, starts the destruction (and
/// returns no); otherwise, returns whether it is marked as destroyed. Original:
/// `Slug_TryStartDestroyed_02a664`.
pub fn try_destroy(m: &mut impl Memory, t: u32) -> bool {
    if start_destroyed(m, t, L::DESTROYED) {
        m.spend(16 + 28 + 20 + RTS);
        return false;
    }
    m.spend(JMP_ABS);
    fort::dead(m, t)
}

/// Without a driver and without the range timer, sets `bits` in `+$13` and
/// starts the destruction. Counts both tests.
pub(super) fn start_destroyed(m: &mut impl Memory, t: u32, bits: u8) -> bool {
    let manned = m.read_u8(t + L::FLAGS_8D) & L::MANNED != 0;
    m.spend(16);
    if branch(m, manned) {
        return false;
    }
    let timer = m.read_u16(L::RANK_TIMER) != 0;
    m.spend(16);
    if branch(m, timer) {
        return false;
    }
    set_bits(m, t + L::FLAGS_13, bits, true);
    m.write_u32(t + T::HANDLER, L::DEATH_START);
    true
}

// --- Tilted wait (`Slug_IdleAngled_02deb4`) -----------------------------

/// Tilts the sprite by slope `angle` (storing it in `SLOPE`).
fn tilt(m: &mut impl Memory, t: u32, angle: u16) {
    m.write_u16(t + L::SLOPE, angle);
    slug::tilt_script(m, t, angle, L::ANGLED_SCRIPTS);
    m.write_u8(t + L::BYTE_20, L::BYTE_20_ANGLED);
}

/// Entry: no acceleration, tilted, no extra routine and with the waiting box.
/// Original: `Slug_IdleAngled_02deb4`.
pub fn angled_enter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72 + 112);
    m.write_u16(t + L::ACC_X, 0);
    let angle = slug::terrain_slope(m, t).2;
    tilt(m, t, angle);
    m.write_u32(t + L::HANDLER_60, L::NO_HANDLER);
    m.write_u32(t + L::HITBOX_CB, L::IDLE_HITBOX);
    m.write_u32(t + T::HANDLER, L::ANGLED_LOOP);
    angled(m)
}

/// Loop: stopped (with setting `LAYOUT_BOOST` the original computes a slope
/// thrust over the speed, which it has just set to 0, so nothing changes),
/// follows the slope and goes to flat, jumping, ridden, destroyed, or is
/// removed on leaving. Original: `Slug_IdleAngled_02deb4+$6A`.
pub fn angled(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_2 | L::BIT_8D_4 | L::MANNED, true);
    slug::update_anim(m, t);
    leave_chassis_regs(m, t);
    m.write_u16(t + L::VEL_X, 0);
    if m.read_u8(L::CONTROL_LAYOUT) == L::LAYOUT_BOOST {
        m.spend(12 + 12);
    }
    let v = m.read_u16(t + L::VEL_X);
    let v = slug::boost(m, t, v);
    m.write_u16(t + L::VEL_X, v);
    m.spend(60);
    slug::update_steering(m, t);
    slug_attack::physics_c(m, t);
    let angle = slug::terrain_slope(m, t).2;
    let old = m.read_u16(t + L::SLOPE);
    if !branch(m, angle == old) {
        m.spend(44 + 36);
        tilt(m, t, angle);
    }
    m.spend(32);
    anim::step(m, t);
    let hill = slug_jump::stored_slope_is_hill(m, t);
    if !branch(m, hill) {
        m.spend(BRA + 28);
        m.write_u32(t + T::HANDLER, L::ENTER_C);
    }
    m.spend(JSR);
    let air = slug::ground_contact(m, t).in_air;
    slug::go_if(m, t, air, L::JUMP_B);
    m.spend(JSR);
    let boarded = players_board(m, t);
    slug::go_if(m, t, boarded, L::MOUNT);
    m.spend(JSR);
    let dead = try_destroy(m, t);
    slug::go_if(m, t, dead, L::DEATH_EXPLODE);
    slug::view_tail_flagged(m, t)
}

// --- Jump without a driver (`Slug_Jump_02e092`) --------------------------

/// Tilts the sprite like the jump: `+$20` = index / 4 and bit 2 of `+$8D`.
fn tilt_jump(m: &mut impl Memory, t: u32, angle: u16) {
    m.write_u16(t + L::SLOPE, angle);
    let k = slug::tilt_script(m, t, angle, L::ANGLED_SCRIPTS);
    m.write_u8(t + L::BYTE_20, (k >> 2) as u8);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_2, true);
}

/// The Slug without a driver falls (loses the ground): gravity, no horizontal
/// speed, the base Y goes up 4 (and not below Y), tilted to the slope and with
/// the waiting box. Original: `Slug_Jump_02e092`.
pub fn jump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88 + 60 + 154);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u16(t + L::ACC_Y, L::JUMP_ACC_Y);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::ACC_X, 0);
    let base = m.read_u16(t + L::BASE_Y).wrapping_add(L::JUMP_BASE_STEP);
    m.write_u16(t + L::BASE_Y, base);
    let y = m.read_u16(t + L::Y);
    if !branch(m, (y as i16) <= (base as i16)) {
        m.spend(12);
        m.write_u16(t + L::BASE_Y, y);
    }
    let angle = slug::terrain_slope(m, t).2;
    tilt_jump(m, t, angle);
    m.write_u32(t + L::HANDLER_60, L::NO_HANDLER);
    m.write_u32(t + L::HITBOX_CB, L::IDLE_HITBOX);
    m.write_u32(t + T::HANDLER, L::JUMP_LOOP);
    jump_loop(m)
}

/// Left in the air on leaving a slope: like [`jump`] without tilting. Original:
/// `Slug_JumpB_02e04a`.
pub fn jump_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88 + 76);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u16(t + L::ACC_Y, L::JUMP_ACC_Y);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::ACC_X, 0);
    let base = m.read_u16(t + L::BASE_Y).wrapping_add(L::JUMP_BASE_STEP);
    m.write_u16(t + L::BASE_Y, base);
    let y = m.read_u16(t + L::Y);
    if !branch(m, (y as i16) <= (base as i16)) {
        m.spend(12);
        m.write_u16(t + L::BASE_Y, y);
    }
    m.write_u32(t + L::HANDLER_60, L::NO_HANDLER);
    m.write_u32(t + L::HITBOX_CB, L::IDLE_HITBOX);
    m.write_u32(t + T::HANDLER, L::JUMP_B_LOOP);
    jump_b_loop(m)
}

/// Sets bit 2 of `+$8D` every frame and goes on like [`jump_loop`]. Original:
/// `Slug_JumpB_02e04a+$3E`.
pub fn jump_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + JMP_ABS);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_2, true);
    jump_loop(m)
}

/// Falling: fall limit, physics in the air (on touching ground, to the wait),
/// on the way down brakes on the wheels and follows the slope; on the ground it
/// can be destroyed; removed on leaving. Original: `Slug_Jump_02e092__L02e12c`.
pub fn jump_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    let vy = slug::clamp(m, t + L::VEL_Y, L::JUMP_MAX_VEL_Y);
    m.write_u16(t + L::VEL_Y, vy);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_1 | L::BIT_8D_5, true);
    slug::update_anim_keep_idx(m, t);
    leave_chassis_regs(m, t);
    let row = m.regs().d[4] as u16;
    let landed = slug::physics_air(m, t, row);
    slug::go_if(m, t, landed, L::ENTER_C);
    m.spend(44);
    slug::update_steering(m, t);
    anim::step(m, t);
    let vy = m.read_u16(t + L::VEL_Y) as i16;
    if !branch(m, vy > 0) {
        m.spend(JSR + 8);
        let wheels = slug::ground_contact(m, t).wheels;
        if !branch(m, wheels <= 0) {
            m.spend(24);
            m.write_u16(t + L::VEL_X, 0);
            m.write_u16(t + L::ACC_X, 0);
        }
        m.spend(JSR + 12);
        let angle = slug::terrain_slope(m, t).2;
        let old = m.read_u16(t + L::SLOPE);
        if !branch(m, angle == old) {
            m.spend(44 + 78);
            tilt_jump(m, t, angle);
        }
    }
    let air = m.read_u8(t + L::FLAGS_8D) & L::BIT_8D_1 != 0;
    m.spend(16);
    if !branch(m, air) {
        m.spend(JSR);
        let dead = try_destroy(m, t);
        slug::go_if(m, t, dead, L::DEATH_EXPLODE);
    }
    slug::view_tail_flagged(m, t)
}
