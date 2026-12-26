//! Mission 3 convoy: vehicles that arrive, brake, wait with the gunner firing
//! and leave, with a limit of vehicles per class at a time (counted in
//! `COUNT`). Includes the gunner (who obeys the vehicle's orders in `+$20`),
//! his seat, the exhaust smoke, the bouncing debris and the soldier who is
//! thrown out.
//!
//! The decompilation calls them `Hostage_*` (the vehicle) and `Patrol_*` (the
//! gunner and debris).
//!
//! Original: `Hostage_ResetState_064550` … `Patrol_Register4_065f18`
//! (`$064550`–`$065F24`, without `Scene3Prop_*`).

use super::boss_part::parent_gone;
use super::{
    anim, collision, explosion, fort, hits, human_death, items, m5_boss, manual_icons, motion,
    pickup, platforms, player_ground, rng, slug, smoke, soldier, sound, spawner, tasks, video,
};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{convoy as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn clear_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v & !bits);
}

/// Subtracts 1 from word `a` and tells whether it is 0 or less.
fn tick(m: &mut impl Memory, a: u32) -> bool {
    add16(m, a, 0xFFFF);
    m.read_u16(a) as i16 <= 0
}

fn attr_layer(m: &mut impl Memory, t: u32, attr: u16, layer: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & 0xFFE3) | layer);
}

fn child(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    let c = tasks::spawn(m, h, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

fn start_from(m: &mut impl Memory, t: u32, table: u32, i: u32) {
    let s = m.read_u32(table + i * 4);
    if taken(m, s != L::NONE, 16) {
        anim::start(m, t, s);
    }
}

fn by_diff(m: &mut impl Memory, t: u32, table: u32) -> u16 {
    soldier::by_difficulty(m, t, table)
}

fn kind(m: &mut impl Memory, t: u32) -> usize {
    usize::from(m.read_u8(t + L::KIND) != 0)
}

fn frame(m: &mut impl Memory) -> u8 {
    m.read_u8(crate::layout::system::FRAME_COUNTER)
}

fn at_regs(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// Speed from the table in its facing (negated).
fn speed_toward(m: &mut impl Memory, t: u32, table: u32) -> u16 {
    let v = by_diff(m, t, table);
    spawner::mirror_by_facing(m, t, v).0.wrapping_neg()
}

fn free_if_out(m: &mut impl Memory, t: u32) {
    m.spend(40);
    let go = items::out_of_view(m, t, Some(L::MARGINS));
    when(m, t, go, L::FREE);
}

fn gone_if_out(m: &mut impl Memory, t: u32, margins: Option<u32>) {
    m.spend(40);
    let go = items::out_of_view(m, t, margins);
    when(m, t, go, L::GONE);
}

fn gone_if_unseen(m: &mut impl Memory, t: u32) {
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE);
}

// --- Convoy control ---------------------------------------------------------

/// Every frame, the new count becomes the current one. Original:
/// `Hostage_ResetState_064550`.
pub fn reset_counts(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    clear_bits(m, t + 0x12, 1 << 1);
    m.write_u8(L::RETREAT[0].0, 0);
    m.write_u8(L::RETREAT[1].0, 0);
    set_handler(m, t, L::RESET_LOOP);
    reset_counts_loop(m)
}

/// Original: `Hostage_ResetState_064550` (`$064568`).
pub fn reset_counts_loop(m: &mut impl Machine) -> Flow {
    m.spend(104);
    for (cur, new) in L::COUNT {
        let v = m.read_u8(new);
        m.write_u8(cur, v);
    }
    for (_, new) in L::COUNT {
        m.write_u8(new, 0);
    }
    Flow::Return
}

/// Orders the vehicles to retreat. Original: `Hostage_SetFlags3435_06458a`.
pub fn retreat_all(m: &mut impl Machine) -> Flow {
    m.spend(32);
    for (a, v) in L::RETREAT {
        m.write_u8(a, v);
    }
    gone(m)
}

// --- Vehicle ----------------------------------------------------------------

/// Class 1 (graphics, health and attribute from the table). Original:
/// `Hostage_Init_064640`.
pub fn init_kind1(m: &mut impl Machine, t: u32) {
    m.spend(176);
    anim::alloc_entry(m, t, L::GFX[1]);
    collision::snap_to_ground(m, t);
    let hp = by_diff(m, t, L::HP_TABLE[1]);
    m.write_u16(t + L::HP, hp);
    m.write_u8(t + L::KIND, 1);
    attr_layer(m, t, L::ATTR_KIND[1], 0x14);
    m.write_u8(t + L::STATE, 0);
}

/// Vehicle setup, entry `e` (0..4: class 0 with gunner, class 1 that flees,
/// class 1 with gunner, class 1 without). With `keep_facing` (the `+6` entries
/// in the template table) it is not turned to the left. Original:
/// `Hostage_Tmpl4C_0645a8` (`+$00`, `+$50`, `+$74`, `+$84` and each one `+6`).
pub fn start(m: &mut impl Machine, e: u8, keep_facing: bool) -> Flow {
    let t = m.task_register();
    if !keep_facing {
        m.spend(16);
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f | 1);
    }
    m.write_u8(t + L::GUNNER, u8::from(e == 0 || e == 2));
    match e {
        0 => {
            m.spend(182);
            anim::alloc_entry(m, t, L::GFX[0]);
            collision::snap_to_ground(m, t);
            let hp = by_diff(m, t, L::HP_TABLE[0]);
            m.write_u16(t + L::HP, hp);
            m.write_u8(t + L::KIND, 0);
            attr_layer(m, t, L::ATTR_KIND[0], 0x14);
            m.write_u8(t + L::STATE, 0);
        }
        1 => {
            m.spend(86);
            init_kind1(m, t);
            child(m, t, L::SEAT);
            return counter(m);
        }
        _ => {
            m.spend(if e == 2 { 22 } else { 12 } + 26);
            init_kind1(m, t);
        }
    }
    m.spend(140);
    let g = u16::from(m.read_u8(t + L::PARAMS + 2) & 0x1F) << 4;
    m.write_u16(t + L::GOAL_X, g);
    let d = u16::from(m.read_u8(t + L::PARAMS + 1)) << 8;
    m.write_u16(t + L::TRAVEL, d);
    m.write_u16(t + L::MOVING, 0);
    set_handler(m, t, L::WAIT_LOOP);
    wait_loop(m)
}

/// Waits its turn (vehicle limit) or the retreat. Original:
/// `Hostage_Tmpl4C_0645a8` (`$0646AA`).
pub fn wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let free = m.read_u8(t + L::PARAMS) == 0;
    when(m, t, free, L::DRIVE);
    m.spend(28);
    let n = count_read(m, t);
    let room = (n as i8) < m.read_u8(t + L::PARAMS) as i8;
    if taken(m, room, 64) {
        set_handler(m, t, L::DRIVE);
        count_inc(m, t);
        sound::play(m, L::SND_ARRIVE);
    }
    retreat_check(m, t, true);
    m.spend(16);
    Flow::Return
}

