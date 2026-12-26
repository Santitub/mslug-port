//! Close-combat guard: two variants with their templates. Keeps watch from its
//! place with a shadow; when the player comes near its area it "wakes up",
//! turns to the nearest player and, once the cooldown is over, goes for them
//! (approach); if they are on top of it, backs off. When its lifetime ends goes
//! to its variant's exit routine. Original: `TargetFacingTest_0423AC`,
//! `MeleeGuard_*` (`$0423EC`–`$0427F8`,
//! `asm/enemies/soldiers/melee_guard_0422ea.s`).

use super::{anim, charger, pickup, platforms, soldier, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{melee_guard as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Is its back to the nearest player? Also returns the player (0 if none; then
/// `false`). Original: `TargetFacingTest_0423AC` (C).
pub fn facing_test(m: &mut impl Memory, t: u32) -> (bool, u32) {
    m.spend(20 + 36);
    let (_, p) = soldier::nearest_player(m, t);
    branch(m, p.is_some());
    let Some(p) = p else { return (false, 0) };
    let left = (m.read_u16(p + L::X).wrapping_sub(m.read_u16(t + L::X)) as i16) < 0;
    let f = m.read_u8(t + L::FACING) & 1 != 0;
    m.spend(52);
    branch(m, f != left);
    (f == left, p)
}

/// Physics of the frame and "on ground" flag (only with tracking active).
/// Original: `MeleeGuard_TrackTarget_0423EC`.
pub fn track(m: &mut impl Machine, t: u32) {
    m.spend(28 + 16);
    platforms::move_with_scene(m, t);
    let on = m.read_u8(t + L::TRACKING) != 0;
    if !taken(m, on, 16) {
        return;
    }
    let old = m.read_u8(t + L::GROUNDED);
    let f = soldier::probe(m, t);
    soldier::latch_cycles(m, &f, old);
    m.spend(12);
    let latch = if f.in_air { 0 } else { 0xFF };
    m.write_u8(t + L::GROUNDED, latch);
    if taken(m, latch == 0, 28) {
        let landed = soldier::fall(m, t);
        m.write_u8(t + L::GROUNDED, if landed { 0xFF } else { 0 });
    }
}

/// Wakes up when the player enters its area; after that lowers the cooldown and
/// the lifetime. Original: `MeleeGuard_EngageAndTimers_042436`.
pub fn engage(m: &mut impl Memory, t: u32) {
    m.spend(12 + 16);
    let awake = m.read_u8(t + L::AWAKE) != 0;
    if !branch(m, awake) {
        m.spend(52 + 10);
        let reach = L::ZONE_EDGE.wrapping_sub(u16::from(m.read_u8(t + L::P_ZONE)) << 3);
        let near = reach.wrapping_sub(m.read_u16(t + L::X)) as i16 >= 0;
        if taken(m, near, 12) {
            m.write_u8(t + L::AWAKE, 1);
        }
        return;
    }
    for f in [L::COOLDOWN, L::LIFE] {
        let v = m.read_u16(t + f);
        m.spend(12);
        if taken(m, v != 0, 16) {
            m.write_u16(t + f, v - 1);
        }
    }
}

/// With the cooldown over, on screen and with a target, goes for it. Original:
/// `MeleeGuard_MeleeGate_04247C`.
pub fn gate(m: &mut impl Memory, t: u32) {
    m.spend(12 + 16);
    let busy = m.read_u16(t + L::COOLDOWN) != 0;
    if branch(m, busy) {
        return;
    }
    m.spend(28);
    let out = m.read_u16(t + L::X).wrapping_sub(L::VIEW_X.0) >= L::VIEW_X.1;
    if branch(m, out) {
        return;
    }
    m.spend(16);
    let alone = m.read_u32(t + L::TARGET) == 0;
    if branch(m, alone) {
        return;
    }
    m.spend(48);
    let p = m.read_u8(t + L::P_ATTACK);
    m.write_u8(t + L::ATTACK_TIMER, p);
    set_handler(m, t, L::APPROACH);
}

/// Is the nearest player (in X) on top of it? Also returns the player looked
/// at. Original: `MeleeGuard_MeleeRange_042512` (C).
pub fn melee_range(m: &mut impl Memory, t: u32) -> (bool, u32) {
    m.spend(72 + 16);
    let p = pickup::nearest_player_x(m, t).unwrap_or(crate::layout::PLAYER_ENTITY[1]);
    let dx = m.read_u16(p + L::X).wrapping_sub(m.read_u16(t + L::X));
    let dy = m.read_u16(p + L::Y).wrapping_sub(m.read_u16(t + L::Y));
    taken(m, dy < L::MELEE_BOX.1, 16);
    (dy < L::MELEE_BOX.1 && dx.wrapping_add(L::MELEE_BOX.0) < L::MELEE_BOX.0 * 2, p)
}

/// Variant A: every 32 frames turns to the player and picks the attack by the
/// vertical distance; if they are on top of it, backs off; if someone has
/// recently fallen nearby, leaves. Original: `MeleeGuard_Think_0424AA`.
pub fn think(m: &mut impl Machine, t: u32) {
    m.spend(24 + 18 + 16 + 16);
    let turn = m.read_u8(L::FRAME) & L::THINK_MASK == 0;
    if taken(m, turn, 16 + 20) {
        let (away, p) = facing_test(m, t);
        if taken(m, away, 16) {
            let f = m.read_u8(t + L::FACING);
            m.write_u8(t + L::FACING, f ^ 1);
        }
        m.write_u32(t + L::TARGET, p);
        if taken(m, p != 0, 32) {
            let dy = m.read_u16(t + L::Y).wrapping_sub(m.read_u16(p + L::Y)) as i16;
            let far = branch(m, dy >= L::NEAR_DY);
            m.spend(if far { 12 } else { 22 });
            m.write_u8(t + L::ATTACK, if far { L::ATTACK_FAR } else { L::ATTACK_NEAR });
        }
    }
    let go = melee_range(m, t).0;
    when(m, t, go, L::RETREAT);
    let ring = soldier::ring_near(m, t).is_some();
    if taken(m, ring, 32) {
        set_handler(m, t, L::EXIT_A);
    }
}

/// Variant B: attack script by whether it faces the player. Original:
/// `MeleeGuard_FaceSelect_04253A`.
pub fn face_select(m: &mut impl Memory, t: u32) {
    m.spend(16 + 32);
    let (away, p) = facing_test(m, t);
    branch(m, away);
    m.spend(if away { 28 } else { 38 });
    let (script, attack) = L::FACE_ATTACK[usize::from(away)];
    m.write_u32(t + L::ALT_SCRIPT, script);
    m.write_u8(t + L::ATTACK, attack);
    m.write_u32(t + L::TARGET, p);
}

/// Out of lifetime, goes to its exit routine. Original:
/// `MeleeGuard_TimerHandoff_042568`.
pub fn handoff(m: &mut impl Memory, t: u32) {
    m.spend(12 + 16);
    let over = m.read_u16(t + L::LIFE) == 0;
    if taken(m, over, 24) {
        let h = m.read_u32(t + L::EXIT);
        set_handler(m, t, h);
    }
}

fn tail(m: &mut impl Machine, t: u32) -> Flow {
    soldier::check_death(m, t);
    charger::tail_despawn(m)
}

/// `table · p / 256` (from the table by difficulty).
fn by_difficulty_scaled(m: &mut impl Memory, t: u32, table: u32, p: u8) -> u32 {
    let base = soldier::by_difficulty(m, t, table);
    (u32::from(base) * u32::from(p)) >> 8
}

/// Setup of variant `v` (0 = A, 1 = B): templates, shadow, sprite, cooldown,
/// attack and life by difficulty. Original: `MeleeGuard_Handler_04258E` /
/// `MeleeGuard_HandlerB_0425B6`.
pub fn start(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(82 + 124 + 164 + 28 + 64);
    let k = L::VARIANTS[v];
    m.write_u8(t + L::VARIANT, v as u8);
    m.write_u32(t + L::BASE_SCRIPT, k.0);
    m.write_u32(t + L::ALT_SCRIPT, k.1);
    m.write_u8(t + L::TRACKING, k.2);
    m.write_u32(t + L::EXIT, k.3);
    tasks::spawn(m, L::SHADOW, t);
    anim::alloc_entry(m, t, L::GFX);
    // `scc` after `$027F60`, which always returns with C = 0.
    soldier::on_ground(m, t);
    m.write_u8(t + L::GROUNDED, 0xFF);
    m.write_u8(t + L::AWAKE, 0);
    m.write_u8(t + L::ATTACK, L::ATTACK_NEAR);
    let p = m.read_u8(t + L::P_COOLDOWN);
    branch(m, p != 0);
    m.spend(if p != 0 { 142 } else { 14 });
    let cool = if p == 0 { 0xFFFF } else { by_difficulty_scaled(m, t, L::COOLDOWN_TABLE, p) as u16 };
    m.write_u16(t + L::COOLDOWN, cool);
    let p = m.read_u8(t + L::P_ATTACK);
    let a = by_difficulty_scaled(m, t, L::ATTACK_TABLE, p);
    taken(m, a >= 0x100, 4);
    m.write_u8(t + L::P_ATTACK, if a >= 0x100 { 0xFF } else { a as u8 });
    let p = m.read_u8(t + L::P_LIFE);
    branch(m, p != 0);
    m.spend(if p != 0 { 18 } else { 14 });
    m.write_u16(t + L::LIFE, if p == 0 { 0xFFFF } else { u16::from(p) << 6 });
    anim::set_attr(m, t, L::ATTR_INIT);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::ATTR_SET);
    reapply_base(m)
}

/// Goes back to the base script. Original: `MeleeGuard_ReapplyBase_042682`.
pub fn reapply_base(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    let s = m.read_u32(t + L::BASE_SCRIPT);
    anim::start(m, t, s);
    set_handler(m, t, L::RUN);
    run(m)
}

/// Guard loop. Original: `MeleeGuard_Handler_04258E+$104`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72 + 62);
    engage(m, t);
    track(m, t);
    anim::step(m, t);
    let b = m.read_u8(t + L::VARIANT) != 0;
    if !branch(m, b) {
        m.spend(30 + 10);
        think(m, t);
        let go = m.read_u8(t + L::GROUNDED) == 0;
        when(m, t, go, L::IDLE);
    } else {
        m.spend(18);
        face_select(m, t);
    }
    gate(m, t);
    handoff(m, t);
    tail(m, t)
}

/// Airborne: waits until on ground. Original: `MeleeGuard_IdleState_0426D8`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_IDLE);
    set_handler(m, t, L::IDLE_RUN);
    idle_run(m)
}

