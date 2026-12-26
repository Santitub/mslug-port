//! Bazooka soldier (templates 87/88): waits, walks from one edge of the screen
//! to the other (or to his target), turns and, when a player enters his range
//! (which depends on the height difference), goes on alert, aims, fires and
//! reloads. The one that aims and fires is his weapon, a child task that reads
//! `STATE` and answers with `SIGNAL`. When killed he lies there for a while and
//! disappears with his children.
//!
//! Original: `Bazooka_Tmpl57_06a07e` … `Bazooka_Corpse_06a41c` and the helpers
//! `Bazooka_OffWorldOrLeft_06b1e2` … `Bazooka_PlayCry_06b94c`
//! (`asm/enemies/soldiers/bazooka_rocketvehicle_walker_06a000.s`). The weapon
//! is in [`super::bazooka_weapon`].

use super::{anim, collision, contact, fort, hits, items, manual_icons, motion, pickup, platforms, slug, soldier, sound, spawner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{bazooka as L, task as T, PLAYER_ENTITY};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn toggle_want(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::WANT_FACING);
    m.write_u8(t + L::WANT_FACING, f ^ 1);
}

fn wants_right(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::WANT_FACING) & 1 != 0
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

/// Nearest player in X (player 2 if there is none: what `a0` ends up with).
/// Original: `$05E0D4`.
pub fn nearest_player(m: &mut impl Memory, t: u32) -> u32 {
    pickup::nearest_player_x(m, t).unwrap_or(PLAYER_ENTITY[1])
}

// --- Auxiliares (`$06B1E2`…`$06B974`) -----------------------------------

/// Out of view or too far left? Original: `Bazooka_OffWorldOrLeft_06b1e2` (C =
/// yes).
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

/// Moves with the scene and, if airborne, falls (no vertical speed on landing).
/// Original: `Bazooka_ScrollGround_06b20e`.
pub fn scroll_ground(m: &mut impl Machine, t: u32) {
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    let air = collision::probe_floor_here(m);
    if taken(m, air, 16) {
        land_if_down(m, t, 24);
    }
}

/// Falls and, if it has landed, loses its vertical speed (`cost`).
fn land_if_down(m: &mut impl Machine, t: u32, cost: u32) {
    let down = collision::fall(m, t);
    if taken(m, down, cost) {
        m.write_u16(t + L::VEL_Y, 0);
        m.write_u16(t + L::ACC_Y, 0);
    }
}

/// Pushes the players, moves with the scene and walks on the ground (returns
/// whether it is blocked) or falls. Original:
/// `Bazooka_DispatchScrollGround_06b242` (C = bloqueado).
pub fn ground_step(m: &mut impl Machine, t: u32) -> bool {
    m.spend(48 + 16);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let ground = !collision::probe_floor_here(m);
    if branch(m, ground) {
        m.spend(16);
        return motion::walk_c(m, t);
    }
    m.spend(16);
    land_if_down(m, t, 54);
    false
}

/// [`ground_step`] unless frozen (bit 6 of `FLAGS2`). Original:
/// `Bazooka_ScrollGroundIfBit6_06b232`.
pub fn ground_step_unless_frozen(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16);
    let free = m.read_u8(t + L::FLAGS2) & L::FROZEN == 0;
    if branch(m, free) {
        return ground_step(m, t);
    }
    m.spend(36);
    false
}

/// Is there a wall in the walking direction? Original:
/// `Bazooka_WallAhead_06b336`.
pub fn wall_ahead(m: &mut impl Memory, t: u32) -> bool {
    let vx = m.read_u16(t + L::VEL_X) as i16;
    let walls = m.read_u8(t + L::WALLS);
    m.spend(16 + 36);
    if branch(m, vx == 0) {
        return false;
    }
    let right = branch(m, vx > 0);
    m.spend(16);
    let wall = walls & if right { L::WALL_RIGHT } else { L::WALL_LEFT } != 0;
    if !branch(m, wall) && !right {
        m.spend(10);
    }
    wall
}

/// If he follows a target and has passed it, he wants to turn. Original:
/// `Bazooka_TargetBehind_06b2dc` (C = turns).
pub fn target_behind(m: &mut impl Memory, t: u32) -> bool {
    m.spend(12 + 36);
    let still = m.read_u8(t + L::TRACK_TARGET) == 0;
    if branch(m, still) {
        return false;
    }
    let tgt = m.read_u32(t + L::TARGET);
    m.spend(24);
    if branch(m, tgt == L::NO_TARGET) {
        return false;
    }
    let tx = m.read_u16(tgt + L::X);
    let x = m.read_u16(t + L::X) as i16;
    m.spend(32 + 16);
    let right = wants_right(m, t);
    let behind = if branch(m, right) {
        (tx.wrapping_sub(L::BEHIND_DX) as i16) <= x
    } else {
        (tx.wrapping_add(L::BEHIND_DX) as i16) >= x
    };
    if taken(m, behind, 26) {
        toggle_want(m, t);
    }
    behind
}

