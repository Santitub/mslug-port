//! Guard who charges (Charger): watches his zone (a home column and a radius),
//! walks or runs inside it, plants himself and hits the nearest player, gets
//! angry, and leaves once his attacks run out. And the skirmisher, who only
//! runs forward.
//!
//! Original: `asm/enemies/soldiers/charger_states_04290c.s` and `$0440BC`,
//! `TargetFacingTest_0423AC`, `Charger_TrackTarget_0428C6`,
//! `MeleeGuard_TailDespawn_042576`.

use super::{anim, items, platforms, slug, soldier, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{charger as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn set_facing(m: &mut impl Memory, t: u32, right: bool) {
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, if right { f | 1 } else { f & !1 });
}

/// Speed `v` in his facing.
fn set_speed(m: &mut impl Memory, t: u32, v: u16) {
    let left = m.read_u8(t + L::FACING) & 1 == 0;
    let v = if !taken(m, left, 4) { v } else { v.wrapping_neg() };
    m.write_u16(t + L::VEL_X, v);
}

/// `p · base / 256`, clamped to a byte.
fn scale(m: &mut impl Memory, p: u8, base: u16) -> u8 {
    let v = (u32::from(p) * u32::from(base)) >> 8;
    if taken(m, v >= 0x100, 4) { 0xFF } else { v as u8 }
}

/// Frame physics with the Charger's grounded flag. Original:
/// `Charger_TrackTarget_0428C6`.
fn track(m: &mut impl Machine, t: u32) {
    soldier::physics_flag_bne(m, t, L::GROUNDED);
}

/// Still inside his zone? Original: `Charger_ColumnDeltaTest_042A2A`.
fn in_zone(m: &mut impl Machine, t: u32) -> bool {
    m.spend(40 + 28);
    let x = m.read_u16(t + L::X);
    let (col, _) = anim::screen_to_world(m, x, 0);
    let d = col.wrapping_sub(m.read_u16(t + L::HOME)) as i16;
    taken(m, d < 0, 4);
    d.unsigned_abs() < m.read_u16(t + L::RADIUS)
}

/// Original: `MeleeGuard_TailDespawn_042576`.
pub fn tail_despawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    if items::out_of_view_seen(m, t, Some(L::MARGINS)) {
        m.spend(crate::cycles::BRANCH_NOT_TAKEN + crate::cycles::JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(crate::cycles::BRANCH_TAKEN + crate::cycles::RTS);
    Flow::Return
}

/// End of every state: death and removal.
fn tail(m: &mut impl Machine, t: u32) -> Flow {
    soldier::check_death(m, t);
    tail_despawn(m)
}

/// Setup: ground, sprite, shadow, zone, timers by difficulty, facing the centre
/// of the screen and first state. Original: `Charger_Init_04290C` (and the
/// islands `$0429FC`..`$042A22`).
pub fn init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(396 + 164 + 28 + 20 + 12 + 44);
    // `scc` after `$027F60`, which always returns with C = 0.
    soldier::on_ground(m, t);
    m.write_u8(t + L::GROUNDED, 0xFF);
    m.write_u32(t + L::TARGET, 0);
    m.write_u8(t + L::ANGRY, 0);
    anim::alloc_entry(m, t, L::GFX);
    anim::set_attr(m, t, L::PRIORITY);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::ATTR_SET);
    tasks::spawn(m, L::SHADOW, t);
    let x = m.read_u16(t + L::X);
    let (home, _) = anim::screen_to_world(m, x, 0);
    m.write_u16(t + L::HOME, home);
    let r = u16::from(m.read_u8(t + L::P_RADIUS)) << 3;
    m.write_u16(t + L::RADIUS, r);
    let base = soldier::by_difficulty(m, t, L::TIMER_TABLE);
    let p = m.read_u8(t + L::P_TIMER);
    let v = scale(m, p, base);
    m.write_u8(t + L::TIMER, v);
    let base = soldier::by_difficulty(m, t, L::RELOAD_TABLE);
    let p = m.read_u8(t + L::P_RELOAD);
    let v = scale(m, p, base);
    m.write_u8(t + L::P_RELOAD, v);
    let old = m.read_u8(t + L::GROUNDED);
    let f = soldier::probe(m, t);
    soldier::latch_cycles(m, &f, old);
    m.write_u8(t + L::GROUNDED, if f.in_air { 0 } else { 0xFF });
    let left_half = (m.read_u16(t + L::X) as i16) < L::SCREEN_MID;
    branch(m, !left_half);
    m.spend(if left_half { 26 } else { 16 });
    set_facing(m, t, left_half);
    let next = if !branch(m, r != 0) {
        L::IDLE
    } else {
        m.spend(12);
        let gait = m.read_u8(t + L::GAIT);
        if branch(m, gait != 0) {
            m.spend(4);
            branch(m, gait != 1);
        }
        match gait {
            0 => L::WALK_FAST,
            1 => L::WALK_B,
            _ => L::WALK_A,
        }
    };
    set_handler(m, t, next);
    Flow::Return
}