fn retreat_check(m: &mut impl Memory, t: u32, both: bool) {
    for (i, (a, v)) in L::RETREAT.into_iter().enumerate() {
        if both || i == 1 {
            m.spend(20);
            let go = m.read_u8(a) == v;
            when(m, t, go, L::FREE);
        }
    }
}

/// Advances to its place. Original: `Hostage_Walk_064700`.
pub fn drive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = m.read_u8(t + L::GUNNER) == 1;
    if taken(m, go, 48) {
        child(m, t, L::GUNNER_TASK);
    }
    m.spend(16);
    let k = kind(m, t);
    taken(m, k != 0, 4);
    m.spend(32);
    m.write_u32(t + L::ATTACKS, L::ATTACK_LISTS[k]);
    let flees = m.read_u8(t + L::KIND) == 1;
    if branch(m, flees) {
        return leave(m);
    }
    // Class 0: skips the class 1 script.
    m.spend(144 + 10 + 28);
    m.write_u16(t + L::MOVING, 1);
    let v = speed_toward(m, t, L::SPEED);
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::MAX_VX, v);
    anim::start(m, t, L::ANIM_DRIVE[0]);
    set_handler(m, t, L::DRIVE_LOOP);
    drive_loop(m)
}

/// Original: `Hostage_Walk_064700` (`$064784`).
pub fn drive_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = motion::walk_c(m, t);
    when(m, t, go, L::BRAKE);
    m.spend(32);
    anim::step(m, t);
    let go = at_goal(m, t);
    when(m, t, go, L::BRAKE);
    m.spend(28);
    let go = tick(m, t + L::TRAVEL);
    when(m, t, go, L::BRAKE);
    m.spend(10);
    hit_check(m)
}

/// Brakes raising dust. Original: `Hostage_Pose_0647c0`.
pub fn brake(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    sound::play(m, L::SND_BRAKE);
    m.write_u16(t + L::MOVING, 0);
    let a = ((m.read_u16(t + L::VEL_X) as i16) >> 5) as u16;
    m.write_u16(t + L::ACC_X, a.wrapping_neg());
    let second = m.read_u8(t + L::KIND) == 1;
    let cost = if branch(m, second) { 80 } else { 90 };
    m.spend(cost + 28);
    let k = kind(m, t);
    anim::start(m, t, L::ANIM_BRAKE[k]);
    set_handler(m, t, L::BRAKE_LOOP);
    brake_loop(m)
}

/// Original: `Hostage_Pose_0647c0` (`$064814`).
pub fn brake_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    motion::walk_c(m, t);
    let still = m.read_u16(t + L::VEL_X) == 0;
    if taken(m, still, 12) {
        m.write_u16(t + L::ACC_X, 0);
    }
    m.spend(24);
    let puff = frame(m) & 7 == 0;
    if taken(m, puff, 112) {
        let c = child(m, t, L::DUST);
        let (dx, _) = spawner::mirror_by_facing(m, t, L::DUST_DX);
        add16(m, c + L::X, dx);
        let a = m.read_u16(t + L::ACC_X);
        m.write_u16(c + L::VEL_X, a);
        add16(m, c + L::ATTR, 1);
    }
    m.spend(16);
    let ended = anim::step(m, t);
    let still = m.read_u16(t + L::VEL_X) == 0;
    if taken(m, ended, 16) {
        when(m, t, still, L::STOP);
    }
    m.spend(10);
    hit_check(m)
}

/// Stopped while the gunner fires. Original: `Hostage_Kneel_06487a`.
pub fn stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    m.write_u16(t + L::MOVING, 0);
    manual_icons::stop_motion(m, t);
    let second = m.read_u8(t + L::KIND) == 1;
    if branch(m, second) {
        m.spend(112);
        let w = by_diff(m, t, L::STOP_WAIT);
        m.write_u16(t + L::TIMER, w);
        anim::start(m, t, L::ANIM_STOP_B);
        set_handler(m, t, L::STOP_LOOP_C);
        return stop_loop_c(m);
    }
    m.spend(76);
    m.write_u16(t + L::TIMER, 0xA);
    anim::start(m, t, L::ANIM_STOP);
    set_handler(m, t, L::STOP_LOOP);
    stop_loop(m)
}

/// After a while orders a reload. Original: `Hostage_Kneel_06487a` (`$0648A8`).
pub fn stop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let go = tick(m, t + L::TIMER);
    if taken(m, go, 40) {
        m.write_u8(t + L::ORDER, 8);
        set_handler(m, t, L::STOP_LOOP_B);
    }
    stop_loop_b(m)
}