/// Decides whether to turn: wall ahead, screen edges or target behind.
/// Original: `Bazooka_FaceTarget_06b27a` (C = turns).
pub fn face_target(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 36);
    let wall = wall_ahead(m, t);
    if taken(m, wall, 26) {
        toggle_want(m, t);
        return true;
    }
    let x = m.read_u16(t + L::X) as i16;
    let f = m.read_u8(t + L::WANT_FACING);
    let right = f & 1 != 0;
    m.spend(16);
    if taken(m, x <= L::EDGE_LEFT, 16) && taken(m, !right, 26) {
        m.write_u8(t + L::WANT_FACING, f | 1);
        return true;
    }
    m.spend(16);
    if taken(m, x >= L::EDGE_RIGHT, 16) && taken(m, right, 26) {
        m.write_u8(t + L::WANT_FACING, f & !1);
        return true;
    }
    m.spend(16);
    let behind = target_behind(m, t);
    branch(m, behind)
}

/// Facing other than the wanted one? Original: `Bazooka_FacingMismatch_06b368`.
pub fn facing_mismatch(m: &mut impl Memory, t: u32) -> bool {
    m.spend(44 + 36);
    let other = (m.read_u8(t + L::WANT_FACING) & 1) != (m.read_u8(t + L::FACING) & 1);
    branch(m, other)
}

/// Counts the timer and, when it runs out, tells whether the nearest player is
/// in range: the horizontal range comes from his variant's table, by height
/// difference. Original: `Bazooka_AttackTimerInRange_06b47e` (C = a tiro).
pub fn attack_timer_in_range(m: &mut impl Memory, t: u32) -> bool {
    attack_timer_in_range_with(m, t, L::RANGE_TABLES)
}

/// [`attack_timer_in_range`] with other range tables (those of the rocket
/// vehicle, `RocketVehicle_AttackTimerInRange_06d228`).
pub fn attack_timer_in_range_with(m: &mut impl Memory, t: u32, tables: u32) -> bool {
    m.spend(28 + 36);
    let wait = dec16(m, t + L::TIMER) > 0;
    if branch(m, wait) {
        return false;
    }
    m.spend(48 + 8 + 142);
    let p = nearest_player(m, t);
    let mut dy = m.read_u16(p + L::Y).wrapping_sub(m.read_u16(t + L::Y));
    if taken(m, (dy as i16) <= 0, 4) {
        dy = dy.wrapping_neg();
    }
    if taken(m, (dy as i16) > L::RANGE_DY_MAX, 4) {
        dy = L::RANGE_DY_MAX as u16;
    }
    let k = u32::from(m.read_u8(t + L::PARAM_RANGE) & 3);
    let table = m.read_u32(tables + k * 4);
    let r = m.read_u8(table + u32::from(dy >> 5)) as i16;
    let dx = m.read_u16(p + L::X).wrapping_sub(m.read_u16(t + L::X)) as i16;
    if branch(m, dx < -r) {
        return false;
    }
    m.spend(4);
    !branch(m, dx > r)
}

/// Graphics of his variant and the `+$1C` timer. Original:
/// `Bazooka_PlayCry_06b94c` (misnamed in the decompilation: it plays nothing).
pub fn alloc_gfx(m: &mut impl Memory, t: u32) {
    alloc_gfx_with(m, t, L::GFX_VARIANT, L::GFX_TABLE);
}

/// [`alloc_gfx`] with the variant in `variant` and table `table` (those of the
/// rocket vehicle, `RocketVehicle_PlayCry_06d574`).
pub fn alloc_gfx_with(m: &mut impl Memory, t: u32, variant: u32, table: u32) {
    m.spend(122);
    let k = u32::from(m.read_u8(t + variant) & 3);
    let g = m.read_u16(table + k * 2);
    anim::alloc_entry(m, t, g);
    m.write_u16(t + L::TIMER_1C, L::TIMER_1C_INIT);
    slug::add_timer(m, t);
}