fn walk(m: &mut impl Machine, t: u32, speed: u16) -> Flow {
    m.spend(16 + 40);
    set_speed(m, t, speed);
    set_handler(m, t, L::WALK_LOOP);
    walk_loop(m)
}

/// Original: `Charger_WalkA_042A44`.
pub fn walk_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(46);
    anim::start(m, t, L::S_WALK_A);
    walk(m, t, L::WALK_SPEED)
}

/// Enfadado. Original: `Charger_WalkB_042A56`.
pub fn walk_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    m.write_u8(t + L::ANGRY, 0xFF);
    anim::start(m, t, L::S_WALK_B);
    walk(m, t, L::WALK_SPEED)
}

/// Original: `Charger_WalkFast_042A6E`.
pub fn walk_fast(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    anim::start(m, t, L::S_WALK_FAST);
    let v = soldier::by_difficulty(m, t, L::SPEED_TABLE);
    walk(m, t, v)
}

/// Walks until he leaves his zone; flinches if hit. Original:
/// `Charger_WalkFast_042A6E+$2E`.
pub fn walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50 + 16 + 26);
    track(m, t);
    anim::step(m, t);
    let go = !in_zone(m, t);
    when(m, t, go, L::IDLE);
    let go = soldier::melee(m, t);
    when(m, t, go, L::HURT);
    tail(m, t)
}

/// Standing in his zone. Original: `Charger_IdleState_042ACC`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 56);
    let angry = m.read_u8(t + L::ANGRY) != 0;
    m.spend(if angry { 36 } else { 46 });
    let s = if branch(m, angry) { L::S_IDLE_ANGRY } else { L::S_IDLE };
    anim::start(m, t, s);
    slug::clear_flags13(m, t);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Turns to the nearest player and attacks when his timer runs out. Original:
/// `Charger_IdleState_042ACC+$34` (with `TargetFacingTest_0423AC`).
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 62 + 12 + 26);
    let (away, p) = super::melee_guard::facing_test(m, t);
    if taken(m, away, 16) {
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f ^ 1);
    }
    m.write_u32(t + L::TARGET, p);
    track(m, t);
    anim::step(m, t);
    let timer = m.read_u8(t + L::TIMER);
    if !branch(m, timer != 0) {
        m.spend(16 + 10);
        let go = m.read_u32(t + L::TARGET) != 0;
        when(m, t, go, L::ATTACK);
    } else {
        m.spend(12);
        m.write_u8(t + L::TIMER, timer - 1);
    }
    let calm = m.read_u8(t + L::ANGRY) == 0;
    if taken(m, calm, 16) {
        let go = soldier::melee(m, t);
        when(m, t, go, L::HURT);
    }
    tail(m, t)
}

fn hurt_start(m: &mut impl Machine, t: u32, next: u32) {
    m.spend(144);
    m.write_u16(t + L::VEL_X, 0);
    anim::start(m, t, L::S_HURT);
    m.write_u32(t + L::ON_HIT, L::HURT_HANDLER);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    set_handler(m, t, next);
}

/// Flinching from a hit. Original: `Charger_HurtState_042B5C`.
pub fn hurt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    hurt_start(m, t, L::HURT_LOOP);
    hurt_loop(m)
}

/// Original: `Charger_HurtState_042B5C+$2C`.
pub fn hurt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34 + 26);
    track(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    tail(m, t)
}

/// Attack: if the attack needs it, he winds up first (and goes on in
/// [`attack_anim`]); with no attacks left, he leaves. Original:
/// `Charger_AttackState_042BA6`.
pub fn attack(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let spent = m.read_u8(t + L::STRIKES) == 0;
    if branch(m, spent) {
        return attack_exit(m);
    }
    let windup = m.read_u8(t + L::STRIKE_KIND) >= L::WINDUP_KIND;
    m.spend(12);
    let angry = m.read_u8(t + L::ANGRY) != 0;
    let calm = !branch(m, angry);
    m.spend(16);
    if calm {
        if taken(m, windup, 26) {
            m.write_u32(t + L::RESUME, L::ATTACK_ANIM);
            return windup_b(m);
        }
    } else if taken(m, !windup, 26) {
        m.write_u32(t + L::RESUME, L::ATTACK_ANIM);
        return windup_a(m);
    }
    attack_anim(m)
}

/// The attack by its type. Original: `Charger_AttackState_042BA6+$40`.
pub fn attack_anim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    let k = usize::from(m.read_u8(t + L::STRIKE_KIND)).min(4);
    // Chain of `bne`: each type costs the branches of those before it.
    m.spend(12);
    for i in 0..4 {
        if !branch(m, k != i) {
            break;
        }
        if i < 3 {
            m.spend(4);
        }
    }
    m.spend([58, 58, 46, 46, 36][k]);
    if k == 1 {
        m.write_u8(t + L::ANGRY, 0xFF);
    }
    anim::start(m, t, L::S_STRIKES[k]);
    if k == 0 {
        m.write_u8(t + L::ANIM_SLOT, L::STRIKE0_SLOT);
    }
    let target = m.read_u32(t + L::TARGET);
    soldier::pose(m, t, target);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::ATTACK_LOOP);
    attack_loop(m)
}

