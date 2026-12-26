//! Bazooka squad, its crew and the allied soldier.
//!
//! - The squad (templates 5A–5D) walks back and forth following a player; with
//!   the player on top it stops and fires bursts (or, without `TRACK_TARGET`,
//!   aims without stopping).
//! - The crew sticks to its vehicle (offset `+$9A..$9C`) and fires when the
//!   player crosses its X limit; if the vehicle blows up, it turns into the
//!   rocket vehicle.
//! - The ally (template 40) does the same without a vehicle; its spawner
//!   (template 41) creates it and waits for it to finish.
//!
//! All use the child weapon of [`super::bazooka_weapon`], which reads `STATE`
//! and answers with `SIGNAL`.
//!
//! Original (`asm/enemies/soldiers/bazooka_rocketvehicle_walker_06a000.s`):
//! `BazookaB_Tmpl5A_06a476` … `BazookaB_Attack_06a6e0`,
//! `BazookaCrew_Tmpl5C_06a7bc` … `BazookaCrew_HitTest_06a96c`,
//! `AllyBazooka_Tmpl40_06aa04` … `AllyBazooka_Spawner_Tmpl41_06ac5c` and the
//! helpers `Bazooka_PickTargetEvery4_06b38a`, `Bazooka_AcquireTarget_06b3a4`,
//! `Bazooka_TargetWithin32X_06b45a`, `Bazooka_TargetOverhead_06b4f2`,
//! `Bazooka_SpawnWeaponTable_06b810`, `Bazooka_FollowParentOffs_06b87a` and
//! `Bazooka_PastTargetX_06b8bc`.

use super::{anim, bazooka, boss_part, fort, hits, manual_icons, platforms, slug, soldier, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{bazooka_squad as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn toggle_want(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::WANT_FACING);
    m.write_u8(t + L::WANT_FACING, f ^ 1);
}

/// `subq.b #1` and `cmpi.b #0`: has it reached 0 or less?
fn dec8_done(m: &mut impl Memory, a: u32) -> bool {
    let v = m.read_u8(a).wrapping_sub(1);
    m.write_u8(a, v);
    (v as i8) <= 0
}

/// `subq.w #1` and `cmpi.w #0`: has it reached 0 or less?
fn dec16_done(m: &mut impl Memory, a: u32) -> bool {
    let v = m.read_u16(a).wrapping_sub(1);
    m.write_u16(a, v);
    (v as i16) <= 0
}

fn by_difficulty(m: &mut impl Memory, t: u32, table: u32) -> u16 {
    soldier::by_difficulty(m, t, table)
}

// --- Auxiliares (`$06B38A`…`$06B8BC`) -----------------------------------

/// Every four calls, targets the nearest player. Original:
/// `Bazooka_PickTargetEvery4_06b38a`.
pub fn pick_target_every4(m: &mut impl Memory, t: u32) {
    m.spend(28 + 16);
    let k = m.read_u8(t + L::PICK_TICK).wrapping_add(1) & 3;
    m.write_u8(t + L::PICK_TICK, k);
    if taken(m, k == 0, 32) {
        let p = bazooka::nearest_player(m, t);
        m.write_u32(t + L::TARGET, p);
    }
}

/// Is player `p` within 32 pixels in X? Original:
/// `Bazooka_TargetWithin32X_06b45a` (C).
pub fn within_32x(m: &mut impl Memory, t: u32, p: u32) -> bool {
    m.spend(32 + 36);
    let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X)) as i16;
    if branch(m, d < -L::NEAR_DX) {
        return false;
    }
    m.spend(8);
    !branch(m, d > L::NEAR_DX)
}