/// Goes on when the gunner is done. Original: `Hostage_Kneel_06487a`
/// (`$0648C2`).
pub fn stop_loop_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = m.read_u8(t + L::STATE) == 4;
    when(m, t, go, L::GO);
    m.spend(16);
    let go = m.read_u16(t + L::X) as i16 <= 0;
    when(m, t, go, L::FREE);
    m.spend(10);
    hit_check(m)
}

/// Original: `Hostage_Kneel_06487a` (`$064914`).
pub fn stop_loop_c(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = tick(m, t + L::TIMER);
    when(m, t, go, L::GO);
    m.spend(10);
    hit_check(m)
}

/// Arranca. Original: `Hostage_Stand_064938`.
pub fn go(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    sound::play(m, L::SND_GO);
    m.write_u16(t + L::MOVING, 0);
    let second = m.read_u8(t + L::KIND) == 1;
    let cost = if branch(m, second) { 36 } else { 46 };
    m.spend(cost + 28);
    anim::start(m, t, L::ANIM_GO[usize::from(second)]);
    set_handler(m, t, L::GO_LOOP);
    go_loop(m)
}

/// Original: `Hostage_Stand_064938` (`$064974`).
pub fn go_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    motion::walk_c(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::LEAVE);
    m.spend(10);
    hit_check(m)
}

/// Leaves, speeding up. Original: `Hostage_Shoot_06498e`.
pub fn leave(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(196);
    child(m, t, L::EXHAUST);
    let v = speed_toward(m, t, L::LEAVE_SPEED);
    m.write_u16(t + L::MAX_VX, v);
    m.write_u32(t + L::ATTACKS_B, L::LEAVE_ATTACKS);
    m.write_u16(t + L::MOVING, 1);
    anim::start(m, t, L::ANIM_LEAVE[0]);
    let second = m.read_u8(t + L::KIND) == 1;
    if taken(m, second, 36) {
        anim::start(m, t, L::ANIM_LEAVE[1]);
    }
    m.spend(28);
    set_handler(m, t, L::LEAVE_LOOP);
    leave_loop(m)
}

/// Original: `Hostage_Shoot_06498e` (`$0649EA`).
pub fn leave_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = motion::walk_c(m, t);
    when(m, t, go, L::DIE);
    m.spend(80);
    clamp_speed(m, t);
    anim::step(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS_13) & L::BLAST != 0;
    when(m, t, go, L::DIE);
    m.spend(10);
    hit_check(m)
}

/// Original: `Hostage_Die_064a24`.
pub fn die(m: &mut impl Machine) -> Flow {
    m.spend(20);
    sound::play(m, L::SND_DIE);
    die_quiet(m)
}

/// Original: `Hostage_Die_064a24` (`$064A2E`).
fn die_quiet(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    m.write_u16(t + L::MOVING, 0);
    clear_bits(m, t + L::FLAGS_12, 1 << 1);
    anim::start(m, t, L::ANIM_DIE);
    set_handler(m, t, L::DIE_LOOP);
    die_loop(m)
}

/// Original: `Hostage_Die_064a24` (`$064A4C`).
pub fn die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FREE);
    free_if_out(m, t);
    m.spend(16);
    Flow::Return
}

/// Dies if airborne; counts the vehicle; hits. Original:
/// `Hostage_HitCheck_064a80`.
fn hit_check(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let t = m.task_register();
    let air = collision::probe_floor_here(m);
    when(m, t, air, L::DIE);
    hit_tail(m)
}

/// Original: `Hostage_HitCheck_064a80` (`$064A90`).
fn hit_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    m.write_u8(t + L::STATE, 0);
    count_inc(m, t);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    let go = fort::dead(m, t);
    when(m, t, go, L::DIE);
    m.spend(16);
    clear_bits(m, t + L::FLAGS_13, L::HIT);
    free_if_out(m, t);
    m.spend(16);
    Flow::Return
}

/// Fleeing vehicle: waits its turn. Original: `Hostage_Counter_064ad8`.
pub fn counter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::COUNTER_LOOP);
    counter_loop(m)
}

/// Original: `Hostage_Counter_064ad8` (`$064ADE`).
pub fn counter_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let free = m.read_u8(t + L::PARAMS) == 0;
    when(m, t, free, L::RUN);
    m.spend(28);
    let n = count_read(m, t);
    let room = (n as i8) < m.read_u8(t + L::PARAMS) as i8;
    if taken(m, room, 44) {
        set_handler(m, t, L::RUN);
        count_inc(m, t);
    }
    retreat_check(m, t, false);
    m.spend(16);
    Flow::Return
}

/// Flees to its X. Original: `Hostage_Run_064b18`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(226);
    m.write_u32(t + L::ATTACKS, L::ATTACK_LISTS[1]);
    sound::play(m, L::SND_GO);
    let g = u16::from(m.read_u8(t + L::PARAMS + 2) & 0x1F) << 4;
    m.write_u16(t + L::GOAL_X, g);
    let v = speed_toward(m, t, L::SPEED);
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::MAX_VX, v);
    anim::start(m, t, L::ANIM_RUN);
    set_handler(m, t, L::RUN_LOOP);
    run_loop(m)
}

/// Original: `Hostage_Run_064b18` (`$064B64`).
pub fn run_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = motion::walk_c(m, t);
    when(m, t, go, L::FALL);
    m.spend(60);
    clamp_speed(m, t);
    anim::step(m, t);
    let x = m.read_u16(t + L::X) as i16;
    let g = m.read_u16(t + L::GOAL_X) as i16;
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    taken(m, right, 12);
    m.spend(if right { 0 } else { 12 });
    let past = !branch(m, if right { x < g } else { x > g });
    if past {
        m.spend(if right { 10 } else { 0 } + 28);
        set_handler(m, t, L::FALL);
    }
    run_tail(m)
}