/// Stands on the ground and takes orientation and variant from his parameters,
/// then graphics, boxes and the child weapon (which inherits the parameters).
/// Original: `Bazooka_SpawnWeaponGround_06b78a`.
pub fn spawn_weapon(m: &mut impl Machine, t: u32) {
    m.spend(392);
    collision::snap_to_ground(m, t);
    let side = m.read_u8(t + L::PARAM_SIDE) & 1;
    m.write_u8(t + L::FACING, side);
    m.write_u8(t + L::WANT_FACING, side);
    let g = m.read_u8(t + L::PARAM_GFX);
    m.write_u8(t + L::GFX_VARIANT, g);
    alloc_gfx(m, t);
    anim::set_attr(m, t, L::ATTR_INIT);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_MASK) | L::ATTR_BITS);
    m.write_u32(t + L::CONTACT_BOX, L::CONTACT);
    m.write_u32(t + L::HITBOX, L::HITBOXES);
    let c = tasks::spawn(m, L::WEAPON, t);
    anim::copy_sprite_pos(m, t, c);
    m.write_u8(c + L::TRACK_TARGET, 0);
    for (from, to) in [
        (L::PARAM_9F, L::PARAM_9F),
        (L::PARAM_RANGE, L::PARAM_RANGE),
        (L::PARAM_GFX, L::GFX_VARIANT),
        (L::PARAM_9C, L::PARAM_9C),
        (L::PARAM_9D, L::PARAM_9D),
        (L::TRACK_TARGET, L::TRACK_TARGET),
    ] {
        let v = m.read_u8(t + from);
        m.write_u8(c + to, v);
    }
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::HAS_WEAPON);
}

// --- Estados (`$06A07E`…`$06A474`) --------------------------------------

/// Setup with attack list `k` of his template: weapon, speed, timer and health
/// by difficulty, then waits. Original: `Bazooka_Tmpl57_06a07e` (and `+$0C`).
pub fn start(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(200 + if k == 0 { 26 } else { 16 });
    m.write_u32(t + L::ATTACKS, L::ATTACK_LISTS[k]);
    slug::clear_flags13(m, t);
    m.write_u8(t + L::PARAM_9D, 0);
    m.write_u8(t + L::TRACK_TARGET, 0);
    spawn_weapon(m, t);
    for (table, field) in [(L::T_SPEED, L::SPEED), (L::T_TIMER, L::TIMER), (L::T_HP, L::HP)] {
        let v = soldier::by_difficulty(m, t, table);
        m.write_u16(t + field, v);
    }
    idle(m)
}

/// Common end of every state: hits (with their sound; `HURT` for the weapon),
/// death and, out of view, corpse. Original: `Bazooka_Attack_06a2d0__L06a390`.
fn tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(28 + 16 + 16 + 16);
    m.write_u8(t + L::HURT, 0);
    let hit = fort::take_hit(m, t, Some(L::HIT_SOUNDS));
    if taken(m, hit, 64) {
        let f = m.read_u8(t + L::FLAGS2);
        m.write_u8(t + L::FLAGS2, f & !L::HIT);
        m.write_u8(t + L::HURT, 1);
    }
    let go = fort::dead(m, t);
    when(m, t, go, L::DIE);
    let go = off_world_or_left(m, t);
    when(m, t, go, L::CORPSE);
    Flow::Return
}

/// Attacks his list and goes on to the common end.
fn attack_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(42);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    tail(m, t)
}

/// Original: `Bazooka_Idle_06a0d4`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    m.write_u8(t + L::STATE, L::ST_IDLE);
    let n = soldier::by_difficulty(m, t, L::T_IDLE);
    m.write_u8(t + L::COUNT, n as u8);
    m.write_u16(t + L::VEL_X, 0);
    anim::start(m, t, L::S_STAND);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Turns when the wait ends; with a player in range, goes on alert. Original:
/// `Bazooka_Idle_06a0d4+$2C`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44 + 16 + 10);
    ground_step_unless_frozen(m, t);
    anim::step(m, t);
    let go = dec8(m, t + L::COUNT) <= 0;
    when(m, t, go, L::TURN);
    let go = attack_timer_in_range(m, t);
    when(m, t, go, L::ALERT);
    tail(m, t)
}

fn pick(m: &mut impl Memory, t: u32, scripts: [u32; 2]) {
    let other = facing_mismatch(m, t);
    m.spend(if other { 10 + 36 } else { 8 + 46 });
    let s = scripts[usize::from(other)];
    anim::start(m, t, s);
}

