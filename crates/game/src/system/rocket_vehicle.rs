//! Rocket launcher vehicle (template 89) and its driver.
//!
//! The vehicle rolls on a chain of three links (the Slug's, "on wheels"
//! variant): the slope between the wheels gives the wheel speed, and that the
//! phase (0…2) with which it picks script and boxes. With the wheel out of
//! phase (nearly always on a slope) it goes to the "on a slope" states, which
//! advance or wait until back in phase. On the flat it waits, moves from edge
//! to edge, turns and, with a player in range, goes on alert and lets the
//! driver aim, fire and reload (the driver reports with `SIGNAL`). When
//! destroyed, it drops the wheels and disappears.
//!
//! The driver is a child task that copies the vehicle's `STATE` and, on a
//! change, jumps to its sub-state through table `RIDER_JUMP`; follows the
//! vehicle with its wheel phase and, when that is destroyed, flies off like the
//! bazooka weapon ([`bazooka_weapon::Kit`]). Its flash and rocket are the
//! bazooka's with other tables.
//!
//! Original: `RocketVehicle_Tmpl59_06ba2c` …
//! `RocketVehicle_DeathExplodeB_06d602`
//! (`asm/enemies/soldiers/bazooka_rocketvehicle_walker_06a000.s`). The
//! decompilation's names `Die`/`Wreck` are actually the slope states (here
//! `slope_drive`/`slope_wait`).

use super::bazooka_weapon::{self, Kit};
use super::{anim, banner, bazooka, collision, contact, fort, hits, items, manual_icons, pickup, platforms, prisoner, score, slug, slug_idle, soldier, sound, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{rocket_vehicle as L, task as T, PLAYER_ENTITY};
use crate::mem::{Flow, Machine, Memory};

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

fn dec8(m: &mut impl Memory, a: u32) -> i8 {
    let v = m.read_u8(a).wrapping_sub(1);
    m.write_u8(a, v);
    v as i8
}

fn dec16(m: &mut impl Memory, a: u32) -> i16 {
    let v = m.read_u16(a).wrapping_sub(1);
    m.write_u16(a, v);
    v as i16
}

fn clear8(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v & !bits);
}

fn set8(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | bits);
}

fn mirrored(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & 1 != 0
}

fn wants_right(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::WANT_FACING) & 1 != 0
}

fn toggle_want(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::WANT_FACING);
    m.write_u8(t + L::WANT_FACING, f ^ 1);
}

fn alt(m: &mut impl Memory, t: u32) -> usize {
    usize::from(m.read_u8(t + L::ALT) != 0)
}

/// Starts the script of `table` (four, by phase) for phase `p`.
fn start_from(m: &mut impl Memory, t: u32, table: u32, p: u8) {
    let s = m.read_u32(table + u32::from(p & 3) * 4);
    if taken(m, s != L::NO_SCRIPT, 16) {
        anim::start(m, t, s);
    }
}

// --- Auxiliares (`$06D05C`…`$06D602`) -----------------------------------

/// Wheel phase: `None` (the original leaves C and `d0` = 3) if the wheel speed
/// is not a multiple of 8. Original: `RocketVehicle_WheelPhase_06d1dc`.
pub fn phase(m: &mut impl Memory, t: u32) -> Option<u8> {
    m.spend(20);
    let w = m.read_u16(t + L::WHEEL);
    if branch(m, w & 7 != 0) {
        m.spend(40);
        return None;
    }
    m.spend(76);
    Some((((w & 0x1F) >> 3) & 3) as u8)
}

/// Is it facing away from where it wants to go? Original:
/// `RocketVehicle_FacingMismatch_06d206`.
pub fn facing_mismatch(m: &mut impl Memory, t: u32) -> bool {
    m.spend(44 + 36);
    let other = (m.read_u8(t + L::WANT_FACING) & 1) != (m.read_u8(t + L::FACING) & 1);
    branch(m, other)
}

/// Out of view or too far left? Original: `RocketVehicle_OffWorldOrLeft_06d05c`
/// (C = yes).
pub fn off_world_or_left(m: &mut impl Memory, t: u32) -> bool {
    m.spend(40 + 36);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    if branch(m, out) {
        return true;
    }
    m.spend(16);
    let left = (m.read_u16(t + L::X) as i16) < L::LEFT_LIMIT;
    branch(m, left)
}

/// Original: `RocketVehicle_SetFlags45_06d446`.
pub fn set_flags45(m: &mut impl Memory, t: u32) {
    m.spend(48);
    set8(m, t + L::FLAGS2, L::FLAGS2_45);
}

/// Hit, contact and attack boxes of its phase. Original:
/// `RocketVehicle_Fire_06d484` (it does not fire: only sets boxes).
pub fn set_boxes(m: &mut impl Memory, t: u32) {
    m.spend(72 + 136);
    let k = u32::from(m.read_u8(t + L::PHASE) & 3) * 4;
    let other = alt(m, t);
    taken(m, other != 0, 20);
    let a = L::PHASE_ATTACKS[other];
    for (table, field) in [(L::PHASE_HITBOX, L::HITBOX), (L::PHASE_CONTACT, L::CONTACT_BOX), (a, L::ATTACKS)] {
        let v = m.read_u32(table + k);
        m.write_u32(t + field, v);
    }
}

/// Graphics of its variant, and timer. Original:
/// `RocketVehicle_PlayCry_06d574`.
pub fn alloc_gfx(m: &mut impl Memory, t: u32) {
    bazooka::alloc_gfx_with(m, t, L::GFX_VARIANT, L::GFX_TABLE);
}

/// Stop against walls, step with the base Y, and wheels level? Original:
/// `RocketVehicle_Chain3Step_06d088` (C = no; nobody looks at it).
pub fn chain_step(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16 + 32 + 36);
    let wall = slug::wheel_against_wall(m, t);
    taken(m, wall.is_some(), 16);
    if let Some((_, dir)) = wall {
        slug::latch_x(m, dir as u16);
    }
    slug_idle::step_on_base(m, t);
    let level = slug_idle::wheels_level(m, t);
    !branch(m, level)
}