/// If the target is still an active player, keeps it (returns `false`);
/// otherwise picks another: player 1 if within 32 pixels (unless 2 is as well:
/// then the nearest), 2 if within range, or the nearest. Original:
/// `Bazooka_AcquireTarget_06b3a4` (C = changed).
pub fn acquire_target(m: &mut impl Memory, t: u32) -> bool {
    let cur = m.read_u32(t + L::TARGET);
    m.spend(24);
    if !branch(m, cur == L::NO_TARGET) {
        for p in 0..2 {
            m.spend(20);
            let e = tasks::player_task_if_alive(m, p);
            if taken(m, e.is_some(), 20) && branch(m, e == Some(cur)) {
                m.spend(36);
                return false;
            }
        }
    }
    m.spend(52);
    let near = bazooka::nearest_player(m, t);
    m.write_u32(t + L::TARGET, near);
    if let Some(p1) = close(m, t, 0) {
        m.spend(36);
        m.write_u32(t + L::TARGET, p1);
        if close(m, t, 1).is_some() {
            m.spend(42);
            let near = bazooka::nearest_player(m, t);
            m.write_u32(t + L::TARGET, near);
        }
    } else {
        m.spend(20);
        if let Some(p2) = close(m, t, 1) {
            m.spend(26);
            m.write_u32(t + L::TARGET, p2);
        } else {
            m.spend(32);
            let near = bazooka::nearest_player(m, t);
            m.write_u32(t + L::TARGET, near);
        }
    }
    m.spend(36);
    true
}

/// Player `p` if active and within 32 pixels.
fn close(m: &mut impl Memory, t: u32, p: u32) -> Option<u32> {
    let e = tasks::player_task_if_alive(m, p);
    branch(m, e.is_none());
    let e = e?;
    m.spend(16);
    let near = within_32x(m, t, e);
    branch(m, !near);
    near.then_some(e)
}

/// With the timer over: always if not tracking a target; otherwise, is it
/// within 8 pixels in X? Original: `Bazooka_TargetOverhead_06b4f2` (C).
pub fn target_overhead(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 36);
    let waiting = (m.read_u16(t + L::TIMER) as i16) > 0;
    if branch(m, waiting) {
        return false;
    }
    m.spend(12);
    let free = m.read_u8(t + L::TRACK_TARGET) == 0;
    if branch(m, free) {
        return true;
    }
    let tgt = m.read_u32(t + L::TARGET);
    m.spend(24);
    if branch(m, tgt == L::NO_TARGET) {
        return false;
    }
    let tx = m.read_u16(tgt + L::X);
    let x = m.read_u16(t + L::X) as i16;
    m.spend(40);
    if branch(m, (tx.wrapping_sub(L::OVERHEAD_DX) as i16) > x) {
        return false;
    }
    m.spend(12);
    !branch(m, (tx.wrapping_add(L::OVERHEAD_DX) as i16) < x)
}

/// Graphics, attributes, health, boxes and the child weapon (no parameters
/// except `TRACK_TARGET` and the variant). Returns the weapon. Original:
/// `Bazooka_SpawnWeaponTable_06b810`.
pub fn spawn_crew_weapon(m: &mut impl Machine, t: u32) -> u32 {
    m.spend(316);
    bazooka::alloc_gfx(m, t);
    anim::set_attr(m, t, 0x8000);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & 0xFFE3) | L::CREW_ATTR_BITS);
    let hp = by_difficulty(m, t, L::T_CREW_HP);
    m.write_u16(t + L::HP, hp);
    m.write_u32(t + L::HITBOX, L::CREW_HITBOXES);
    let side = m.read_u8(t + L::PARAM_9D);
    m.write_u8(t + L::WANT_FACING, side);
    let c = tasks::spawn(m, crate::layout::bazooka::WEAPON, t);
    anim::copy_sprite_pos(m, t, c);
    for f in [L::PARAM_RANGE, L::PARAM_9F, L::PARAM_9C, L::PARAM_9D, L::TRACK_TARGET] {
        m.write_u8(c + f, 0);
    }
    let v = m.read_u8(t + L::TRACK_TARGET);
    m.write_u8(c + L::TRACK_TARGET, v);
    let v = m.read_u8(t + L::GFX_VARIANT);
    m.write_u8(c + L::GFX_VARIANT, v);
    c
}