/// Original: `MeleeGuard_IdleState_0426D8+$12`.
pub fn idle_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34 + 26);
    track(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 12) {
        let go = m.read_u8(t + L::GROUNDED) != 0;
        when(m, t, go, L::RECOVER);
    }
    tail(m, t)
}

/// Recovers on touching ground. Original: `MeleeGuard_RecoverState_042710`.
pub fn recover(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_RECOVER);
    set_handler(m, t, L::RECOVER_RUN);
    recover_run(m)
}

/// Original: `MeleeGuard_RecoverState_042710+$12`.
pub fn recover_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34 + 26);
    track(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::REAPPLY);
    tail(m, t)
}

/// Goes in with the chosen attack. Original: `MeleeGuard_ApproachState_042740`.
pub fn approach(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    let a = m.read_u8(t + L::ATTACK);
    m.write_u8(t + L::ANIM_SLOT, a);
    let s = m.read_u32(t + L::ALT_SCRIPT);
    anim::start(m, t, s);
    set_handler(m, t, L::APPROACH_RUN);
    approach_run(m)
}

/// Original: `MeleeGuard_ApproachState_042740+$16`.
pub fn approach_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 20 + 50);
    engage(m, t);
    track(m, t);
    let (go, hi) = anim::step_left(m, t);
    when(m, t, go, L::REAPPLY);
    // The original compares the low word of `d0` after loading only the
    // variant's byte: the high byte is what the animation left.
    let first = hi | m.read_u8(t + L::VARIANT) == 0;
    if first {
        m.spend(8 + 18);
    }
    let go = first && melee_range(m, t).0;
    when(m, t, go, L::RETREAT);
    tail(m, t)
}

/// Backs off while they are on top of it. Original:
/// `MeleeGuard_RetreatState_042794`.
pub fn retreat(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_RETREAT);
    set_handler(m, t, L::RETREAT_RUN);
    retreat_run(m)
}

/// Original: `MeleeGuard_RetreatState_042794+$12`.
pub fn retreat_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 50);
    track(m, t);
    anim::step(m, t);
    let go = !melee_range(m, t).0;
    when(m, t, go, L::REAPPLY);
    tail(m, t)
}

/// Becomes a normal soldier (sprite and his setup routine). Original:
/// `MeleeGuard_DeathToExtern_0427CA`.
pub fn to_soldier(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    anim::alloc_entry(m, t, L::GFX);
    anim::set_attr(m, t, L::ATTR_INIT);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::ATTR_SET);
    platforms::move_with_scene(m, t);
    set_handler(m, t, L::SOLDIER);
    Flow::Return
}