/// Walks to where it wants to face. Original: `Bazooka_Walk_06a12a`.
pub fn walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40 + 28 + 28);
    m.write_u8(t + L::STATE, L::ST_IDLE);
    let v = m.read_u16(t + L::SPEED);
    let left = !wants_right(m, t);
    let v = if taken(m, left, 4) { v.wrapping_neg() } else { v };
    m.write_u16(t + L::VEL_X, v);
    pick(m, t, L::S_WALK);
    set_handler(m, t, L::WALK_LOOP);
    walk_loop(m)
}

/// Stops when he bumps into something (and turns), has to turn, or a player is
/// in range. Original: `Bazooka_Walk_06a12a+$44`.
pub fn walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 32 + 16);
    let blocked = ground_step_unless_frozen(m, t);
    if taken(m, blocked, 44) {
        toggle_want(m, t);
        set_handler(m, t, L::STOP);
    }
    anim::step(m, t);
    let go = face_target(m, t);
    when(m, t, go, L::STOP);
    let go = attack_timer_in_range(m, t);
    when(m, t, go, L::STOP);
    attack_tail(m, t)
}

/// Stops and, when done, waits. Original: `Bazooka_Stop_06a1b4`.
pub fn stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40 + 28);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u8(t + L::STATE, L::ST_IDLE);
    pick(m, t, L::S_STOP);
    set_handler(m, t, L::STOP_LOOP);
    stop_loop(m)
}

/// Original: `Bazooka_Stop_06a1b4+$34`.
pub fn stop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    ground_step_unless_frozen(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    attack_tail(m, t)
}

/// Turns and, when done, walks. Original: `Bazooka_Turn_06a20c`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 28);
    m.write_u8(t + L::STATE, L::ST_IDLE);
    pick(m, t, L::S_TURN);
    set_handler(m, t, L::TURN_LOOP);
    turn_loop(m)
}

/// Original: `Bazooka_Turn_06a20c+$30`.
pub fn turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 16);
    let blocked = ground_step_unless_frozen(m, t);
    if taken(m, blocked, 44) {
        toggle_want(m, t);
        set_handler(m, t, L::STOP);
    }
    let go = anim::step(m, t);
    when(m, t, go, L::WALK);
    attack_tail(m, t)
}

/// Alert: stops, sets his target and waits for the weapon's signal. Original:
/// `Bazooka_Alert_06a270`.
pub fn alert(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    manual_icons::stop_motion(m, t);
    let p = nearest_player(m, t);
    m.write_u32(t + L::TARGET, p);
    m.write_u8(t + L::STATE, L::ST_ALERT);
    m.write_u8(t + L::COUNT, 0);
    m.write_u8(t + L::SIGNAL, 0);
    anim::start(m, t, L::S_STAND);
    set_handler(m, t, L::ALERT_LOOP);
    alert_loop(m)
}

/// Original: `Bazooka_Alert_06a270+$30`.
pub fn alert_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44 + 10);
    ground_step_unless_frozen(m, t);
    anim::step(m, t);
    let go = m.read_u8(t + L::SIGNAL) != 0;
    when(m, t, go, L::BURST);
    tail(m, t)
}

/// Burst: how many shots by difficulty, then aims. Original:
/// `Bazooka_RngTimer_06a2bc`.
pub fn burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    let n = soldier::by_difficulty(m, t, L::T_BURST);
    m.write_u8(t + L::COUNT, n as u8);
    aim(m)
}

/// Next shot of the burst or, if it is over, reload. Original:
/// `Bazooka_Attack_06a2d0`.
pub fn attack(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let over = dec8(m, t + L::COUNT) <= 0;
    if branch(m, over) {
        return reload(m);
    }
    aim(m)
}

/// Aims (the weapon fires on `ST_FIRE`). Original:
/// `Bazooka_Attack_06a2d0__L06a2de`.
fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    m.write_u8(t + L::SIGNAL, 0);
    m.write_u8(t + L::STATE, L::ST_AIM);
    let v = soldier::by_difficulty(m, t, L::T_AIM);
    m.write_u16(t + L::TIMER, v);
    anim::start(m, t, L::S_AIM);
    set_handler(m, t, L::AIM_LOOP);
    aim_loop(m)
}

/// Original: `Bazooka_Attack_06a2d0+$3A`.
pub fn aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44 + 28 + 10);
    ground_step_unless_frozen(m, t);
    anim::step(m, t);
    let ready = m.read_u8(t + L::SIGNAL) != 0;
    if taken(m, ready, 24) {
        m.write_u8(t + L::SIGNAL, 0);
        m.write_u8(t + L::STATE, L::ST_FIRE);
    }
    let go = dec16(m, t + L::TIMER) <= 0;
    when(m, t, go, L::ATTACK);
    tail(m, t)
}