/// Placed on its vehicle: its position plus the offset (X changes sign if the
/// vehicle faces right) and its attribute. Original:
/// `Bazooka_FollowParentOffs_06b87a`.
pub fn follow_parent(m: &mut impl Memory, t: u32) {
    m.spend(116 + 64);
    let p = m.read_u32(t + L::PARENT);
    let mut dx = m.read_u8(t + L::OFFSET_X) as i8 as i16 as u16;
    let dy = m.read_u8(t + L::OFFSET_Y) as i8 as i16 as u16;
    let da = m.read_u8(t + L::OFFSET_ATTR) as i8 as i16 as u16;
    let left = m.read_u8(p + L::FACING) & 1 == 0;
    if taken(m, left, 4) {
        dx = dx.wrapping_neg();
    }
    let x = m.read_u16(p + L::X).wrapping_add(dx);
    let y = m.read_u16(p + L::Y).wrapping_add(dy);
    let a = m.read_u16(p + L::ATTR).wrapping_add(da);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    m.write_u16(t + L::ATTR, a);
}

/// Reached its X limit (`+$98`) in the direction it faces? Original:
/// `Bazooka_PastTargetX_06b8bc` (C).
pub fn past_limit(m: &mut impl Memory, t: u32) -> bool {
    m.spend(40 + 4 + 36);
    let x = m.read_u16(t + L::X) as i16;
    let lim = m.read_u16(t + L::LIMIT_X) as i16;
    let left = m.read_u8(t + L::WANT_FACING) & 1 == 0;
    if branch(m, left) {
        !branch(m, lim < x)
    } else if branch(m, lim > x) {
        false
    } else {
        m.spend(10);
        true
    }
}

// --- Squad (`$06A476`…`$06A7BA`) -------------------------------------

/// Setup: `PARAM_9C` and `TRACK_TARGET` of the template, weapon, speed, walking
/// time, health, target and attack list; then walks. Original:
/// `BazookaB_Tmpl5A_06a476` (+$0, +$10) and `BazookaCrew_Tmpl5C_06a7bc` /
/// `BazookaCrew_Tmpl5D_06a7ca` (which fall in here).
pub fn start(m: &mut impl Machine, p9c: u8, track: u8) -> Flow {
    let t = m.task_register();
    m.spend(204 + if (p9c, track) == (0, 1) { 24 } else { 34 });
    m.write_u8(t + L::PARAM_9C, p9c);
    m.write_u8(t + L::TRACK_TARGET, track);
    m.write_u8(t + L::PARAM_9D, 1);
    bazooka::spawn_weapon(m, t);
    let v = by_difficulty(m, t, L::T_SPEED);
    m.write_u16(t + L::SPEED, v);
    let v = by_difficulty(m, t, L::T_WALK_TIME);
    m.write_u16(t + L::TIMER, v);
    let v = by_difficulty(m, t, L::T_HP);
    m.write_u16(t + L::HP, v);
    acquire_target(m, t);
    m.write_u32(t + L::ATTACKS, L::ATTACK_LIST);
    walk(m)
}

/// Original: `BazookaB_Walk_06a4d6`.
pub fn walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56 + 28 + 28);
    // The result (whether he turns) is not used.
    bazooka::target_behind(m, t);
    m.write_u8(t + L::STATE, L::ST_IDLE);
    let mut v = m.read_u16(t + L::SPEED);
    if m.read_u8(t + L::WANT_FACING) & 1 == 0 {
        v = v.wrapping_neg();
    }
    let left = m.read_u8(t + L::WANT_FACING) & 1 == 0;
    taken(m, left, 4);
    m.write_u16(t + L::VEL_X, v);
    let back = bazooka::facing_mismatch(m, t);
    let cost = if branch(m, back) { 36 } else { 46 };
    m.spend(cost);
    anim::start(m, t, L::S_WALK[usize::from(back)]);
    set_handler(m, t, L::WALK_LOOP);
    walk_loop(m)
}