/// Angle between the first two wheels (rounded to 8 except on odd stretches)
/// and the mean Y of both. Original: `RocketVehicle_SlopeAngle_06d0b4`.
pub fn slope_angle(m: &mut impl Memory, t: u32) -> u16 {
    m.spend(170 + 16);
    let a = m.read_u32(t + L::LINKS[0]);
    let b = m.read_u32(t + L::LINKS[1]);
    let dx = m.read_u16(a + L::X).wrapping_sub(m.read_u16(b + L::X));
    let (ya, yb) = (m.read_u16(a + L::Y), m.read_u16(b + L::Y));
    m.write_u16(t + L::Y, ya.wrapping_add(yb) >> 1);
    let d0 = u16::from(banner::atan2(m, dx, ya.wrapping_sub(yb)));
    let odd = (d0.wrapping_add(8) >> 4) & 1 != 0;
    if !taken(m, !odd, 12) {
        d0
    } else {
        d0.wrapping_add(4) & 0xF8
    }
}

/// Wheel speed by the slope (slows uphill). Original:
/// `RocketVehicle_SlopeToSpeed_06d1a4`.
pub fn slope_to_speed(m: &mut impl Memory, t: u32, angle: u16) {
    m.spend(16 + 16 + 16 + 38);
    let mut b = (angle as u8).wrapping_add(L::SLOPE_BIAS);
    if taken(m, (b as i8) < 0, 4) {
        b = 0;
    }
    taken(m, u16::from(b) >= L::SLOPE_MAX, 4);
    let mut v = u16::from(b).min(L::SLOPE_MAX);
    let forward = !mirrored(m, t);
    if taken(m, forward, 12) {
        v = L::SLOPE_MAX - v;
    }
    m.write_u16(t + L::WHEEL, v >> 2);
}

/// Is the link it wants to go to blocked? Original:
/// `RocketVehicle_LinkBlocked_06d13c` (C = yes).
pub fn link_blocked(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 32 + 36);
    let right = wants_right(m, t);
    branch(m, !right);
    let l = if right { L::LINKS[0] } else { L::LINKS[1] };
    let c = m.read_u32(t + l);
    let blocked = m.read_u8(c + L::LINK_FLAGS) & L::LINK_BLOCKED != 0;
    if !branch(m, blocked) && right {
        m.spend(10);
    }
    blocked
}

/// One frame's physics: with the scene; in the air it falls; on the ground it
/// rolls with the chain and works out slope and wheel speed. Returns whether
/// the front link is blocked. Original: `RocketVehicle_GroundPhysics_06d0f6` (C
/// = bloqueado).
pub fn ground_physics(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16);
    let frozen = m.read_u8(t + L::FLAGS2) & L::FROZEN != 0;
    if branch(m, frozen) {
        m.spend(36);
        return false;
    }
    m.spend(32);
    platforms::move_base_with_scene(m, t);
    let air = slug::ground_contact(m, t).in_air;
    if taken(m, air, 38 + 36) {
        m.write_u16(t + L::ACC_Y, L::AIR_ACC_Y);
        let row = m.regs().d[4] as u16;
        slug::move_on_base(m, t, row);
        return false;
    }
    m.spend(92);
    chain_step(m, t);
    let a = slope_angle(m, t);
    m.write_u8(t + L::SLOPE, a as u8);
    slope_to_speed(m, t, a);
    link_blocked(m, t)
}

/// Releases its two piece launchers. Returns the second (left in `a0`).
/// Original: `RocketVehicle_DeathDebris_06d59c`.
pub fn death_debris(m: &mut impl Memory, t: u32) -> u32 {
    bazooka::death_debris_with(m, t, [L::DEBRIS_A, L::DEBRIS_B])
}

/// Burst with explosion. Returns the explosion (left in `a0`). Original:
/// `RocketVehicle_DeathExplodeA_06d5cc` and its copy `…B_06d602`.
pub fn death_explode(m: &mut impl Memory, t: u32) -> u32 {
    bazooka::death_explode_with(m, t, L::DEBRIS_B)
}

// --- Vehicle (`$06BA2C`…`$06C562`) --------------------------------------

/// Wheel phase, script of `table` and boxes; `false` (C in the original) if the
/// wheel is out of phase: the caller goes to [`slope_drive`].
fn pick(m: &mut impl Memory, t: u32, table: u32) -> bool {
    m.spend(16);
    let p = phase(m, t);
    branch(m, p.is_none());
    let Some(p) = p else { return false };
    m.spend(58 + 26);
    m.write_u8(t + L::PHASE, p);
    start_from(m, t, table, p);
    set_boxes(m, t);
    true
}

/// Has it left the stored phase? (`bcs`, `cmp`, `beq`.)
fn off_phase(m: &mut impl Memory, t: u32) -> bool {
    let p = phase(m, t);
    if branch(m, p.is_none()) {
        return true;
    }
    m.spend(12);
    let same = p == Some(m.read_u8(t + L::PHASE));
    !branch(m, same)
}

/// `true` if the wheel is out of phase (with the caller's `bcs`).
fn no_phase(m: &mut impl Memory, t: u32) -> bool {
    let p = phase(m, t);
    branch(m, p.is_none())
}

fn set_vx(m: &mut impl Memory, t: u32) {
    let v = m.read_u16(t + L::SPEED);
    let left = !wants_right(m, t);
    taken(m, left, 4);
    let v = if !left { v } else { v.wrapping_neg() };
    m.write_u16(t + L::VEL_X, v);
}

/// Does it turn around at an edge? If it has arrived (`edge`) and wants to go
/// towards it (`right`); `cost`, the cost of the change.
fn turns_at(m: &mut impl Memory, t: u32, edge: bool, right: bool, cost: u32) -> bool {
    taken(m, edge, 16) && {
        let toward = wants_right(m, t) == right;
        taken(m, toward, cost)
    }
}

fn stop_x(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, h);
}

/// End of the states: death and, out of view, drops the wheels. Original:
/// `RocketVehicle_Wreck_06c37c__L06c448`.
fn end_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16 + 16 + 16);
    let dead = fort::dead(m, t);
    when(m, t, dead, L::CORPSE);
    let out = off_world_or_left(m, t);
    when(m, t, out, L::DETACH);
    Flow::Return
}

/// Hits with their sound (and `HURT` for the driver) and [`end_tail`]. The
/// `lea Hurt` after the original's `bra` is never reached. Original:
/// `RocketVehicle_Wreck_06c37c__L06c418`.
fn hit_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(28);
    m.write_u8(t + L::HURT, 0);
    let hit = fort::take_hit(m, t, Some(L::HIT_SOUNDS));
    if taken(m, hit, 74) {
        clear8(m, t + L::FLAGS2, L::HIT);
        m.write_u8(t + L::HURT, 1);
    }
    end_tail(m, t)
}

fn attack_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(42);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    hit_tail(m, t)
}