/// Original: `Hostage_Run_064b18` (`$064BA6`).
fn run_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS_13) & L::BLAST != 0;
    when(m, t, go, L::DIE_BOOM);
    m.spend(10);
    hit_tail(m)
}

/// Original: `Hostage_Fall_064bc6`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    m.write_u32(t + L::ATTACKS_B, L::FALL_ATTACKS);
    anim::start(m, t, L::ANIM_FALL);
    set_handler(m, t, L::FALL_LOOP);
    fall_loop(m)
}

/// Original: `Hostage_Fall_064bc6` (`$064BE0`).
pub fn fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let at = at_regs(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    clamp_speed(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::THROWN);
    m.spend(10);
    run_tail(m)
}

/// Overturns and the driver is thrown out. Original: `Hostage_Thrown_064bfc`.
pub fn thrown(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    sound::play(m, L::SND_THROWN);
    let c = child(m, t, L::FLEE);
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    m.spend(206);
    let dx = if taken(m, right, 4) { 0xFFE8 } else { 0x18 };
    add16(m, c + L::X, dx);
    add16(m, c + L::Y, 8);
    let vx = m.read_u16(t + L::VEL_X) as i16;
    m.write_u16(c + L::VEL_X, (vx >> 1) as u16);
    m.write_u16(t + L::VEL_Y, 0xAA7);
    m.write_u16(t + L::ACC_Y, 0xFED1);
    let vx = m.read_u16(t + L::VEL_X) as i16;
    m.write_u16(t + L::VEL_X, (vx >> 2) as u16);
    add16(m, t + L::Y, 0x20);
    m.write_u16(t + L::ATTR, 0xD000);
    anim::start(m, t, L::ANIM_THROWN);
    set_handler(m, t, L::THROWN_LOOP);
    thrown_loop(m)
}

/// Original: `Hostage_Thrown_064bfc` (`$064C6C`).
pub fn thrown_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let at = at_regs(m);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    when(m, t, go, L::CRASH);
    m.spend(32);
    anim::step(m, t);
    let go = m.read_u16(t + L::Y) as i16 <= L::GROUND_Y as i16;
    when(m, t, go, L::CRASH);
    m.spend(48);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS_13) & L::BLAST != 0;
    when(m, t, go, L::WRECK);
    m.spend(68);
    clear_bits(m, t + L::FLAGS_13, L::HIT);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    let go = fort::dead(m, t);
    when(m, t, go, L::WRECK);
    free_if_out(m, t);
    m.spend(16);
    Flow::Return
}

/// Crashes into the ground. Original: `Hostage_Explode_064cee`.
pub fn crash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    m.write_u16(t + L::Y, L::GROUND_Y);
    attr_layer(m, t, 0xF000, 0x1C);
    smoke::ring(m, &crate::layout::smoke::RING_20)
}

/// Original: `Hostage_Music_064d10`.
pub fn die_boom(m: &mut impl Machine) -> Flow {
    m.spend(30);
    sound::play(m, L::SND_WRECK);
    die_quiet(m)
}

/// Original: `Hostage_Wreck_064d1e`.
pub fn wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    sound::play(m, L::SND_WRECK);
    m.write_u16(t + L::MOVING, 0);
    clear_bits(m, t + L::FLAGS_12, 1 << 1);
    anim::start(m, t, L::ANIM_WRECK);
    set_handler(m, t, L::WRECK_LOOP);
    wreck_loop(m)
}

/// Original: `Hostage_Wreck_064d1e` (`$064D46`).
pub fn wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FREE);
    free_if_out(m, t);
    m.spend(16);
    Flow::Return
}

/// Original: `Hostage_Free_064d7a`.
pub fn free(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    m.write_u32(t + L::ATTACKS, L::NONE);
    tasks::finish(m)
}

/// Original: `Jsr5B6ThenJmpScheduler_064d8a`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

// --- Gunner ----------------------------------------------------------------

/// Original: `Patrol_Init_064d98`.
pub fn gunner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    let n = by_diff(m, t, L::SHOTS_TABLE);
    m.write_u16(t + L::SHOTS, n);
    m.write_u16(t + L::WAIT, 8);
    m.write_u8(t + L::ORDER, 0);
    anim::alloc_entry(m, t, L::GUNNER_GFX);
    idle(m)
}

/// Original: `Patrol_Idle_064dbe`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    let o = u32::from(m.read_u8(t + L::ORDER) & 0xF);
    start_from(m, t, L::ORDER_ANIMS, o);
    m.spend(40);
    m.write_u8(t + L::STATE, 1);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `Patrol_Idle_064dbe` (`$064DEE`).
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let order = follow(m, t);
    if branch(m, order == 8) {
        return reload(m);
    }
    m.spend(8);
    if branch(m, order == 9) {
        return gunner_die(m);
    }
    m.spend(32);
    anim::step(m, t);
    let go = player_near(m, t);
    when(m, t, go, L::FIRE);
    m.spend(10);
    parent_check(m)
}

/// Burst. Original: `Patrol_Walk_064e1a`.
pub fn fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let go = tick(m, t + L::SHOTS);
    if taken(m, go, 106) {
        let n = by_diff(m, t, L::SHOTS_TABLE);
        m.write_u16(t + L::SHOTS, n);
        let w = by_diff(m, t, L::WAIT_RELOAD);
        m.write_u16(t + L::WAIT, w);
    } else {
        m.spend(48);
        let w = by_diff(m, t, L::WAIT_FIRE);
        m.write_u16(t + L::WAIT, w);
    }
    m.spend(64);
    anim::start(m, t, L::ANIM_FIRE);
    set_handler(m, t, L::FIRE_LOOP);
    fire_loop(m)
}