/// Stops when he bumps into something or has to turn; with the target on top,
/// goes on alert. Original: `BazookaB_Walk_06a4d6+$48`.
pub fn walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let wall = bazooka::ground_step_unless_frozen(m, t);
    if taken(m, wall, 44) {
        toggle_want(m, t);
        set_handler(m, t, L::STAND);
    }
    m.spend(32);
    anim::step(m, t);
    let go = bazooka::face_target(m, t);
    when(m, t, go, L::STAND);
    m.spend(28);
    dec16_done(m, t + L::TIMER);
    let go = target_overhead(m, t);
    when(m, t, go, L::ALERT);
    m.spend(42);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    tail(m)
}

/// Stands for a while (then walks again); with the target on top, goes on
/// alert. Original: `BazookaB_Idle_06a568`.
pub fn stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    pick_target_every4(m, t);
    m.write_u8(t + L::STATE, L::ST_IDLE);
    let n = by_difficulty(m, t, L::T_STAND) as u8;
    m.write_u8(t + L::COUNT, n);
    m.write_u16(t + L::VEL_X, 0);
    anim::start(m, t, L::S_STAND);
    set_handler(m, t, L::STAND_LOOP);
    stand_loop(m)
}

/// Original: `BazookaB_Idle_06a568+$30`.
pub fn stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    bazooka::ground_step_unless_frozen(m, t);
    anim::step(m, t);
    let go = dec8_done(m, t + L::COUNT);
    when(m, t, go, L::WALK);
    m.spend(28);
    dec16_done(m, t + L::TIMER);
    let go = target_overhead(m, t);
    when(m, t, go, L::ALERT);
    m.spend(10);
    tail(m)
}

/// Alert: without `TRACK_TARGET` attacks at once; otherwise stands still for a
/// while. Original: `BazookaB_Alert_06a5cc`.
pub fn alert(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let free = m.read_u8(t + L::TRACK_TARGET) == 0;
    if branch(m, free) {
        return attack(m);
    }
    m.spend(128);
    manual_icons::stop_motion(m, t);
    let v = by_difficulty(m, t, L::T_ALERT);
    m.write_u16(t + L::TIMER, v);
    anim::start(m, t, L::S_STAND);
    set_handler(m, t, L::ALERT_LOOP);
    alert_loop(m)
}

/// Original: `BazookaB_Alert_06a5cc+$30`.
pub fn alert_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    bazooka::ground_step_unless_frozen(m, t);
    anim::step(m, t);
    let go = dec16_done(m, t + L::TIMER);
    when(m, t, go, L::ATTACK);
    m.spend(10);
    tail(m)
}

/// Bursts while walking (no known caller in the ROM). Original:
/// `BazookaB_Alert_06a5cc+$52`.
pub fn fire_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(70);
    m.write_u8(t + L::SIGNAL, 0);
    let n = by_difficulty(m, t, L::T_BURSTS) as u8;
    m.write_u8(t + L::COUNT, n);
    fire_walk_aim(m)
}

/// One burst less; when over, walks. Original: `BazookaB_AttackLoop_06a636`.
pub fn fire_walk_next(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let done = dec8_done(m, t + L::COUNT);
    if branch(m, done) {
        return walk(m);
    }
    fire_walk_aim(m)
}

fn fire_walk_aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    m.write_u8(t + L::SIGNAL, 0);
    m.write_u8(t + L::STATE, L::ST_AIM);
    let v = by_difficulty(m, t, L::T_AIM);
    m.write_u16(t + L::TIMER, v);
    anim::start(m, t, L::S_FIRE_WALK);
    set_handler(m, t, L::FIRE_WALK_LOOP);
    fire_walk_loop(m)
}

/// Original: `BazookaB_AttackLoop_06a636+$3A`.
pub fn fire_walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let go = dec16_done(m, t + L::TIMER);
    when(m, t, go, L::FIRE_WALK_NEXT);
    m.spend(16);
    let wall = bazooka::ground_step_unless_frozen(m, t);
    if taken(m, wall, 44) {
        toggle_want(m, t);
        set_handler(m, t, L::STAND);
    }
    m.spend(28);
    anim::step(m, t);
    let go = m.read_u8(t + L::SIGNAL) != 0;
    if taken(m, go, 24) {
        m.write_u8(t + L::SIGNAL, 0);
        m.write_u8(t + L::STATE, L::ST_IDLE);
    }
    m.spend(16);
    let go = bazooka::face_target(m, t);
    when(m, t, go, L::STAND);
    m.spend(10);
    tail(m)
}