/// Setup (`alt` = the template with the alternative attacks): ground, facing,
/// graphics, speed/timer/health by difficulty, boxes, wheel chain and driver;
/// then waits. Original: `RocketVehicle_Tmpl59_06ba2c` (and `+$08`).
pub fn start(m: &mut impl Machine, alt: bool) -> Flow {
    let t = m.task_register();
    m.spend(if alt { 12 } else { 22 } + 562);
    m.write_u8(t + L::ALT, u8::from(alt));
    slug::clear_flags13(m, t);
    collision::snap_to_ground(m, t);
    let side = m.read_u8(t + L::PARAM_SIDE) & 1;
    m.write_u8(t + L::FACING, side);
    m.write_u8(t + L::WANT_FACING, side);
    set_flags45(m, t);
    let g = m.read_u8(t + L::PARAM_GFX);
    m.write_u8(t + L::GFX_VARIANT, g);
    alloc_gfx(m, t);
    for (table, field) in [(L::T_SPEED, L::SPEED), (L::T_TIMER, L::TIMER), (L::T_HP, L::HP)] {
        let v = soldier::by_difficulty(m, t, table);
        m.write_u16(t + field, v);
    }
    anim::set_attr(m, t, L::ATTR_INIT);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_MASK) | L::ATTR_BITS);
    m.write_u32(t + L::CONTACT_BOX, L::CONTACT_INIT);
    m.write_u32(t + L::HITBOX, L::HITBOX_INIT);
    m.write_u8(t + L::SLOPE, 0);
    m.write_u16(t + L::WHEEL, L::WHEEL_INIT);
    m.write_u8(t + L::PHASE, L::NO_PHASE);
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::BASE_Y, y);
    slug::build_chain_alt(m, t);
    let r = tasks::spawn(m, L::RIDER, t);
    anim::copy_sprite_pos(m, t, r);
    for (from, to) in [(L::MEASURE, L::MEASURE), (L::PARAM_RANGE, L::PARAM_RANGE), (L::PARAM_GFX, L::GFX_VARIANT)] {
        let v = m.read_u8(t + from);
        m.write_u8(r + to, v);
    }
    set8(m, t + L::FLAGS_6B, L::HAS_RIDER);
    idle(m)
}

/// Walks to where it wants to go. Original: `RocketVehicle_Drive_06bb02`.
pub fn drive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40 + 28);
    m.write_u8(t + L::STATE, L::ST_DRIVE);
    set_vx(m, t);
    let other = facing_mismatch(m, t);
    branch(m, other);
    let table = L::S_DRIVE[usize::from(other)];
    if !pick(m, t, table) {
        return slope_drive(m);
    }
    // The first of the two blocks ends in another `bra`.
    m.spend(if !other { 10 } else { 0 });
    m.spend(28);
    set_handler(m, t, L::DRIVE_LOOP);
    drive_loop(m)
}

/// On being blocked, hitting a wall or reaching an edge it stops (and wants to
/// go the other way); also with a player in range. Original:
/// `RocketVehicle_SpritesB_06bba0+$16`.
pub fn drive_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    contact::touch_players(m, t);
    let blocked = ground_physics(m, t);
    if taken(m, blocked, 44) {
        toggle_want(m, t);
        set_handler(m, t, L::STOP);
    }
    let p = phase(m, t);
    branch(m, p.is_none());
    let Some(p) = p else { return slope_drive(m) };
    let changed = p != m.read_u8(t + L::PHASE);
    m.spend(12);
    if taken(m, changed, 16) {
        let other = facing_mismatch(m, t);
        branch(m, other);
        let table = L::S_DRIVE_LOOP[usize::from(other)];
        if !pick(m, t, table) {
            return slope_drive(m);
        }
        m.spend(if other { 0 } else { 10 });
    }
    m.spend(32 + 16);
    anim::step(m, t);
    let wall = bazooka::wall_ahead(m, t);
    if taken(m, wall, 54) {
        toggle_want(m, t);
        set_handler(m, t, L::STOP);
    } else {
        m.spend(16 + 16);
        let edge = m.read_u16(t + L::X) as i16 <= L::EDGES.0;
        if turns_at(m, t, edge, false, 56) {
            set8(m, t + L::WANT_FACING, 1);
            stop_x(m, t, L::STOP);
        }
        let edge = m.read_u16(t + L::X) as i16 >= L::EDGES.1;
        if turns_at(m, t, edge, true, 56) {
            clear8(m, t + L::WANT_FACING, 1);
            stop_x(m, t, L::STOP);
        }
    }
    // With a player in range it stops (it does not go on alert: the wait will
    // do that).
    let near = bazooka::attack_timer_in_range_with(m, t, L::RANGE_TABLES);
    if taken(m, near, 40) {
        stop_x(m, t, L::STOP);
    }
    attack_tail(m, t)
}

/// Stops. Original: `RocketVehicle_Stop_06bcfc`.
pub fn stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    m.write_u8(t + L::STATE, L::ST_DRIVE);
    if no_phase(m, t) {
        return slope_drive(m);
    }
    m.spend(16);
    let other = facing_mismatch(m, t);
    branch(m, !other);
    let table = L::S_STOP[usize::from(other)];
    if !pick(m, t, table) {
        return slope_drive(m);
    }
    // The first of the two blocks ends in another `bra`.
    m.spend(if other { 10 } else { 0 });
    m.write_u16(t + L::VEL_X, 0);
    m.spend(40);
    set_handler(m, t, L::STOP_LOOP);
    stop_loop(m)
}

/// On a change of phase or at the end of the script, waits. Original:
/// `RocketVehicle_SpritesF_06bd8e+$1A`.
pub fn stop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 16);
    contact::touch_players(m, t);
    ground_physics(m, t);
    let off = off_phase(m, t);
    if off {
        m.spend(28);
        set_handler(m, t, L::IDLE);
    }
    let done = anim::step(m, t);
    when(m, t, done, L::IDLE);
    attack_tail(m, t)
}

/// Original: `RocketVehicle_Turn_06bde8`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    m.write_u8(t + L::STATE, L::ST_DRIVE);
    if no_phase(m, t) {
        return slope_drive(m);
    }
    m.spend(16);
    let other = facing_mismatch(m, t);
    branch(m, other);
    let table = L::S_TURN[usize::from(other)];
    if !pick(m, t, table) {
        return slope_drive(m);
    }
    // The first of the two blocks ends in another `bra`.
    m.spend(if !other { 10 } else { 0 });
    m.spend(28);
    set_handler(m, t, L::TURN_LOOP);
    turn_loop(m)
}