/// Original: `Patrol_Walk_064e1a` (`$064E6E`).
pub fn fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let order = follow(m, t);
    if branch(m, order == 9) {
        return gunner_die(m);
    }
    m.spend(16);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    m.spend(10);
    parent_check(m)
}

/// Reload (command 8). Original: `Patrol_Walk_064e1a` (`$064E8E`).
pub fn reload(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    m.write_u16(t + L::AIM, 0);
    m.write_u8(t + L::STATE, 2);
    anim::start(m, t, L::ANIM_RELOAD);
    set_handler(m, t, L::RELOAD_LOOP);
    reload_loop(m)
}

/// Original: `Patrol_Walk_064e1a` (`$064EAC`).
pub fn reload_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let order = follow(m, t);
    if branch(m, order == 9) {
        return gunner_die(m);
    }
    m.spend(16);
    let go = anim::step(m, t);
    when(m, t, go, L::REARM);
    m.spend(10);
    parent_check(m)
}

/// Original: `Patrol_Rearm_064ecc` (`reset`: entry `$064ED6`).
pub fn rearm(m: &mut impl Machine, reset: bool) -> Flow {
    let t = m.task_register();
    m.spend(if reset { 48 } else { 22 } + 70);
    if reset {
        let w = by_diff(m, t, L::WAIT_AIM_RESET);
        m.write_u16(t + L::WAIT, w);
    } else {
        m.write_u16(t + L::WAIT, 6);
    }
    let n = by_diff(m, t, L::SHOTS_AIM);
    m.write_u16(t + L::SHOTS, n);
    m.write_u16(t + L::FIRED, 0);
    aim_start(m)
}

/// Aims at the player. Original: `Patrol_Fire_064efe`.
pub fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    add16(m, t + L::FIRED, 1);
    let empty = tick(m, t + L::SHOTS);
    if branch(m, empty) {
        return rearm(m, true);
    }
    m.spend(48);
    let w = by_diff(m, t, L::WAIT_AIM);
    m.write_u16(t + L::WAIT, w);
    aim_start(m)
}

/// Original: `Patrol_Fire_064efe` (`$064F1E`).
fn aim_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::STATE, 3);
    anim::start(m, t, L::ANIM_AIM);
    set_handler(m, t, L::AIM_LOOP);
    aim_loop(m)
}

/// Original: `Patrol_Fire_064efe` (`$064F36`).
pub fn aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let order = follow(m, t);
    if branch(m, order == 9) {
        return gunner_die(m);
    }
    m.spend(16);
    let aimed = aim_at_player(m, t);
    if taken(m, aimed, 28) {
        let ready = tick(m, t + L::WAIT);
        if taken(m, ready, 28) {
            m.write_u16(t + L::WAIT, 0);
            let inside = m.read_u16(t + L::X) as i16 >= 0x10;
            when(m, t, inside, L::TURN);
        }
    }
    // Here the original checks `+$88 < 8` with a debug `trap #15`.
    m.spend(16 + 10 + 26);
    anim::step(m, t);
    parent_check(m)
}

/// Fires in the aiming pose. Original: `Patrol_Turn_064f8e`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(114);
    let i = u32::from(m.read_u16(t + L::AIM) & 7) * 2;
    let p = u32::from(m.read_u16(L::AIM_POSE + i));
    start_from(m, t, L::AIM_ANIMS, p);
    m.spend(28);
    set_handler(m, t, L::TURN_LOOP);
    turn_loop(m)
}

/// Original: `Patrol_Turn_064f8e` (`$064FD8`).
pub fn turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let order = follow(m, t);
    if branch(m, order == 9) {
        return gunner_die(m);
    }
    m.spend(16);
    let go = anim::step(m, t);
    when(m, t, go, L::AIM_STATE);
    m.spend(10);
    parent_check(m)
}

/// Order 9: debris and gone. Original: `Patrol_Turn_064f8e` (`$065020`).
pub fn gunner_die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    follow(m, t);
    child(m, t, L::DEBRIS);
    set_handler(m, t, L::FREE);
    Flow::Return
}

/// Original: `Patrol_ParentCheck_06503c`.
fn parent_check(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = parent_gone(m, t);
    when(m, t, go, L::FREE);
    m.spend(16);
    Flow::Return
}

/// Seat of the fleeing vehicle. Original: `Patrol_Die_06504e`.
pub fn seat(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::WRECK_GFX);
    anim::start(m, t, L::ANIM_SEAT);
    set_handler(m, t, L::SEAT_LOOP);
    seat_loop(m)
}

/// Original: `Patrol_Die_06504e` (`$06506A`).
pub fn seat_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = parent_gone(m, t);
    when(m, t, go, L::GONE);
    m.spend(48);
    let p = m5_boss::copy_parent(m, t);
    let go = m.read_u8(p + L::ORDER) == 9;
    when(m, t, go, L::SEAT_WRECK);
    m.spend(16);
    anim::step(m, t);
    gone_if_out(m, t, Some(L::MARGINS));
    m.spend(16);
    Flow::Return
}

/// Original: `Patrol_Wreck_0650b8`.
pub fn seat_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::ANIM_SEAT_WRECK);
    set_handler(m, t, L::SEAT_WRECK_LOOP);
    seat_wreck_loop(m)
}

/// Original: `Patrol_Wreck_0650b8` (`$0650CA`).
pub fn seat_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE);
    gone_if_out(m, t, Some(L::MARGINS));
    m.spend(16);
    Flow::Return
}

/// Exhaust smoke every 4 frames. Original: `Patrol_SpawnChild_0650fe`.
pub fn exhaust(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    m.spend(40);
    let d = if taken(m, right, 4) { 0xFFEC } else { 0x14 };
    m.write_u16(t + L::EXHAUST_DX, d);
    set_handler(m, t, L::EXHAUST_LOOP);
    exhaust_loop(m)
}