/// When the attack ends, reloads the timer and uses up one attack. Original:
/// `Charger_AttackState_042BA6+$C6`.
pub fn attack_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 34 + 26);
    let timer = m.read_u8(t + L::TIMER);
    if taken(m, timer != 0, 12) {
        m.write_u8(t + L::TIMER, timer - 1);
    }
    track(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 36) {
        let r = m.read_u8(t + L::P_RELOAD);
        m.write_u8(t + L::TIMER, r);
        let n = m.read_u8(t + L::STRIKES).wrapping_sub(1);
        m.write_u8(t + L::STRIKES, n);
        branch(m, n != 0);
        m.spend(if n == 0 { 38 } else { 28 });
        set_handler(m, t, if n == 0 { L::ATTACK_EXIT } else { L::IDLE });
    }
    tail(m, t)
}

/// No attacks left: he leaves (angry, after winding up). Original:
/// `Charger_AttackState_042BA6+$10A`.
pub fn attack_exit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let angry = m.read_u8(t + L::ANGRY) != 0;
    if taken(m, angry, 26) {
        m.write_u32(t + L::RESUME, L::LEAVE);
        return windup_a(m);
    }
    m.spend(8);
    Flow::Goto(L::LEAVE)
}

fn windup(m: &mut impl Machine, script: u32, next: u32, angry: u8) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::start(m, t, script);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, next);
    windup_loop(m, angry)
}

fn windup_loop(m: &mut impl Machine, angry: u8) -> Flow {
    let t = m.task_register();
    // One variant calls with `bsr` and the other with `jsr`.
    m.spend(if angry == 0 { 34 } else { 32 } + 26);
    track(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 40) {
        let r = m.read_u32(t + L::RESUME);
        set_handler(m, t, r);
        m.write_u8(t + L::ANGRY, angry);
    }
    tail(m, t)
}

/// Angry wind-up: calms down at the end. Original: `Charger_WindupA_042CCA`.
pub fn windup_a(m: &mut impl Machine) -> Flow {
    windup(m, L::S_WINDUP_A, L::WINDUP_A_LOOP, 0)
}

/// Original: `Charger_WindupA_042CCA+$16`.
pub fn windup_a_loop(m: &mut impl Machine) -> Flow {
    windup_loop(m, 0)
}

/// Normal wind-up: gets angry at the end. Original: `Charger_WindupB_042D02`.
pub fn windup_b(m: &mut impl Machine) -> Flow {
    windup(m, L::S_WINDUP_B, L::WINDUP_B_LOOP, 0xFF)
}

/// Original: `Charger_WindupB_042D02+$16`.
pub fn windup_b_loop(m: &mut impl Machine) -> Flow {
    windup_loop(m, 0xFF)
}

/// Skirmisher: faces right and starts running. Original:
/// `Skirmisher_Init_042D3C`.
pub fn skirmisher(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    set_facing(m, t, true);
    skirmisher_placed(m)
}

/// Template table entry that does not set the orientation. Original:
/// `Skirmisher_Init_042D3C` (`$042D42`).
pub fn skirmisher_placed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::alloc_entry(m, t, L::GFX);
    soldier::on_ground(m, t);
    m.write_u8(t + L::SK_GROUNDED, 0xFF);
    set_handler(m, t, L::SK_RUN);
    skirmisher_run(m)
}

/// Original: `Skirmisher_Run_042D5C`.
pub fn skirmisher_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 92);
    let v = soldier::by_difficulty(m, t, L::SK_SPEED_TABLE);
    set_speed(m, t, v);
    anim::start(m, t, L::S_WALK_FAST);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::SK_MAIN);
    skirmisher_main(m)
}

fn sk_physics(m: &mut impl Machine, t: u32) {
    m.spend(crate::cycles::JSR);
    platforms::move_with_scene(m, t);
    soldier::physics_body(m, t, L::SK_GROUNDED, true);
}

/// Original: `Skirmisher_Main_042D90`.
pub fn skirmisher_main(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 42);
    sk_physics(m, t);
    let go = soldier::melee(m, t);
    when(m, t, go, L::SK_HURT);
    anim::step(m, t);
    tail(m, t)
}

/// Original: `Skirmisher_Hurt_042DFA`.
pub fn skirmisher_hurt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    hurt_start(m, t, L::SK_HURT_LOOP);
    skirmisher_hurt_loop(m)
}

/// Original: `Skirmisher_Hurt_042DFA+$2C`.
pub fn skirmisher_hurt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 26);
    sk_physics(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::SK_RUN);
    tail(m, t)
}