/// When the turn ends, moves. Original: `RocketVehicle_SpritesH_06be7a+$16`.
pub fn turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16 + 16);
    contact::touch_players(m, t);
    let blocked = ground_physics(m, t);
    if taken(m, blocked, 44) {
        toggle_want(m, t);
        set_handler(m, t, L::STOP);
    }
    let off = off_phase(m, t);
    if off {
        m.spend(28);
        set_handler(m, t, L::IDLE);
    }
    let done = anim::step(m, t);
    when(m, t, done, L::DRIVE);
    attack_tail(m, t)
}

/// Waits for a while. Original: `RocketVehicle_Idle_06bee0`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::STATE, L::ST_DRIVE);
    let n = soldier::by_difficulty(m, t, L::T_IDLE);
    m.write_u8(t + L::COUNT, n as u8);
    if no_phase(m, t) {
        return slope_drive(m);
    }
    m.spend(12);
    m.write_u16(t + L::VEL_X, 0);
    if !pick(m, t, L::S_IDLE) {
        return slope_drive(m);
    }
    m.spend(28);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// When the wait ends turns; with a player in range, alert. Original:
/// `RocketVehicle_SpritesI_06bf36+$16`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    ground_physics(m, t);
    if off_phase(m, t) && !pick(m, t, L::S_IDLE_LOOP) {
        return slope_drive(m);
    }
    m.spend(28 + 16 + 10);
    anim::step(m, t);
    let done = dec8(m, t + L::COUNT) <= 0;
    when(m, t, done, L::TURN);
    let near = bazooka::attack_timer_in_range_with(m, t, L::RANGE_TABLES);
    when(m, t, near, L::ALERT);
    hit_tail(m, t)
}

/// Alert: stays still and takes the nearest player as target. Original:
/// `RocketVehicle_Alert_06bfd0`.
pub fn alert(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    manual_icons::stop_motion(m, t);
    let p = pickup::nearest_player_x(m, t).unwrap_or(PLAYER_ENTITY[1]);
    m.write_u32(t + L::TARGET, p);
    m.write_u8(t + L::STATE, L::ST_ALERT);
    m.write_u8(t + L::COUNT, 0);
    m.write_u8(t + L::SIGNAL, 0);
    if no_phase(m, t) || !pick(m, t, L::S_ALERT) {
        return slope_drive(m);
    }
    m.spend(28);
    set_handler(m, t, L::ALERT_LOOP);
    alert_loop(m)
}

/// When the driver has aimed, burst. Original:
/// `RocketVehicle_SpritesK_06c02a+$16`.
pub fn alert_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 10);
    contact::touch_players(m, t);
    ground_physics(m, t);
    anim::step(m, t);
    let go = m.read_u8(t + L::SIGNAL) != 0;
    when(m, t, go, L::BURST);
    hit_tail(m, t)
}

/// Shots of the burst by difficulty. Original:
/// `RocketVehicle_BurstCount_06c062`.
pub fn burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    let n = soldier::by_difficulty(m, t, L::T_BURST);
    m.write_u8(t + L::COUNT, n as u8);
    aim(m)
}

/// Next shot of the burst or, if over, reload. Original:
/// `RocketVehicle_Attack_06c076`.
pub fn attack(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let empty = dec8(m, t + L::COUNT) <= 0;
    if branch(m, empty) {
        return reload(m);
    }
    aim(m)
}

/// Original: `RocketVehicle_Attack_06c076__L06c084`.
fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    m.write_u8(t + L::SIGNAL, 0);
    m.write_u8(t + L::STATE, L::ST_AIM);
    let v = soldier::by_difficulty(m, t, L::T_AIM);
    m.write_u16(t + L::TIMER, v);
    if !pick(m, t, L::S_AIM) {
        return slope_drive(m);
    }
    m.spend(28);
    set_handler(m, t, L::ATTACK_LOOP);
    attack_loop(m)
}

/// When the driver fires goes to state 5; when the time runs out, another shot.
/// Original: `RocketVehicle_SpritesL_06c0d2+$16`.
pub fn attack_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 28 + 10);
    contact::touch_players(m, t);
    ground_physics(m, t);
    anim::step(m, t);
    let fired = m.read_u8(t + L::SIGNAL) != 0;
    if taken(m, fired, 24) {
        m.write_u8(t + L::SIGNAL, 0);
        m.write_u8(t + L::STATE, L::ST_FIRED);
    }
    let done = dec16(m, t + L::TIMER) <= 0;
    when(m, t, done, L::ATTACK);
    hit_tail(m, t)
}

/// Reload (the driver brings the weapon back to horizontal). Original:
/// `RocketVehicle_SpritesL_06c0d2__L06c122`.
fn reload(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    let v = soldier::by_difficulty(m, t, L::T_TIMER).wrapping_add(L::RELOAD_EXTRA);
    m.write_u16(t + L::TIMER, v);
    m.write_u8(t + L::COUNT, 0);
    m.write_u8(t + L::SIGNAL, 0);
    if no_phase(m, t) {
        return slope_drive(m);
    }
    m.spend(12);
    m.write_u8(t + L::STATE, L::ST_RELOAD);
    if !pick(m, t, L::S_RELOAD) {
        return slope_drive(m);
    }
    m.spend(28);
    set_handler(m, t, L::RELOAD_LOOP);
    reload_loop(m)
}

/// When the reload ends, turns. Original: `RocketVehicle_SpritesM_06c182+$16`.
pub fn reload_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 10);
    contact::touch_players(m, t);
    ground_physics(m, t);
    anim::step(m, t);
    let go = m.read_u8(t + L::SIGNAL) != 0;
    when(m, t, go, L::TURN);
    hit_tail(m, t)
}

/// Hit (no code of the original enters here: see [`hit_tail`]). Original:
/// `RocketVehicle_Hurt_06c1ba`.
pub fn hurt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    clear8(m, t + L::FLAGS2, L::HIT);
    m.write_u16(t + L::VEL_X, 0);
    if no_phase(m, t) {
        return slope_drive(m);
    }
    m.spend(12);
    m.write_u8(t + L::STATE, L::ST_HURT);
    if !pick(m, t, L::S_HURT) {
        return slope_drive(m);
    }
    m.spend(28);
    set_handler(m, t, L::HURT_LOOP);
    hurt_loop(m)
}