/// Original: `Patrol_SpawnChild_0650fe` (`$065118`).
pub fn exhaust_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let go = frame(m) & 3 == 0;
    if taken(m, go, 104) {
        m5_boss::copy_parent(m, t);
        let d = m.read_u16(t + L::EXHAUST_DX);
        add16(m, t + L::X, d);
        let c = child(m, t, L::EXPLOSION_4);
        m.write_u16(c + L::ATTR, 0x4000);
    }
    m.spend(16);
    let go = parent_gone(m, t);
    when(m, t, go, L::EXHAUST_END);
    m.spend(16);
    Flow::Return
}

/// Original: `JmpToScheduler_06515e`.
pub fn finish(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// Explosion, entry `k` (0: `$065166`, 1: `$065174`, 2: `$06517E`, 3:
/// `$065194`). Original: `Patrol_Explode_065166`.
pub fn boom(m: &mut impl Machine, k: u8) -> Flow {
    let t = m.task_register();
    m.spend([30, 20 + 52, 52, 0][usize::from(k)] + 92);
    if k <= 1 {
        sound::play(m, L::SND_BOOM);
    }
    if k == 1 || k == 2 {
        attr_layer(m, t, 0x4000, 0);
    }
    video::release_task_entries(m, t);
    attr_layer(m, t, 0x4000, 0x1C);
    m.write_u32(t + L::ATTACKS, L::NONE);
    explosion::start(m, 5)
}

/// Thrown driver: a fleeing soldier. Original: `Patrol_ToSoldierFlee_0651be`.
pub fn flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    m.write_u16(t + L::VEL_Y, 0x32A);
    m.write_u16(t + L::ACC_Y, 0xFFAF);
    let v = m.read_u16(t + L::VEL_X);
    m.write_u16(t + L::VEL_X, v.wrapping_neg());
    anim::alloc_entry(m, t, L::FLEE_GFX);
    set_handler(m, t, L::FLEE_SOLDIER);
    soldier::spawn_variant(m, 5)
}

/// Muzzle flash. Original: `Patrol_Flash_065414`.
pub fn flash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    attr_layer(m, t, 0xC000, 0x1C);
    anim::start(m, t, L::ANIM_FLASH);
    set_handler(m, t, L::FLASH_LOOP);
    flash_loop(m)
}

/// Original: `Patrol_Flash_065414` (`$06543C`).
pub fn flash_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE);
    gone_if_unseen(m, t);
    m.spend(16);
    Flow::Return
}

// --- Restos ---------------------------------------------------------------------

/// Piece that bounces (or rolls, 1 in 8). Original: `Patrol_Debris_06546a`.
pub fn debris(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    m.write_u16(t + L::BOUNCES, 4);
    attr_layer(m, t, 0x4000, 0x1C);
    anim::alloc_entry(m, t, L::GUNNER_GFX);
    let rolls = rng::next_regs(m) & 7 == 0;
    if branch(m, rolls) {
        return debris_roll(m);
    }
    m.spend(134);
    let i = u32::from(rng::next_regs(m) & 3) * 6;
    let vy = m.read_u16(L::DEBRIS_FLING + i + 4);
    m.write_u16(t + L::VEL_Y, vy);
    let ay = m.read_u16(L::DEBRIS_FLING + i + 2);
    m.write_u16(t + L::ACC_Y, ay);
    let mut vx = m.read_u16(L::DEBRIS_FLING + i);
    let left = m.read_u8(t + L::FACING) & 1 == 0;
    if taken(m, left, 4) {
        vx = vx.wrapping_neg();
    }
    m.write_u16(t + L::VEL_X, vx);
    m.spend(66);
    let r = rng::next_regs(m);
    m.write_u16(t + L::TIMER, (r & 0x1F) + 0x18);
    debris_fly(m)
}

/// Bounces at half speed. Original: `Patrol_DebrisFall_0654ec`.
pub fn debris_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    let v = ((m.read_u16(t + L::VEL_Y) as i16) >> 1) as u16;
    m.write_u16(t + L::VEL_Y, v.wrapping_neg());
    debris_fly(m)
}

/// Original: `Patrol_DebrisFall_0654ec` (`$0654F8`).
fn debris_fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::ANIM_DEBRIS);
    set_handler(m, t, L::DEBRIS_FALL_LOOP);
    debris_fall_loop(m)
}

/// Original: `Patrol_DebrisFall_0654ec` (`$06550A`).
pub fn debris_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let at = at_regs(m);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    when(m, t, go, L::DEBRIS_BOUNCE);
    m.spend(26);
    timer(m, t);
    debris_tail(m)
}

/// Original: `Patrol_DebrisBounce_065522`.
pub fn debris_bounce(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    add16(m, t + L::BOUNCES, 0xFFFF);
    let last = (m.read_u16(t + L::BOUNCES) as i16) < 0;
    if branch(m, last) {
        return debris_roll(m);
    }
    m.spend(64);
    anim::start(m, t, L::ANIM_DEBRIS_BOUNCE);
    set_handler(m, t, L::DEBRIS_BOUNCE_LOOP);
    debris_bounce_loop(m)
}

/// Original: `Patrol_DebrisBounce_065522` (`$06553C`).
pub fn debris_bounce_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = timer(m, t);
    when(m, t, go, L::DEBRIS_FALL);
    m.spend(10);
    debris_tail(m)
}