/// Reloads and, on the weapon's signal, turns. Original:
/// `Bazooka_Attack_06a2d0+$6E`.
fn reload(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    let v = soldier::by_difficulty(m, t, L::T_TIMER).wrapping_add(L::RELOAD_EXTRA);
    m.write_u16(t + L::TIMER, v);
    m.write_u8(t + L::COUNT, 0);
    m.write_u8(t + L::SIGNAL, 0);
    m.write_u8(t + L::STATE, L::ST_RELOAD);
    anim::start(m, t, L::S_STAND);
    set_handler(m, t, L::RELOAD_LOOP);
    reload_loop(m)
}

/// Original: `Bazooka_Attack_06a2d0+$A4`.
pub fn reload_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44 + 10);
    ground_step_unless_frozen(m, t);
    anim::step(m, t);
    let go = m.read_u8(t + L::SIGNAL) != 0;
    when(m, t, go, L::TURN);
    tail(m, t)
}

/// Dies: falling script and, at the end or out of view, corpse. Original:
/// `Bazooka_Die_06a3d6`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    m.write_u16(t + L::VEL_X, 0);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f & !L::BIT_12_1);
    m.write_u8(t + L::STATE, L::ST_DEAD);
    anim::start(m, t, L::S_DIE);
    set_handler(m, t, L::DIE_LOOP);
    die_loop(m)
}

/// Original: `Bazooka_Die_06a3d6+$22`.
pub fn die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16 + 16);
    scroll_ground(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::CORPSE);
    let go = off_world_or_left(m, t);
    when(m, t, go, L::CORPSE);
    Flow::Return
}

/// Corpse: no hit box for `CORPSE_FRAMES`, then disappears. Original:
/// `Bazooka_Corpse_06a41c`.
pub fn corpse(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    m.write_u16(t + L::TIMER, L::CORPSE_FRAMES);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f & !L::BIT_12_1);
    m.write_u8(t + L::STATE, L::ST_DEAD);
    set_handler(m, t, L::CORPSE_LOOP);
    corpse_loop(m)
}

/// Original: `Bazooka_Corpse_06a41c+$20`.
pub fn corpse_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 16);
    let over = dec16(m, t + L::TIMER) <= 0;
    when(m, t, over, L::VANISH);
    Flow::Return
}

/// Removed with his children (the weapon). Original: `$06A452`.
pub fn vanish(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Debris of a death by explosion: sounds and drops two shrapnel launchers.
/// Returns the last one (the original leaves it in `a0`). Original:
/// `Bazooka_DeathDebris_06b974`.
pub fn death_debris(m: &mut impl Memory, t: u32) -> u32 {
    death_debris_with(m, t, [L::DEBRIS_A, L::DEBRIS_B])
}

/// [`death_debris`] with other launchers (those of the rocket vehicle,
/// `RocketVehicle_DeathDebris_06d59c`).
pub fn death_debris_with(m: &mut impl Memory, t: u32, debris: [u32; 2]) -> u32 {
    m.spend(132);
    sound::play(m, L::SND_DEBRIS);
    let c = spawner::install(m, t, debris[0]);
    m.write_u16(c + L::ATTR, L::FX_ATTR);
    let c = spawner::install(m, t, debris[1]);
    m.write_u16(c + L::ATTR, L::FX_ATTR);
    c
}

/// Blast: sounds, drops a shrapnel launcher and an explosion in place. Returns
/// the explosion (the original leaves it in `a0`). Original:
/// `Bazooka_DeathExplodeA_06b9a4` and its identical copy
/// `Bazooka_DeathExplodeB_06b9da`.
pub fn death_explode(m: &mut impl Memory, t: u32) -> u32 {
    death_explode_with(m, t, L::DEBRIS_B)
}

/// [`death_explode`] with another launcher (that of the rocket vehicle,
/// `RocketVehicle_DeathExplodeA_06d5cc` and its copy `…B_06d602`).
pub fn death_explode_with(m: &mut impl Memory, t: u32, debris: u32) -> u32 {
    m.spend(148);
    sound::play(m, L::SND_EXPLODE);
    let c = spawner::install(m, t, debris);
    m.write_u16(c + L::ATTR, L::FX_ATTR);
    let e = tasks::spawn(m, L::EXPLOSION, t);
    anim::copy_sprite_pos(m, t, e);
    m.write_u16(e + L::ATTR, L::FX_ATTR);
    e
}