/// Original: `RocketVehicle_SpritesN_06c206+$16`.
pub fn hurt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 16 + 16 + 10);
    contact::touch_players(m, t);
    ground_physics(m, t);
    let off = off_phase(m, t);
    if off {
        m.spend(28);
        set_handler(m, t, L::IDLE);
    }
    let done = anim::step(m, t);
    if taken(m, done, 44) {
        clear8(m, t + L::FLAGS2, L::HIT);
        set_handler(m, t, L::TURN);
    }
    let hit = fort::take_hit(m, t, Some(L::HIT_SOUNDS));
    if taken(m, hit, 52) {
        clear8(m, t + L::FLAGS2, L::HIT);
    }
    end_tail(m, t)
}

fn slope_boxes(m: &mut impl Memory, t: u32) {
    m.write_u8(t + L::STATE, L::ST_SLOPE);
    m.write_u32(t + L::HITBOX, L::SLOPE_HITBOX);
    m.write_u32(t + L::CONTACT_BOX, L::SLOPE_CONTACT);
    let other = alt(m, t);
    taken(m, other != 0, 4);
    let a = L::SLOPE_ATTACKS[other];
    m.write_u32(t + L::ATTACKS, a);
}

/// Has it reached, on a slope, the left edge or (`right`) the right one while
/// wanting to go towards it?
fn slope_edge(m: &mut impl Memory, t: u32, right: bool) -> bool {
    let x = m.read_u16(t + L::X) as i16;
    let edge = if right { x >= L::SLOPE_EDGES.1 } else { x <= L::SLOPE_EDGES.0 };
    if right {
        m.spend(16);
    }
    turns_at(m, t, edge, right, if right { 44 } else { 54 })
}

/// On a slope, advances until back in phase; on being blocked, bumping or
/// reaching an edge, waits. Original: `RocketVehicle_Die_06c272`.
pub fn slope_drive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 72 + 80);
    set_vx(m, t);
    slope_boxes(m, t);
    anim::start(m, t, L::S_SLOPE);
    set_handler(m, t, L::SLOPE_DRIVE_LOOP);
    slope_drive_loop(m)
}

/// Original: `RocketVehicle_Die_06c272+$54`.
pub fn slope_drive_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 32 + 28 + 42);
    contact::touch_players(m, t);
    ground_physics(m, t);
    let on = phase(m, t).is_some();
    when(m, t, on, L::DRIVE);
    anim::step(m, t);
    let hit = fort::take_hit(m, t, None);
    if taken(m, hit, 16) {
        clear8(m, t + L::FLAGS2, L::HIT);
    }
    dec16(m, t + L::TIMER);
    let mut blocked = link_blocked(m, t);
    if !taken(m, blocked, 54) {
        m.spend(16);
        blocked = bazooka::wall_ahead(m, t);
        taken(m, blocked, 54);
    }
    if !blocked {
        m.spend(16);
    }
    if blocked {
        toggle_want(m, t);
        set_handler(m, t, L::SLOPE_WAIT);
    } else if slope_edge(m, t, false) {
        set8(m, t + L::WANT_FACING, 1);
        set_handler(m, t, L::SLOPE_WAIT);
    } else if slope_edge(m, t, true) {
        clear8(m, t + L::WANT_FACING, 1);
        set_handler(m, t, L::SLOPE_WAIT);
    }
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    end_tail(m, t)
}

/// On a slope, stopped for half the wait; then advances again. Original:
/// `RocketVehicle_Wreck_06c37c`.
pub fn slope_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76 + 136);
    manual_icons::stop_motion(m, t);
    slope_boxes(m, t);
    let n = soldier::by_difficulty(m, t, L::T_IDLE) as u8 >> 1;
    m.write_u8(t + L::COUNT, n);
    anim::start(m, t, L::S_SLOPE);
    set_handler(m, t, L::SLOPE_WAIT_LOOP);
    slope_wait_loop(m)
}

/// Original: `RocketVehicle_Wreck_06c37c+$58`.
pub fn slope_wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 32 + 24 + 10);
    contact::touch_players(m, t);
    ground_physics(m, t);
    let on = phase(m, t).is_some();
    when(m, t, on, L::IDLE);
    anim::step(m, t);
    let hit = fort::take_hit(m, t, None);
    if taken(m, hit, 16) {
        clear8(m, t + L::FLAGS2, L::HIT);
    }
    dec16(m, t + L::TIMER);
    let done = dec8(m, t + L::COUNT) <= 0;
    when(m, t, done, L::SLOPE_DRIVE);
    end_tail(m, t)
}

/// Destroyed: script of its phase (out of phase, the last one). Original:
/// `RocketVehicle_Corpse_06c468`.
pub fn corpse(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(102 + 28);
    clear8(m, t + L::FLAGS_12, L::BIT_12_1);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u8(t + L::STATE, L::ST_DEAD);
    let p = phase(m, t).unwrap_or(3);
    start_from(m, t, L::S_DEAD, p);
    set_handler(m, t, L::CORPSE_LOOP);
    corpse_loop(m)
}

/// When the script ends or out of view drops the wheels. Original:
/// `RocketVehicle_Corpse_06c468+$3A`.
pub fn corpse_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16 + 16);
    ground_physics(m, t);
    let done = anim::step(m, t);
    when(m, t, done, L::DETACH);
    let out = off_world_or_left(m, t);
    when(m, t, out, L::DETACH);
    Flow::Return
}

/// Removes the wheels, is left without a box and disappears after a while.
/// Original: `RocketVehicle_DetachLinks_06c4c6`.
pub fn detach(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24 * 3 + 84);
    for l in L::LINKS {
        let c = m.read_u32(t + l);
        if taken(m, c != L::NO_LINK, 16) {
            set_handler(m, c, L::FREE);
        }
    }
    m.write_u16(t + L::TIMER, L::DETACH_TIME);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    clear8(m, t + L::FLAGS_12, L::BIT_12_1);
    m.write_u8(t + L::STATE, L::ST_DEAD);
    set_handler(m, t, L::DETACH_LOOP);
    detach_loop(m)
}

/// Original: `RocketVehicle_DetachLinks_06c4c6+$62`.
pub fn detach_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 16);
    let done = dec16(m, t + L::TIMER) <= 0;
    when(m, t, done, L::VANISH);
    Flow::Return
}

/// Goes with all its children. Original: `$06C53E` (and `$06C554`).
pub fn vanish(m: &mut impl Machine) -> Flow {
    score::free(m)
}