/// Rolls on the ground (minimum speed `$200`). Original:
/// `Patrol_DebrisBounce_065522` (`$065554`).
pub fn debris_roll(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    let mut v = m.read_u16(t + L::VEL_X);
    manual_icons::stop_motion(m, t);
    let s = v as i16;
    if taken(m, s < 0x200, 8) && taken(m, s > -0x200, 12 + 4) {
        v = if taken(m, s < 0, 4) { 0xFE00 } else { 0x200 };
    }
    m.spend(76);
    m.write_u16(t + L::VEL_X, v);
    anim::start(m, t, L::ANIM_DEBRIS);
    set_handler(m, t, L::DEBRIS_ROLL_LOOP);
    debris_roll_loop(m)
}

/// Original: `Patrol_DebrisBounce_065522` (`$06559E`).
pub fn debris_roll_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    player_ground::move_ground(m, t);
    let go = rng::next_regs(m) & 0xF == 0;
    when(m, t, go, L::DEBRIS_HOP);
    m.spend(16);
    timer(m, t);
    debris_tail(m)
}

/// Original: `$0655BC`.
fn debris_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = m.read_u16(t + L::TIMER) as i16 <= 0;
    when(m, t, go, L::GONE);
    m.spend(16);
    let go = m.read_u16(t + L::X) as i16 <= -0x30;
    when(m, t, go, L::GONE);
    gone_if_unseen(m, t);
    m.spend(16);
    Flow::Return
}

/// Saltito. Original: `Patrol_Stub_0655f4`.
pub fn debris_hop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    m.write_u16(t + L::VEL_Y, 0x2A9);
    m.write_u16(t + L::ACC_Y, 0xFF1D);
    debris_fly(m)
}

/// Animated piece, script `k` (0..4). Original: `Patrol_Register_065604`
/// (`+$00`, `+$10`, `+$20`, `+$30`).
pub fn piece(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 3 { 36 } else { 46 } + 20);
    anim::start(m, t, L::PIECE_ANIMS[k]);
    anim::alloc_entry(m, t, L::DUST_GFX);
    piece_arm(m)
}

/// Original: `Patrol_Register_065604` (`$06564A`).
pub fn piece_arm(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::PIECE_LOOP);
    piece_loop(m)
}

/// Original: `Patrol_Register_065604` (`$065650`).
pub fn piece_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE);
    m.spend(16);
    Flow::Return
}

/// Braking dust. Original: `Scene3Prop_ShellB_065aa4`.
pub fn dust(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    anim::alloc_entry(m, t, L::DUST_GFX);
    m.write_u16(t + L::VEL_Y, 0x20);
    anim::start(m, t, L::ANIM_DUST);
    set_handler(m, t, L::DUST_LOOP);
    dust_loop(m)
}

/// Original: `Scene3Prop_ShellB_065aa4` (`$065AC6`).
pub fn dust_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let at = at_regs(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    let go = anim::step(m, t);
    when(m, t, go, L::GONE);
    gone_if_unseen(m, t);
    m.spend(16);
    Flow::Return
}

// --- Auxiliares -------------------------------------------------------------------

/// Player in range and wait over? Original: `Patrol_PlayerNear_065af4` (C).
pub fn player_near(m: &mut impl Memory, t: u32) -> bool {
    let near = near_and_ready(m, t);
    m.spend(36);
    near
}

fn near_and_ready(m: &mut impl Memory, t: u32) -> bool {
    let x = m.read_u16(t + L::X) as i16;
    m.spend(16);
    if branch(m, x < 0x20) {
        return false;
    }
    m.spend(16);
    if branch(m, x > 0x120) {
        return false;
    }
    m.spend(12);
    let over = m.read_u16(t + L::WAIT) == 0;
    if taken(m, over, 12) {
        m.write_u16(t + L::WAIT, 0);
    } else {
        add16(m, t + L::WAIT, 0xFFFF);
    }
    m.spend(16);
    let parked = m.read_u16(t + L::MOVING) == 0;
    if branch(m, parked) {
        return false;
    }
    m.spend(16);
    let waiting = m.read_u16(t + L::WAIT) as i16 > 0;
    !branch(m, waiting)
}

/// Turns the aim (`+$88`, 0..8) to the player; C = already on target. Original:
/// `Patrol_AimAtPlayer_065b36`.
pub fn aim_at_player(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    let near = pickup::angle_to_nearest(m, t);
    branch(m, near.is_none());
    let Some((a, _)) = near else {
        m.spend(52);
        let v = m.read_u16(t + L::AIM);
        m.write_u16(t + L::AIM, v & 7);
        return false;
    };
    let mut d = u16::from(a);
    m.spend(8);
    if taken(m, d < 0x80, 12) {
        d = 0x100 - d;
    }
    let i = u32::from((d - 0x80) >> 3) * 2;
    m.spend(56);
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    taken(m, right, 20);
    m.spend(34);
    let table = L::AIM_TABLES[usize::from(right)];
    let want = m.read_u16(table + i) as i16;
    let cur = m.read_u16(t + L::AIM) as i16;
    if branch(m, want == cur) {
        m.spend(52);
        m.write_u16(t + L::AIM, cur as u16 & 7);
        return true;
    }
    let step = if taken(m, want > cur, 4) { 1 } else { 0xFFFF };
    m.spend(24);
    let even = frame(m) & 1 == 0;
    if taken(m, even, 12) {
        add16(m, t + L::AIM, step);
    }
    let v = m.read_u16(t + L::AIM);
    m.write_u16(t + L::AIM, v & 7);
    m.spend(52);
    false
}

/// Follows the vehicle, passes its state back and takes its order (returned;
/// `$F` if none). Original: `Patrol_FollowParent_065bb0`.
pub fn follow(m: &mut impl Memory, t: u32) -> u8 {
    m.spend(84);
    let p = m5_boss::copy_parent(m, t);
    let s = m.read_u8(t + L::STATE);
    m.write_u8(p + L::STATE, s);
    let mv = m.read_u16(p + L::MOVING);
    m.write_u16(t + L::MOVING, mv);
    let o = m.read_u8(p + L::ORDER) & 0xF;
    if taken(m, o != L::NO_ORDER, 82 + 20) {
        m.write_u8(p + L::ORDER, L::NO_ORDER);
        m.write_u8(t + L::ORDER, o);
        start_from(m, t, L::ORDER_ANIMS, u32::from(o));
    }
    m.spend(16);
    o
}