/// Standing attack: a few aimed bursts. Original: `BazookaB_Reacquire_06a6c2`.
pub fn attack(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    manual_icons::stop_motion(m, t);
    m.write_u8(t + L::SIGNAL, 0);
    let n = by_difficulty(m, t, L::T_BURSTS) as u8;
    m.write_u8(t + L::COUNT, n);
    aim(m)
}

/// One burst less; when over, new target and wait. Original:
/// `BazookaB_Attack_06a6e0`.
pub fn aim_next(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let done = dec8_done(m, t + L::COUNT);
    if branch(m, done) {
        m.spend(90);
        let v = by_difficulty(m, t, L::T_WALK_TIME);
        m.write_u16(t + L::TIMER, v);
        m.write_u32(t + L::TARGET, L::NO_TARGET);
        acquire_target(m, t);
        return stand(m);
    }
    aim(m)
}

fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    m.write_u8(t + L::SIGNAL, 0);
    m.write_u8(t + L::STATE, L::ST_AIM);
    let v = by_difficulty(m, t, L::T_AIM);
    m.write_u16(t + L::TIMER, v);
    anim::start(m, t, L::S_AIM);
    set_handler(m, t, L::AIM_LOOP);
    aim_loop(m)
}

/// Original: `BazookaB_Attack_06a6e0+$3A`.
pub fn aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    bazooka::ground_step_unless_frozen(m, t);
    let done = anim::step(m, t);
    let signal = m.read_u8(t + L::SIGNAL) != 0;
    if taken(m, done, 12) && taken(m, signal, 24) {
        m.write_u8(t + L::SIGNAL, 0);
        m.write_u8(t + L::STATE, L::ST_IDLE);
    }
    m.spend(28);
    let go = dec16_done(m, t + L::TIMER);
    when(m, t, go, L::AIM_NEXT);
    m.spend(10);
    tail(m)
}

/// End: target, hits (with their sound), death and out of view. Original:
/// `BazookaB_Attack_06a6e0+$92` (`$06A772`).
fn tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    acquire_target(m, t);
    m.write_u8(t + L::HURT, 0);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 64) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        set_bits(m, t + L::FLAGS2, L::HIT, false);
        m.write_u8(t + L::HURT, 1);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::DIE);
    m.spend(16);
    let go = bazooka::off_world_or_left(m, t);
    when(m, t, go, L::CORPSE);
    m.spend(16);
    Flow::Return
}

// --- Crew (`$06A7D6`…`$06AA02`) -------------------------------------------

/// Setup with graphics variant `gfx`: weapon, no bursts, wait. Original:
/// `BazookaCrew_Init_06a7d6` (+$0, +$8).
pub fn crew(m: &mut impl Machine, gfx: u8) -> Flow {
    let t = m.task_register();
    m.spend(76 + if gfx == 0 { 22 } else { 12 });
    m.write_u8(t + L::GFX_VARIANT, gfx);
    spawn_crew_weapon(m, t);
    m.write_u8(t + L::COUNT, 0);
    let v = by_difficulty(m, t, L::T_CREW_WAIT);
    m.write_u16(t + L::TIMER, v);
    crew_idle(m)
}

/// Waits attached to the vehicle. Original: `BazookaCrew_Idle_06a7fc`.
pub fn crew_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    let p = bazooka::nearest_player(m, t);
    m.write_u32(t + L::TARGET, p);
    m.write_u8(t + L::STATE, L::ST_WAIT);
    m.write_u8(t + L::SIGNAL, 0);
    anim::start(m, t, L::S_CREW_IDLE);
    set_handler(m, t, L::CREW_IDLE_LOOP);
    crew_idle_loop(m)
}