// --- Conductor (`$06C562`…`$06CDBA`, `$06D29C`…`$06D4C2`) ---------------

/// Targets of the driver's weapon, flash and rocket.
pub const KIT: Kit = Kit {
    fly_loop: L::FLY_LOOP,
    fall_loop: L::FALL_LOOP,
    explode: L::EXPLODE,
    finish: L::FINISH,
    free: L::FREE,
    off_world: (L::MARGINS, L::LEFT_LIMIT),
    flash_offset: L::OFFSET,
    rocket_script: L::ROCKET_SCRIPT,
    steep: L::STEEP,
    rocket_loop: L::ROCKET_LOOP,
    rocket_steep_loop: L::ROCKET_STEEP_LOOP,
    rocket_hit: L::ROCKET_HIT,
    rocket_margins: L::ROCKET_MARGINS,
};

fn copy_wheel(m: &mut impl Memory, t: u32) {
    let o = owner(m, t);
    let w = m.read_u16(o + L::WHEEL);
    m.write_u16(t + L::WHEEL, w);
}

/// Like [`pick`], without boxes: `false` → [`rider_tilt`].
fn rider_pick(m: &mut impl Memory, t: u32, table: u32) -> bool {
    // The caller counts the `jsr` to the phase.
    let p = phase(m, t);
    branch(m, p.is_none());
    let Some(p) = p else { return false };
    m.spend(58 + 10);
    m.write_u8(t + L::PHASE, p);
    start_from(m, t, table, p);
    true
}

/// Placed on the vehicle with its offset, copying its wheel speed. Original:
/// `RocketVehicle_RiderFollowParent_06d29c`.
pub fn follow_parent(m: &mut impl Machine, t: u32) {
    m.spend(84 + 60 + 32 + 16);
    let p = prisoner::follow_parent(m, t);
    let w = m.read_u16(p + L::WHEEL);
    m.write_u16(t + L::WHEEL, w);
    let dx = m.read_u8(p + L::OFFSET[0]) as i8 as u16;
    let mirror = mirrored(m, t);
    taken(m, mirror, 4);
    let dx = if mirror { dx.wrapping_neg() } else { dx };
    add16(m, t + L::X, dx);
    let dy = m.read_u8(p + L::OFFSET[1]) as i8 as u16;
    add16(m, t + L::Y, dy);
    let a = m.read_u16(t + L::AIM) & 0xF;
    let mut dim = branch(m, a == 0);
    if !dim {
        m.spend(8);
        dim = !branch(m, a < 8);
    }
    if dim {
        m.spend(12);
        add16(m, t + L::ATTR, 0xFFFF);
    }
    let struck = m.read_u8(p + L::FLAGS_5A) & 0x80 != 0;
    if taken(m, struck, 16) {
        set8(m, t + L::FLAGS_5A, 1);
    }
}

/// Moves the angle one step towards the target (tables by phase and by whether
/// the target is below; very close in height it only levels in phase 1); `true`
/// if it was already there. Original: `RocketVehicle_AimStep_06d340` y
/// `RocketVehicle_AimClampNear_06d3e8`.
pub fn aim_step(m: &mut impl Memory, t: u32) -> bool {
    m.spend(52 + 44 + 60 + 8 + 52 + 36);
    let o = m.read_u32(t + L::TARGET);
    let mirror = mirrored(m, t);
    taken(m, mirror, 20);
    let tables = L::AIM_TABLES[usize::from(mirror)];
    let mut k = u32::from(m.read_u8(t + L::PHASE) & 3);
    let above = (m.read_u16(o + L::Y) as i16) <= (m.read_u16(t + L::Y) as i16);
    if taken(m, above, 4) {
        k += 4;
    }
    let table = m.read_u32(tables + k * 4);
    let dx = m.read_u16(o + L::X).wrapping_sub(m.read_u16(t + L::X)) as i16;
    taken(m, dx <= -L::AIM_DX_MAX, 4);
    taken(m, dx >= L::AIM_DX_MAX, 4);
    let dx = dx.clamp(-L::AIM_DX_MAX, L::AIM_DX_MAX);
    let i = (dx as u16).wrapping_add(0x100) >> 4;
    let mut a = m.read_u8(table + u32::from(i));
    if taken(m, mirror, 34) {
        a = m.read_u8(L::AIM_MIRROR + u32::from(a));
    }
    // `$06D3E8`.
    m.spend(16);
    let clamp = m.read_u8(t + L::PHASE) == L::CLAMP_PHASE;
    if taken(m, clamp, 0) {
        a = bazooka_weapon::clamp_near(m, t, o, a);
    } else {
        m.spend(36);
    }
    let want = u16::from(a) & 0xF;
    let cur = m.read_u16(t + L::AIM);
    if branch(m, want == cur) {
        m.spend(36);
        return true;
    }
    m.spend(24 + 48);
    let down = (want.wrapping_sub(cur) as i16) <= 0;
    let d = if !taken(m, down, 4) { 1 } else { 0xFFFF };
    m.write_u16(t + L::AIM, cur.wrapping_add(d));
    false
}

/// Fires: sound, flash at the muzzle (by phase and angle) and rocket. Original:
/// `RocketVehicle_FireRocket_06d4c2`.
pub fn fire_rocket(m: &mut impl Memory, t: u32) {
    m.spend(48 + 214 + 240);
    sound::play(m, L::SND_FIRE);
    let aim = m.read_u16(t + L::AIM);
    let mut a = aim;
    let mirror = mirrored(m, t);
    if taken(m, mirror, 34) {
        // `move.b` on `d0`: the high byte stays that of the angle.
        let b = m.read_u8(L::AIM_MIRROR + u32::from(aim));
        a = (aim & 0xFF00) | u16::from(b);
    }
    m.write_u16(t + L::AIM_SAVE, a & 0xF);
    let ph = m.read_u8(t + L::PHASE);
    let f = tasks::spawn(m, L::FLASH, t);
    anim::copy_sprite_pos(m, t, f);
    let muzzle = m.read_u32(L::MUZZLE + u32::from(ph & 3) * 4);
    m.write_u16(f + L::AIM, aim);
    let e = muzzle + u32::from(aim) * 4;
    let mut dx = m.read_u16(e);
    let dy = m.read_u16(e + 2);
    if taken(m, mirror, 4) {
        dx = dx.wrapping_neg();
    }
    m.write_u8(f + L::OFFSET[0], dx as u8);
    m.write_u8(f + L::OFFSET[1], dy as u8);
    m.write_u8(f + L::PHASE, ph);
    let r = tasks::spawn(m, L::ROCKET, t);
    anim::copy_sprite_pos(m, t, r);
    let s = m.read_u16(t + L::AIM_SAVE);
    m.write_u16(r + L::AIM, s);
    add16(m, r + L::X, dx);
    add16(m, r + L::Y, dy);
    let k = m.read_u8(t + L::PARAM_RANGE);
    m.write_u8(r + L::PARAM_RANGE, k);
    let ph = m.read_u8(t + L::PHASE);
    m.write_u8(r + L::PHASE, ph);
}