/// Reached its X? Original: `Hostage_StepAnim_065c02` (C).
pub fn at_goal(m: &mut impl Memory, t: u32) -> bool {
    m.spend(28);
    let g = m.read_u16(t + L::GOAL_X) as i16;
    let x = m.read_u16(t + L::X) as i16;
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    branch(m, !right);
    m.spend(12);
    let there = !branch(m, if right { g > x } else { g < x });
    m.spend(if there && right { 10 + 36 } else { 36 });
    there
}

/// Limits the speed to `+$82`. Original: `Hostage_StepAnimB_065c30`.
pub fn clamp_speed(m: &mut impl Memory, t: u32) {
    m.spend(28);
    let max = m.read_u16(t + L::MAX_VX) as i16;
    let vx = m.read_u16(t + L::VEL_X) as i16;
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    branch(m, right);
    m.spend(12);
    let over = if right { max <= vx } else { max >= vx };
    if taken(m, over, if right { 24 } else { 34 }) {
        m.write_u16(t + L::VEL_X, max as u16);
        m.write_u16(t + L::ACC_X, 0);
    }
    m.spend(16);
}

/// Vehicles of its class on screen (the higher of the current and new counts).
/// Original: `Hostage_CountRead_065d4a`.
pub fn count_read(m: &mut impl Memory, t: u32) -> u8 {
    m.spend(16);
    let k = kind(m, t);
    let cost = if branch(m, k != 0) { 32 } else { 42 };
    m.spend(cost + 4 + 16);
    let (cur, new) = L::COUNT[k];
    let (a, b) = (m.read_u8(cur), m.read_u8(new));
    if taken(m, (b as i8) > a as i8, 4) { b } else { a }
}

/// Original: `Hostage_CountInc_065d7a`.
pub fn count_inc(m: &mut impl Memory, t: u32) {
    m.spend(48);
    let k = kind(m, t);
    branch(m, k != 0);
    let (_, new) = L::COUNT[k];
    let v = m.read_u8(new);
    m.write_u8(new, v.wrapping_add(1));
}

/// Brakes from top speed. Original: `Hostage_Assert_065d94`.
pub fn brake_from_max(m: &mut impl Memory, t: u32) {
    m.spend(74);
    // Here the original checks it is not 0 with a `trap #15`.
    let d = ((m.read_u16(t + L::MAX_VX) as i16) >> 5) as u16;
    m.write_u16(t + L::ACC_X, d);
}

/// Countdown that blinks for its last 16 frames; returns the end of the script.
/// Original: `Patrol_Timer_065db4`.
pub fn timer(m: &mut impl Machine, t: u32) -> bool {
    m.spend(28);
    add16(m, t + L::TIMER, 0xFFFF);
    let n = m.read_u16(t + L::TIMER);
    let late = (n as i16) <= 0xF;
    if taken(m, late, 20) && branch(m, n & 1 == 0) {
        m.spend(36);
        return false;
    }
    m.spend(32);
    anim::step(m, t)
}

/// Explosion and two pieces of debris. Original: `Patrol_SpawnTriple_065ddc`.
pub fn spawn_triple(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(244);
    attr_layer(m, t, 0x4000, 0);
    let c = child(m, t, L::EXPLOSION_B);
    add16(m, c + L::ATTR, 0xFFFF);
    child(m, t, L::DEBRIS);
    let c = child(m, t, L::DEBRIS);
    let f = m.read_u8(c + L::FACING);
    m.write_u8(c + L::FACING, f ^ 1);
    c
}

/// Muzzle flashes (two if it carries a gunner). Original:
/// `Patrol_SpawnPair_065e30`.
pub fn spawn_pair(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(92);
    let mut c = child(m, t, L::FLASH);
    add16(m, c + L::ATTR, 0xFFFF);
    add16(m, c + L::Y, 0x10);
    let armed = m.read_u8(t + L::GUNNER) == 1;
    if taken(m, armed, 72) {
        c = child(m, t, L::FLASH);
        add16(m, c + L::ATTR, 0xFFFF);
        add16(m, c + L::Y, 8);
    }
    m.spend(16);
    c
}

/// Corpses (or bursts for class 1). Original: `Patrol_SpawnPairPrio_065e6e`.
pub fn spawn_bodies(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(16);
    let burst = m.read_u8(t + L::KIND) == 1;
    let cost = if branch(m, burst) { 112 } else { 76 };
    m.spend(cost);
    let first = if burst {
        child(m, t, L::BURST)
    } else {
        human_death::spawn_corpse(m, t, crate::layout::human_death::CORPSE_A)
    };
    let a = m.read_u16(t + L::ATTR).wrapping_sub(1);
    m.write_u16(first + L::ATTR, a);
    add16(m, first + L::Y, 0x10);
    m.spend(16);
    let armed = m.read_u8(t + L::GUNNER) == 1;
    if !taken(m, armed, if burst { 64 } else { 28 }) {
        return first;
    }
    let c = if burst {
        child(m, t, L::BURST)
    } else {
        human_death::spawn_corpse(m, t, crate::layout::human_death::CORPSE_A)
    };
    add16(m, c + L::Y, 8);
    c
}

/// Group of linked parts `k` (0..5). Original: `Patrol_Register0_065ee8` …
/// `Patrol_Register4_065f18`.
pub fn linked(m: &mut impl Memory, t: u32, k: usize) -> (Option<u32>, u32) {
    m.spend(52);
    spawner::spawn_linked(m, t, L::LINKED[k])
}