/// Once the player passes its limit: alert, and when the time is up (with the
/// weapon ready), bursts. Original: `BazookaCrew_Idle_06a7fc+$26`.
pub fn crew_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    follow_parent(m, t);
    anim::step(m, t);
    let past = past_limit(m, t);
    if taken(m, past, 12) {
        let go = m.read_u8(t + L::COUNT) != 0;
        when(m, t, go, L::CREW_AIM);
        wait_alert(m, t, L::CREW_BURSTS);
    }
    m.spend(10);
    crew_tail(m)
}

/// Common part of the crew and ally wait when they see the player: alert and,
/// with the weapon ready and the time up, bursts.
fn wait_alert(m: &mut impl Memory, t: u32, bursts: u32) {
    m.spend(36);
    m.write_u8(t + L::STATE, L::ST_ALERT);
    let done = dec16_done(m, t + L::TIMER);
    let ready = m.read_u8(t + L::SIGNAL) != 0;
    if taken(m, ready, 16) {
        when(m, t, done, bursts);
    }
}

/// Original: `BazookaCrew_RngTimer_06a868`.
pub fn crew_bursts(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let n = by_difficulty(m, t, L::T_CREW_BURSTS) as u8;
    m.write_u8(t + L::COUNT, n);
    crew_aim(m)
}

/// Original: `BazookaCrew_Attack_06a878`.
pub fn crew_aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    start_aim(m, t, L::CREW_AIM_LOOP);
    crew_aim_loop(m)
}

fn start_aim(m: &mut impl Memory, t: u32, lp: u32) {
    m.spend(136);
    let v = by_difficulty(m, t, L::T_CREW_AIM);
    m.write_u16(t + L::TIMER, v);
    m.write_u8(t + L::SIGNAL, 0);
    m.write_u8(t + L::STATE, L::ST_AIM);
    anim::start(m, t, L::S_AIM);
    set_handler(m, t, lp);
}

/// When a burst ends, another; when they run out, waits.
fn aim_round(m: &mut impl Memory, t: u32, idle_script: u32, aim: u32, idle: u32, done: bool) {
    if taken(m, done, 36) {
        anim::start(m, t, idle_script);
    }
    m.spend(28);
    let over = dec16_done(m, t + L::TIMER);
    let signal = m.read_u8(t + L::SIGNAL) != 0;
    if taken(m, over, 12) && taken(m, signal, 68) {
        m.write_u8(t + L::STATE, L::ST_WAIT);
        set_handler(m, t, aim);
        let go = dec8_done(m, t + L::COUNT);
        if taken(m, go, 76) {
            let v = by_difficulty(m, t, L::T_CREW_WAIT);
            m.write_u16(t + L::TIMER, v);
            set_handler(m, t, idle);
        }
    }
}

/// Original: `BazookaCrew_Attack_06a878+$2C`.
pub fn crew_aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow_parent(m, t);
    let done = anim::step(m, t);
    aim_round(m, t, L::S_CREW_IDLE, L::CREW_AIM, L::CREW_IDLE, done);
    m.spend(10);
    crew_tail(m)
}

/// Hit. Original: `BazookaCrew_Hurt_06a908`.
pub fn crew_hurt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::STATE, L::ST_HURT);
    anim::start(m, t, L::S_HURT);
    set_handler(m, t, L::CREW_HURT_LOOP);
    crew_hurt_loop(m)
}

/// Original: `BazookaCrew_Hurt_06a908+$18`.
pub fn crew_hurt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow_parent(m, t);
    let go = anim::step(m, t);
    if taken(m, go, 44) {
        set_bits(m, t + L::FLAGS2, L::HIT, false);
        set_handler(m, t, L::CREW_IDLE);
    }
    m.spend(10);
    crew_tail_dead(m, t)
}

/// Dies and stays lying there. Original: `BazookaCrew_Die_06a93e`.
pub fn crew_die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::STATE, L::ST_DEAD);
    anim::start(m, t, L::S_DIE);
    set_handler(m, t, L::CREW_DIE_LOOP);
    crew_die_loop(m)
}

/// Original: `BazookaCrew_Die_06a93e+$18`.
pub fn crew_die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow_parent(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::CORPSE);
    m.spend(16);
    Flow::Return
}