/// Head of the driver's loops: if the vehicle changes state jumps to its
/// sub-state (`RIDER_JUMP`), unless it was destroyed: then flies off.
fn head(m: &mut impl Machine, t: u32) -> Option<Flow> {
    m.spend(40);
    let o = owner(m, t);
    let s = m.read_u8(o + L::STATE);
    let same = s == m.read_u8(t + L::STATE);
    if !branch(m, same) {
        m.spend(16);
        let dead = m.read_u8(t + L::STATE) == L::ST_DEAD;
        if branch(m, dead) {
            return Some(weapon_fly_off(m));
        }
        // With `bcs` taken (valid `s`).
        m.spend(20 + 10 + 64);
        m.write_u8(t + L::STATE, s);
        // With `s >= ST_COUNT` the original runs `trap #15` (does not happen).
        let h = m.read_u32(L::RIDER_JUMP + u32::from(s & 0xF) * 4);
        return Some(Flow::Goto(h));
    }
    // Head of the body: `move.b`, following the vehicle and the first call.
    m.spend(44);
    None
}

/// If the vehicle was hit this frame, shaking script. Original:
/// `RocketVehicle_RiderCorpse_06cd62`.
fn shaken_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(28);
    let o = owner(m, t);
    let hurt = m.read_u8(o + L::HURT) != 0;
    if !taken(m, hurt, 52) {
        m.spend(16);
        return Flow::Return;
    }
    copy_wheel(m, t);
    if !rider_pick(m, t, L::RS_SHAKEN) {
        return rider_tilt(m);
    }
    m.spend(16);
    Flow::Return
}

/// Follows the vehicle; on a change of phase, script `change`; at the end of
/// the script, `done`; and the shaking.
fn follow_frame(m: &mut impl Machine, t: u32, change: u32, done: u32) -> Flow {
    follow_parent(m, t);
    let p = phase(m, t);
    branch(m, p.is_none());
    let Some(p) = p else { return rider_tilt(m) };
    m.spend(12);
    let changed = p != m.read_u8(t + L::PHASE);
    if taken(m, changed, 64) {
        m.write_u8(t + L::PHASE, p);
        copy_wheel(m, t);
        if !rider_pick(m, t, change) {
            return rider_tilt(m);
        }
    }
    m.spend(16);
    let ended = anim::step(m, t);
    if taken(m, ended, 52) {
        copy_wheel(m, t);
        if !rider_pick(m, t, done) {
            return rider_tilt(m);
        }
    }
    m.spend(10);
    shaken_tail(m, t)
}

/// Driver setup. Original: `RocketVehicle_Rider_06c562`.
pub fn rider(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    alloc_gfx(m, t);
    let r = m.read_u8(t + L::PARAM_RANGE) & 3;
    m.write_u8(t + L::PARAM_RANGE, r);
    m.write_u8(t + L::STATE, L::ST_DRIVE);
    rider_wait(m)
}

/// State 0: horizontal weapon. Original: `RocketVehicle_Rider_06c562__L06c572`.
pub fn rider_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u16(t + L::AIM, L::AIM_LEVEL);
    copy_wheel(m, t);
    if !rider_pick(m, t, L::RS_WAIT[0]) {
        return rider_tilt(m);
    }
    m.spend(28);
    set_handler(m, t, L::RIDER_WAIT_LOOP);
    rider_wait_loop(m)
}

/// Original: `RocketVehicle_RiderSpritesA_06c5b2+$16`.
pub fn rider_wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if let Some(f) = head(m, t) {
        return f;
    }
    follow_frame(m, t, L::RS_WAIT[1], L::RS_WAIT[2])
}

/// State 1 (and wheel out of phase): slope pose until back in phase. Original:
/// `RocketVehicle_RiderSpritesC_06c6b6__L06c6ca`.
pub fn rider_tilt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::AIM, L::AIM_LEVEL);
    anim::start(m, t, L::RS_TILT);
    set_handler(m, t, L::RIDER_TILT_LOOP);
    rider_tilt_loop(m)
}

/// Original: `RocketVehicle_RiderSpritesC_06c6b6+$2C`.
pub fn rider_tilt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if let Some(f) = head(m, t) {
        return f;
    }
    follow_parent(m, t);
    let on = phase(m, t).is_some();
    if branch(m, on) {
        return rider_wait(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// State 2: aims at the vehicle's target; every 4 frames measures the range and
/// takes a step (tells the vehicle on arrival). Original:
/// `RocketVehicle_RiderIdle_06c73e`.
pub fn rider_aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    m.write_u8(t + L::COUNT, 0);
    let o = owner(m, t);
    let g = m.read_u32(o + L::TARGET);
    m.write_u32(t + L::TARGET, g);
    copy_wheel(m, t);
    if !rider_pick(m, t, L::RS_AIM[0]) {
        return rider_tilt(m);
    }
    m.spend(28);
    set_handler(m, t, L::RIDER_AIM_LOOP);
    rider_aim_loop(m)
}

fn every4(m: &mut impl Memory, t: u32) -> bool {
    let c = m.read_u8(t + L::COUNT).wrapping_add(1) & 3;
    m.write_u8(t + L::COUNT, c);
    // The caller's `bne`.
    !branch(m, c != 0)
}

/// Original: `RocketVehicle_RiderSpritesD_06c786+$16`.
pub fn rider_aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    if every4(m, t) {
        m.spend(60);
        bazooka_weapon::range_class(m, t);
        let o = owner(m, t);
        m.write_u8(o + L::SIGNAL, 0);
        let there = aim_step(m, t);
        if taken(m, there, 28) {
            m.write_u8(o + L::SIGNAL, 1);
        }
    }
    if let Some(f) = head(m, t) {
        return f;
    }
    follow_frame(m, t, L::RS_AIM[1], L::RS_AIM[2])
}

/// State 3: fires with the pose of its angle; reports at the end. Original:
/// `RocketVehicle_RiderAim_06c8ca`.
pub fn rider_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    copy_wheel(m, t);
    let p = phase(m, t);
    branch(m, p.is_none());
    let Some(p) = p else { return rider_tilt(m) };
    m.write_u8(t + L::PHASE, p);
    let table = m.read_u32(L::RS_FIRE + u32::from(p & 3) * 4);
    let a = u32::from(m.read_u16(t + L::AIM) & 0xF);
    let s = m.read_u32(table + a * 4);
    m.spend(122);
    if taken(m, s != L::NO_SCRIPT, 16) {
        anim::start(m, t, s);
    }
    fire_rocket(m, t);
    m.spend(44);
    set_handler(m, t, L::RIDER_FIRE_LOOP);
    rider_fire_loop(m)
}

/// Original: `RocketVehicle_RiderAim_06c8ca+$4E`.
pub fn rider_fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if let Some(f) = head(m, t) {
        return f;
    }
    follow_parent(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 28) {
        let o = owner(m, t);
        m.write_u8(o + L::SIGNAL, 1);
    }
    m.spend(16);
    Flow::Return
}

/// State 4: brings the weapon back to horizontal (one step every 4 frames) and
/// reports on arrival. Original: `RocketVehicle_RiderFire_06c97a`.
pub fn rider_reload(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(t + L::COUNT, 0);
    copy_wheel(m, t);
    if !rider_pick(m, t, L::RS_RELOAD[0]) {
        return rider_tilt(m);
    }
    m.spend(28);
    set_handler(m, t, L::RIDER_RELOAD_LOOP);
    rider_reload_loop(m)
}

/// Original: `RocketVehicle_RiderSpritesG_06c9b8+$16`.
pub fn rider_reload_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    if every4(m, t) {
        let a = m.read_u16(t + L::AIM) as i16;
        let level = L::AIM_LEVEL as i16;
        m.spend(20);
        if branch(m, a == level) {
            m.spend(28);
            let o = owner(m, t);
            m.write_u8(o + L::SIGNAL, 1);
        } else {
            taken(m, a >= level, 4);
            m.spend(22);
            add16(m, t + L::AIM, if a < level { 1 } else { 0xFFFF });
        }
    }
    if let Some(f) = head(m, t) {
        return f;
    }
    follow_frame(m, t, L::RS_RELOAD[1], L::RS_RELOAD[2])
}

/// State 5: after the shot. Original: `RocketVehicle_RiderHurt_06cb06`.
pub fn rider_recoil(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(t + L::COUNT, 0);
    copy_wheel(m, t);
    if !rider_pick(m, t, L::RS_RECOIL[0]) {
        return rider_tilt(m);
    }
    m.spend(28);
    set_handler(m, t, L::RIDER_RECOIL_LOOP);
    rider_recoil_loop(m)
}

/// Original: `RocketVehicle_RiderSpritesJ_06cb44+$16`.
pub fn rider_recoil_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if let Some(f) = head(m, t) {
        return f;
    }
    follow_frame(m, t, L::RS_RECOIL[1], L::RS_RECOIL[2])
}

/// State 6: hit on the vehicle (one level in front, without end of script).
/// Original: `RocketVehicle_RiderDie_06cc5c`.
pub fn rider_hurt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    copy_wheel(m, t);
    if !rider_pick(m, t, L::RS_HURT[0]) {
        return rider_tilt(m);
    }
    m.spend(28);
    set_handler(m, t, L::RIDER_HURT_LOOP);
    rider_hurt_loop(m)
}

/// Original: `RocketVehicle_RiderSpritesM_06cc96+$16`.
pub fn rider_hurt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if let Some(f) = head(m, t) {
        return f;
    }
    follow_parent(m, t);
    let p = phase(m, t);
    branch(m, p.is_none());
    let Some(p) = p else { return rider_tilt(m) };
    m.spend(12);
    let changed = p != m.read_u8(t + L::PHASE);
    if taken(m, changed, 64) {
        m.write_u8(t + L::PHASE, p);
        copy_wheel(m, t);
        if !rider_pick(m, t, L::RS_HURT[1]) {
            return rider_tilt(m);
        }
    }
    m.spend(44);
    add16(m, t + L::ATTR, 0xFFFF);
    anim::step(m, t);
    Flow::Return
}

// --- Weapon on dying, flash and rocket (`$06CDBA`…`$06D05C`) -------------

/// Original: `RocketVehicle_WeaponFlyOff_06cdba`.
pub fn weapon_fly_off(m: &mut impl Machine) -> Flow {
    bazooka_weapon::fly_off_with(m, &KIT)
}

/// Original: `RocketVehicle_WeaponFlyOff_06cdba+$3C`.
pub fn weapon_fly_loop(m: &mut impl Machine) -> Flow {
    bazooka_weapon::fly_loop_with(m, &KIT)
}

/// Original: `RocketVehicle_WeaponFall_06ce48`.
pub fn weapon_fall(m: &mut impl Machine) -> Flow {
    bazooka_weapon::fall_with(m, &KIT)
}

/// Original: `RocketVehicle_WeaponFall_06ce48+$06`.
pub fn weapon_fall_loop(m: &mut impl Machine) -> Flow {
    bazooka_weapon::fall_loop_with(m, &KIT)
}

/// Flash (the code by phase after the first `bra` is never reached). Original:
/// `RocketVehicle_MuzzleFlash_06ce8a`.
pub fn flash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    let level = m.read_u8(t + L::PHASE) == 1;
    taken(m, level, 30);
    bazooka_weapon::flash_with(m, &KIT)
}

/// Rocket: speeds by phase (mirrored if facing left), range and angle.
/// Original: `RocketVehicle_Rocket_06cf06`.
pub fn rocket(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    let mirror = mirrored(m, t);
    taken(m, mirror, 20);
    let table = L::ROCKET_VEL[usize::from(mirror)];
    let k = u32::from(m.read_u8(t + L::PHASE) & 3);
    let vel = m.read_u32(table + k * 4);
    bazooka_weapon::rocket_with(m, &KIT, vel)
}

/// Original: `RocketVehicle_Rocket_06cf06+$CC`.
pub fn rocket_steep_loop(m: &mut impl Machine) -> Flow {
    bazooka_weapon::rocket_steep_loop_with(m, &KIT)
}

/// Original: `RocketVehicle_Rocket_06cf06+$E6`.
pub fn rocket_loop(m: &mut impl Machine) -> Flow {
    bazooka_weapon::rocket_loop_with(m, &KIT)
}