/// End of the crew states: if the vehicle has blown up and he is still alive,
/// he jumps (becomes the rocket vehicle); otherwise hits (types 2 and 3 knock
/// him down), death and lost parent. Original: `BazookaCrew_HitTest_06a96c`.
fn crew_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    m.write_u8(t + L::HURT, 0);
    let p = m.read_u32(t + L::PARENT);
    let wrecked = m.read_u8(p + L::BYTE_20) == L::PARENT_DEAD;
    let alive = m.read_u8(t + L::FLAGS2) & L::ALIVE == 0;
    if taken(m, wrecked, 16) && taken(m, alive, 70) {
        let y = m.read_u16(t + L::Y).wrapping_add(L::RIDE_DY);
        m.write_u16(t + L::Y, y);
        set_handler(m, t, L::RIDE);
        m.write_u8(t + L::STATE, L::ST_RIDE);
        return crew_tail_parent(m, t);
    }
    m.spend(52);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    knockdown(m, t, L::CREW_HURT);
    crew_tail_dead(m, t)
}

/// Hit: attack types 2 and 3 knock him down.
fn knockdown(m: &mut impl Memory, t: u32, hurt: u32) {
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 32) {
        set_bits(m, t + L::FLAGS2, L::HIT, false);
        let kind = m.read_u8(t + L::ATTACK_KIND);
        let mut down = branch(m, kind == L::KNOCKDOWN[0]);
        if !down {
            m.spend(16);
            down = !branch(m, kind != L::KNOCKDOWN[1]);
        }
        if down {
            m.spend(56);
            set_bits(m, t + L::FLAGS2, L::HIT, true);
            set_handler(m, t, hurt);
            m.write_u8(t + L::HURT, 1);
        }
    }
}

/// Original: `BazookaCrew_HitTest_06a96c+$76`.
fn crew_tail_dead(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::CREW_DIE);
    crew_tail_parent(m, t)
}

fn crew_tail_parent(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let go = boss_part::parent_gone(m, t);
    when(m, t, go, L::CREW_DIE);
    m.spend(16);
    Flow::Return
}

// --- Ally (`$06AA04`…`$06ACB0`) ---------------------------------------

/// Setup: weapon (that tracks no target), X limit and wait. `no_hitbox` = the
/// `+$10` entry, without a hit box. Original: `AllyBazooka_Tmpl40_06aa04` (+$0,
/// +$10).
pub fn ally(m: &mut impl Machine, no_hitbox: bool) -> Flow {
    let t = m.task_register();
    m.spend(146 + if no_hitbox { 56 } else { 50 });
    m.write_u8(t + L::TRACK_TARGET, 0);
    m.write_u8(t + L::GFX_VARIANT, 0);
    let c = spawn_crew_weapon(m, t);
    if no_hitbox {
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    }
    m.write_u8(c + L::PARAM_RANGE, 1);
    m.write_u8(c + L::PARAM_9F, 0);
    // The original computes `+$98` × 16 and overwrites it with `$110`.
    m.write_u16(t + L::LIMIT_X, L::ALLY_LIMIT_X);
    m.write_u8(t + L::WANT_FACING, 0);
    m.write_u8(t + L::COUNT, 0);
    let v = by_difficulty(m, t, L::T_CREW_WAIT);
    m.write_u16(t + L::TIMER, v);
    ally_idle(m)
}

/// Original: `AllyBazooka_Advance_06aa5c`.
pub fn ally_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    let p = bazooka::nearest_player(m, t);
    m.write_u32(t + L::TARGET, p);
    m.write_u8(t + L::STATE, L::ST_WAIT);
    m.write_u8(t + L::SIGNAL, 0);
    anim::start(m, t, L::S_ALLY_IDLE);
    set_handler(m, t, L::ALLY_IDLE_LOOP);
    ally_idle_loop(m)
}

/// With no bursts pending he aims at once; once the player passes his limit,
/// alert. Original: `AllyBazooka_Advance_06aa5c+$26`.
pub fn ally_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    // Unlike the crew: with no bursts pending he aims at once.
    let go = m.read_u8(t + L::COUNT) == 0;
    when(m, t, go, L::ALLY_AIM);
    m.spend(16);
    let past = past_limit(m, t);
    if taken(m, past, 0) {
        wait_alert(m, t, L::ALLY_BURSTS);
    }
    m.spend(10);
    ally_tail(m)
}

/// Original: `AllyBazooka_PickBurst_06aaca`.
pub fn ally_bursts(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let n = by_difficulty(m, t, L::T_CREW_BURSTS) as u8;
    m.write_u8(t + L::COUNT, n);
    ally_aim(m)
}

/// Original: `AllyBazooka_Attack_06aada`.
pub fn ally_aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    start_aim(m, t, L::ALLY_AIM_LOOP);
    ally_aim_loop(m)
}

/// Original: `AllyBazooka_Attack_06aada+$2C`.
pub fn ally_aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    aim_round(m, t, L::S_ALLY_IDLE, L::ALLY_AIM, L::ALLY_IDLE, done);
    m.spend(10);
    ally_tail(m)
}

/// Original: `AllyBazooka_Hurt_06ab6c`.
pub fn ally_hurt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::STATE, L::ST_HURT);
    anim::start(m, t, L::S_HURT);
    set_handler(m, t, L::ALLY_HURT_LOOP);
    ally_hurt_loop(m)
}

/// Original: `AllyBazooka_Hurt_06ab6c+$18`.
pub fn ally_hurt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    if taken(m, go, 44) {
        set_bits(m, t + L::FLAGS2, L::HIT, false);
        set_handler(m, t, L::ALLY_IDLE);
    }
    m.spend(10);
    ally_tail_dead(m, t)
}

/// Original: `AllyBazooka_Die_06aba4`.
pub fn ally_die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::STATE, L::ST_DEAD);
    anim::start(m, t, L::S_DIE);
    set_handler(m, t, L::ALLY_DIE_LOOP);
    ally_die_loop(m)
}

/// Original: `AllyBazooka_Die_06aba4+$18`.
pub fn ally_die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::CORPSE);
    m.spend(16);
    let go = bazooka::off_world_or_left(m, t);
    when(m, t, go, L::CORPSE);
    m.spend(16);
    Flow::Return
}

/// End of the ally states: hits, death, parent blown up and out of view.
/// Original: `AllyBazooka_HitTest_06abe2`.
fn ally_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(t + L::HURT, 0);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    knockdown(m, t, L::ALLY_HURT);
    ally_tail_dead(m, t)
}

/// Original: `AllyBazooka_HitTest_06abe2+$46`.
fn ally_tail_dead(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::ALLY_DIE);
    m.spend(32);
    let p = m.read_u32(t + L::PARENT);
    let go = m.read_u8(p + L::BYTE_20) == L::PARENT_DEAD;
    when(m, t, go, L::ALLY_DIE);
    m.spend(16);
    let go = bazooka::off_world_or_left(m, t);
    when(m, t, go, L::CORPSE);
    m.spend(16);
    Flow::Return
}

/// Ally spawner: creates him at its position and waits until he is dead or out
/// of view. Original: `AllyBazooka_Spawner_Tmpl41_06ac5c`.
pub fn ally_spawner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    m.write_u8(t + L::BYTE_20, 0);
    let c = tasks::spawn(m, L::ALLY, t);
    anim::copy_sprite_pos(m, t, c);
    m.write_u8(c + L::PARAM_RANGE, L::ALLY_SPAWN_PARAM);
    m.write_u32(t + L::CHILD, c);
    set_handler(m, t, L::ALLY_SPAWNER_LOOP);
    ally_spawner_loop(m)
}

/// Original: `AllyBazooka_Spawner_Tmpl41_06ac5c+$24`.
pub fn ally_spawner_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let c = m.read_u32(t + L::CHILD);
    let go = m.read_u8(c + L::FLAGS2) & L::ALIVE != 0;
    when(m, t, go, L::ALLY_SPAWNER_DONE);
    m.spend(16);
    let go = bazooka::off_world_or_left(m, t);
    when(m, t, go, L::ALLY_SPAWNER_DONE);
    m.spend(16);
    Flow::Return
}
