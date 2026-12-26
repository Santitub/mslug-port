//! Parts of the miniboss's scenery: debris that floats in (in a straight line,
//! in hops or swaying), the target that breaks a row of the scenery, ornaments,
//! the fleeing soldier with three damage phases who falls on dying, the sentry
//! who crouches when hit, armoured ornaments and the tower that releases its
//! pieces with its flag. Includes the calls from scripts `$083262`–`$0832B6`
//! and the setups `Boss_RandomDropSpawn_085fb0`, `Boss_SineBob_086050`,
//! `Boss_SpawnGuardList_086076` and `Entity_TickIfState2_0863be`. Original:
//! `asm/enemies/bosses/miniboss_module_083262.s` (`TaskHandler_0832ec` …
//! `TaskHandler_083b92`).

use super::{anim, fort, hits, items, manual_icons, motion, platforms, rng, score, scroll, slug, sound, spawner, tasks,
            trig};
use crate::layout::{miniboss_stage as L, task as T};
use crate::mem::{Flow, Machine, Memory};

use super::tasks::when;
use crate::cycles::{branch, taken};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn no_shrink(m: &mut impl Memory, t: u32) {
    m.write_u8(t + L::SHRINK_H, L::FULL);
    m.write_u8(t + L::SHRINK_V, L::FULL);
    m.write_u8(t + L::FLIP, 0);
}

fn place(m: &mut impl Memory, t: u32) {
    let rec = m.read_u32(t + 0x3C);
    fort::place_from_record(m, t, rec);
}

fn flipped(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FLIP) & 1 != 0
}

fn set_flip(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::FLIP) | 1;
    m.write_u8(t + L::FLIP, f);
}

fn add_w(m: &mut impl Memory, a: u32, v: u16) {
    let x = m.read_u16(a).wrapping_add(v);
    m.write_u16(a, x);
}

fn regs_at(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

fn probe(m: &mut impl Machine, t: u32) -> bool {
    let at = regs_at(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at))
}

fn hit_with_sound(m: &mut impl Memory, t: u32) -> bool {
    let hit = fort::hit_side(m, t).is_some();
    if !taken(m, hit, 52) {
        return false;
    }
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    let f = m.read_u8(t + L::FLAGS_13) & !(1 << 3);
    m.write_u8(t + L::FLAGS_13, f);
    true
}

fn leave_if_off(m: &mut impl Machine, t: u32) -> Flow {
    let off = fort::off_left(m, t);
    if taken(m, off, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

fn leave_if_out(m: &mut impl Machine, t: u32) -> Flow {
    let off = items::out_of_view(m, t, None);
    if taken(m, off, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

// ---------------------------------------------------------------------------
// Calls from scripts and setups.

/// Installs list `$2E5ACA`. Original: `LeaList_083262`.
pub fn script_list(m: &mut impl Memory, t: u32) {
    m.spend(52);
    spawner::install(m, t, L::SCRIPT_LIST);
}

/// Palette 4 without blinking, and the parent to state `$77`. Original:
/// `Sub_00083270`.
pub fn script_parent_state(m: &mut impl Memory, t: u32) {
    m.spend(76);
    m.write_u8(L::PALETTE_STATE, L::PALETTE_VALUE);
    m.write_u8(L::BLINK_FLAG, 0);
    let p = m.read_u32(t + L::PARENT);
    m.write_u8(p + L::STATE, L::PARENT_STATE);
}

/// Two lists and a sound. Original: `Sub_0008328C`.
pub fn script_lists(m: &mut impl Memory, t: u32) {
    m.spend(140);
    spawner::install(m, t, L::SCRIPT_LISTS.0);
    spawner::install(m, t, L::SCRIPT_LISTS.1);
    sound::play(m, L::SND_SCRIPT);
}

/// Attacks by `+$5C` (signed index). Original: `Sub_000832B6`.
pub fn script_attacks(m: &mut impl Memory, t: u32) {
    m.spend(104);
    let k = m.read_u16(t + L::ATTACK_INDEX) << 2;
    let list = m.read_u32(L::ATTACK_TABLE.wrapping_add(k as i16 as u32));
    m.write_u32(t + L::ATTACKS, list);
    slug::clear_flags13(m, t);
}

/// With `+$21` = 2, runs its attack list. Original:
/// `Entity_TickIfState2_0863be`.
pub fn tick_if_state2(m: &mut impl Memory, t: u32) {
    m.spend(32);
    let on = m.read_u8(t + L::INDEX) == 2;
    if taken(m, on, 32) {
        slug::clear_flags13(m, t);
        hits::run_attack_list(m, t);
    }
}

/// Sways up and down. Original: `Boss_SineBob_086050`.
pub fn sine_bob(m: &mut impl Machine, t: u32) {
    m.spend(108);
    let a = m.read_u16(t + L::ANGLE).wrapping_add(L::BOB_STEP) & 0xFF;
    m.write_u16(t + L::ANGLE, a);
    let (_, s) = trig::polar(m, a, L::BOB_RADIUS);
    m.write_u16(t + L::VEL_Y, s as u16);
    probe(m, t);
}

/// One time in 8, drops 1–2 POWs spread out. Original:
/// `Boss_RandomDropSpawn_085fb0`.
pub fn random_drop(m: &mut impl Memory, t: u32) {
    m.spend(40);
    let go = rng::next(m).0 & 7 == 0;
    if !taken(m, go, 28 + 18) {
        return;
    }
    let n = rng::below(m, 2).0 + 1;
    for _ in 0..n {
        m.spend(8 + 8 + 132 + 70);
        let c = tasks::spawn(m, L::DROP, t);
        fort::place_child(m, t, c);
        m.write_u16(c + L::Y, L::DROP_Y);
        let d = rng::below(m, L::DROP_SPREAD).0;
        let d = if taken(m, d & 1 != 0, 4) { d.wrapping_neg() } else { d };
        add_w(m, c + L::X, d);
    }
}

/// Tower pieces by the mission's list. Original: `Boss_SpawnGuardList_086076`.
pub fn spawn_pieces(m: &mut impl Memory, t: u32) {
    m.spend(60);
    let other = m.read_u8(L::MISSION) == L::PIECE_LIST_MISSION;
    let list = if taken(m, other, 20) { L::PIECE_LISTS.1 } else { L::PIECE_LISTS.0 };
    let mut e = list;
    loop {
        m.spend(276);
        let (c, _) = tasks::spawn_last(m, L::PIECE, t);
        anim::copy_sprite_pos(m, t, c);
        let dx = m.read_u16(e);
        add_w(m, c + L::X, dx);
        let dy = m.read_u16(e + 2);
        add_w(m, c + L::Y, dy);
        let a = m.read_u16(e + 4);
        m.write_u16(c + L::ATTR, a);
        let i = m.read_u8(e + 6);
        m.write_u8(c + L::INDEX, i);
        let f = m.read_u8(c + L::FLIP) | m.read_u8(e + 7);
        m.write_u8(c + L::FLIP, f);
        e += 8;
        let end = m.read_u16(e) == L::LIST_END;
        if !branch(m, !end) {
            break;
        }
    }
}

// ---------------------------------------------------------------------------
// Debris that floats in.

/// Common setup: faces the centre of the screen. Returns the speed.
fn drift_init(m: &mut impl Machine, t: u32) -> u16 {
    m.spend(104);
    anim::alloc_entry(m, t, L::DRIFT_GFX);
    no_shrink(m, t);
    m.write_u16(t + L::ATTR, 0);
    manual_icons::stop_motion(m, t);
    let right = m.read_u16(t + L::X) as i16 >= L::DRIFT_MID_X;
    if taken(m, right, 20) {
        set_flip(m, t);
        return L::DRIFT_SPEED.wrapping_neg();
    }
    L::DRIFT_SPEED
}

/// In a straight line. Original: `TaskHandler_0832ec`.
pub fn drift(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    let v = drift_init(m, t);
    m.write_u16(t + L::VEL_X, v);
    m.write_u32(t + L::HITBOX, L::NONE);
    anim::start(m, t, L::DRIFT_SCRIPT);
    set_handler(m, t, L::DRIFT_RUN);
    drift_run(m)
}

/// Original: `TaskHandler_0832ec+$5C`.
pub fn drift_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    probe(m, t);
    anim::step(m, t);
    leave_if_out(m, t)
}

/// Still, with random hops. Original: `TaskHandler_08336c`.
pub fn jitter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(208);
    anim::alloc_entry(m, t, L::DRIFT_GFX);
    no_shrink(m, t);
    m.write_u16(t + L::ATTR, 0);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::TIMER, 0);
    let right = m.read_u16(t + L::X) as i16 >= L::DRIFT_MID_X;
    if taken(m, right, 16) {
        set_flip(m, t);
    }
    anim::start(m, t, L::DRIFT_SCRIPT);
    m.write_u32(t + L::HITBOX, L::NONE);
    set_handler(m, t, L::JITTER_RUN);
    jitter_run(m)
}

/// On 2 of every 4 frames, 1 in 16 hops up to `$50` pixels in its facing.
/// Original: `TaskHandler_08336c+$58`.
pub fn jitter_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_add(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n & 2 != 0, 32) && {
        let jump = rng::next(m).0 & 0xF == 0;
        taken(m, jump, 36 + 12)
    } {
        let d = rng::below(m, L::JITTER_RANGE).0;
        let left = flipped(m, t);
        let d = if taken(m, left, 4) { d.wrapping_neg() } else { d };
        add_w(m, t + L::X, d);
    }
    leave_if_out(m, t)
}

/// Swaying. Original: `TaskHandler_083426`.
pub fn bob(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    let v = drift_init(m, t);
    m.write_u16(t + L::VEL_X, v);
    anim::start(m, t, L::DRIFT_SCRIPT);
    m.write_u32(t + L::HITBOX, L::NONE);
    set_handler(m, t, L::BOB_RUN);
    bob_run(m)
}

/// Original: `TaskHandler_083426+$5C`.
pub fn bob_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    sine_bob(m, t);
    anim::step(m, t);
    leave_if_out(m, t)
}

// ---------------------------------------------------------------------------
// Target and ornament.

/// Original: `TaskHandler_0834a4`.
pub fn target(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    place(m, t);
    anim::alloc_entry(m, t, L::TARGET_GFX);
    m.write_u16(t + L::MARGIN, L::TARGET_MARGIN);
    no_shrink(m, t);
    m.write_u16(t + L::HP, L::TARGET_HP);
    anim::start(m, t, L::TARGET_SCRIPT);
    set_handler(m, t, L::TARGET_RUN);
    target_run(m)
}

/// On breaking, breaks its row of the scenery. Original:
/// `TaskHandler_0834a4+$44`.
pub fn target_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    m.write_u8(L::PHASE, 0);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hit_with_sound(m, t);
    let dead = fort::dead(m, t);
    if taken(m, dead, 84) {
        scroll::blit_cells(m, t, L::TARGET_CELLS);
        sound::play(m, L::SND_TARGET);
        set_handler(m, t, L::TARGET_DEAD);
    }
    leave_if_off(m, t)
}

/// Original: `TaskHandler_08354e`.
pub fn target_dead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    score::award_attacker(m, t, L::TARGET_POINTS);
    m.write_u32(t + L::HITBOX, L::NONE);
    anim::start(m, t, L::TARGET_DEAD_SCRIPT);
    set_handler(m, t, L::TARGET_DEAD_RUN);
    target_dead_run(m)
}

/// Ends when the animation does. Original: `TaskHandler_08354e+$26`.
pub fn target_dead_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let ended = anim::step(m, t);
    if branch(m, ended) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    leave_if_off(m, t)
}

/// Original: `TaskHandler_083596`.
pub fn prop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    place(m, t);
    anim::alloc_entry(m, t, L::PROP_GFX);
    m.write_u16(t + L::MARGIN, L::TARGET_MARGIN);
    no_shrink(m, t);
    anim::start(m, t, L::PROP_SCRIPT);
    set_handler(m, t, L::PROP_RUN);
    still_run(m)
}

/// Only animates until it leaves. Original: `TaskHandler_083596+$3E` (and the
/// loops of `$083A36`/`$083AA4`).
pub fn still_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    leave_if_off(m, t)
}

// ---------------------------------------------------------------------------
// Fleeing soldier.

/// Variant 0. Original: `TaskHandler_0835f2`.
pub fn runner(m: &mut impl Machine) -> Flow {
    runner_k(m, 0)
}

/// Variant 1. Original: `TaskHandler_083612`.
pub fn runner_b(m: &mut impl Machine) -> Flow {
    runner_k(m, 1)
}

/// Variant 2 (with attacks). Original: `TaskHandler_083632`.
pub fn runner_c(m: &mut impl Machine) -> Flow {
    runner_k(m, 2)
}

fn runner_k(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 2 { 80 } else { 90 });
    place(m, t);
    m.write_u8(t + L::INDEX, k as u8);
    anim::start(m, t, L::RUNNER_SCRIPTS[k]);
    runner_common(m, t)
}

/// The record's margin holds the mirroring (low byte) and `+$20` (high).
/// Original: `TaskCont_08364e`.
fn runner_common(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(242);
    anim::alloc_entry(m, t, L::RUNNER_GFX);
    let d = m.read_u16(t + L::MARGIN);
    m.write_u8(t + L::FLIP, d as u8);
    m.write_u8(t + L::STATE, (d >> 8) as u8);
    m.write_u16(t + L::MARGIN, L::TARGET_MARGIN);
    m.write_u8(t + L::SHRINK_H, L::FULL);
    m.write_u8(t + L::SHRINK_V, L::FULL);
    m.write_u16(t + L::HP, L::RUNNER_HP);
    m.write_u16(t + L::ATTR, L::RUNNER_ATTR);
    manual_icons::stop_motion(m, t);
    probe(m, t);
    let left = flipped(m, t);
    if taken(m, left, 16) {
        add_w(m, t + L::X, L::RUNNER_FLIP_DX);
    }
    let armed = m.read_u8(t + L::INDEX) == 2;
    if taken(m, armed, 52) {
        m.write_u32(t + L::ATTACKS, L::RUNNER_ATTACKS);
        slug::clear_flags13(m, t);
    }
    set_handler(m, t, L::RUNNER_RUN);
    runner_run(m)
}

fn runner_tick(m: &mut impl Machine, t: u32) {
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    tick_if_state2(m, t);
    hit_with_sound(m, t);
}

fn runner_until(m: &mut impl Machine, hp: i16, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(96);
    runner_tick(m, t);
    let go = m.read_u16(t + L::HP) as i16 <= hp;
    when(m, t, go, next);
    leave_if_off(m, t)
}

/// Original: `TaskCont_08364e+$78`.
pub fn runner_run(m: &mut impl Machine) -> Flow {
    runner_until(m, L::RUNNER_HURT_HP, L::RUNNER_HURT)
}

fn runner_scripts(m: &mut impl Machine, t: u32, (a, b): (u32, u32)) {
    anim::start(m, t, a);
    let second = m.read_u8(t + L::INDEX) != 0;
    if taken(m, second, 36) {
        anim::start(m, t, b);
    }
}

/// Hurt. Original: `TaskHandler_083714`.
pub fn runner_hurt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    runner_scripts(m, t, L::RUNNER_HURT_SCRIPTS);
    set_handler(m, t, L::RUNNER_HURT_RUN);
    runner_hurt_run(m)
}

/// Original: `TaskHandler_083714+$28`.
pub fn runner_hurt_run(m: &mut impl Machine) -> Flow {
    runner_until(m, L::RUNNER_WOUNDED_HP, L::RUNNER_WOUNDED)
}

/// Malherido. Original: `TaskHandler_08378a`.
pub fn runner_wounded(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    runner_scripts(m, t, L::RUNNER_WOUNDED_SCRIPTS);
    set_handler(m, t, L::RUNNER_WOUNDED_RUN);
    runner_wounded_run(m)
}

/// Original: `TaskHandler_08378a+$28`.
pub fn runner_wounded_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    runner_tick(m, t);
    let go = fort::dead(m, t);
    when(m, t, go, L::RUNNER_DEAD);
    leave_if_off(m, t)
}

/// Dead: points, loot, gap in the scenery and falls backwards. Original:
/// `TaskHandler_083800`.
pub fn runner_dead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(436);
    platforms::move_with_scene(m, t);
    score::award_attacker(m, t, L::RUNNER_POINTS);
    random_drop(m, t);
    m.write_u32(t + L::ATTACKS, L::NONE);
    slug::clear_flags13(m, t);
    m.write_u32(t + L::HITBOX, L::NONE);
    let second = m.read_u8(t + L::INDEX) != 0;
    let high = m.read_u16(t + L::Y) as i16 <= L::RUNNER_LOW_Y;
    if taken(m, high, 52) {
        let list = if taken(m, second, 20) { L::RUNNER_SPLASH.1 } else { L::RUNNER_SPLASH.0 };
        spawner::install(m, t, list);
    }
    anim::start(m, t, L::RUNNER_DEAD_SCRIPTS.0);
    let mut cells = L::RUNNER_DEAD_CELLS.0;
    if taken(m, second, 56) {
        anim::start(m, t, L::RUNNER_DEAD_SCRIPTS.1);
        cells = L::RUNNER_DEAD_CELLS.1;
    }
    let x = m.read_u16(t + L::X);
    let left = flipped(m, t);
    if taken(m, left, 16) {
        m.write_u16(t + L::X, x.wrapping_sub(L::RUNNER_CELLS_DX));
    }
    let hole = m.read_u8(t + L::STATE) != L::RUNNER_NO_CELLS;
    if taken(m, hole, 16) {
        scroll::blit_cells(m, t, cells);
    }
    m.write_u16(t + L::X, x);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::ACCEL_Y, L::RUNNER_FALL_ACCEL);
    let v = if taken(m, left, 4) { L::RUNNER_FALL_VX.wrapping_neg() } else { L::RUNNER_FALL_VX };
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::TIMER, L::RUNNER_FALL_TIME);
    // `jsr $5E722`.
    m.spend(28);
    m.write_u8(t + L::STUN, L::RUNNER_STUN);
    set_handler(m, t, L::RUNNER_FALL_RUN);
    runner_fall_run(m)
}

/// Original: `TaskHandler_083800+$E6`.
pub fn runner_fall_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    let cry = m.read_u16(t + L::TIMER) == L::RUNNER_SOUND_AT;
    if taken(m, cry, 20) {
        sound::play(m, L::SND_RUNNER_FALL);
    }
    probe(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let go = n == 0;
    when(m, t, go, L::RUNNER_GONE);
    leave_if_off(m, t)
}

/// Original: `TaskHandler_083926`.
pub fn runner_gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    spawner::install(m, t, L::RUNNER_GONE_LIST);
    m.write_u16(t + L::TIMER, L::RUNNER_GONE_TIME);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, L::RUNNER_GONE_RUN);
    runner_gone_run(m)
}

/// Original: `TaskHandler_083926+$1E`.
pub fn runner_gone_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    probe(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if branch(m, n == 0) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    leave_if_off(m, t)
}

// ---------------------------------------------------------------------------
// Sentry.

/// Original: `TaskHandler_08396a`.
pub fn sentry_init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    place(m, t);
    anim::alloc_entry(m, t, L::SENTRY_GFX);
    m.write_u16(t + L::MARGIN, L::SENTRY_MARGIN);
    no_shrink(m, t);
    anim::start(m, t, L::SENTRY_SCRIPT);
    sentry(m)
}

/// Original: `TaskHandler_0839a2`.
pub fn sentry(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    let f = m.read_u8(t + L::FLAGS_13) & !(1 << 3);
    m.write_u8(t + L::FLAGS_13, f);
    set_handler(m, t, L::SENTRY_RUN);
    sentry_run(m)
}

/// Blinks; one hit makes him crouch. Original: `TaskHandler_0839a2+$C`.
pub fn sentry_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    platforms::move_with_scene(m, t);
    m.write_u8(t + L::BLINK, 1);
    anim::step(m, t);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::SENTRY_DUCK);
    leave_if_off(m, t)
}

/// Agachado `$23`–`$2C` frames. Original: `TaskHandler_0839e2`.
pub fn sentry_duck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    sound::play(m, L::SND_SENTRY);
    m.write_u8(t + L::BLINK, 0);
    let (n, base) = L::SENTRY_DUCK_TIME;
    let d = rng::below(m, n).0.wrapping_add(base);
    m.write_u16(t + L::TIMER, d);
    set_handler(m, t, L::SENTRY_DUCK_RUN);
    sentry_duck_run(m)
}

/// Original: `TaskHandler_0839e2+$28`.
pub fn sentry_duck_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let go = n == 0;
    when(m, t, go, L::SENTRY);
    leave_if_off(m, t)
}

// ---------------------------------------------------------------------------
// Armoured ornaments, tower and flag.

fn plate(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(208);
    place(m, t);
    anim::alloc_entry(m, t, L::PLATE_GFX[k]);
    m.write_u16(t + L::MARGIN, 0);
    no_shrink(m, t);
    m.write_u16(t + L::ATTR, L::RUNNER_ATTR);
    manual_icons::stop_motion(m, t);
    probe(m, t);
    anim::start(m, t, L::PLATE_SCRIPTS[k]);
    set_handler(m, t, L::PLATE_RUN[k]);
    still_run(m)
}

/// Original: `TaskHandler_083a36`.
pub fn plate_a(m: &mut impl Machine) -> Flow {
    plate(m, 0)
}

/// Original: `TaskHandler_083aa4`.
pub fn plate_b(m: &mut impl Machine) -> Flow {
    plate(m, 1)
}

/// Original: `TaskHandler_083b12`.
pub fn tower(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(232);
    place(m, t);
    anim::alloc_entry(m, t, L::TOWER_GFX);
    m.write_u16(t + L::MARGIN, L::TOWER_MARGIN);
    no_shrink(m, t);
    anim::start(m, t, L::TOWER_SCRIPT);
    let c = tasks::spawn(m, L::TOWER_FLAG, t);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(c + L::ATTR, a);
    spawn_pieces(m, t);
    set_handler(m, t, L::TOWER_RUN);
    tower_run(m)
}

/// Animates only on screen; takes its children along on leaving. Original:
/// `TaskHandler_083b12+$52`.
pub fn tower_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let near = m.read_u16(t + L::X) as i16 <= L::TOWER_EDGE_X;
    if taken(m, near, 16) {
        anim::step(m, t);
    }
    let off = fort::off_left(m, t);
    if taken(m, off, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `TaskHandler_083b92`.
pub fn flag(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    anim::alloc_entry(m, t, L::TOWER_GFX);
    no_shrink(m, t);
    anim::start(m, t, L::FLAG_SCRIPT);
    set_handler(m, t, L::FLAG_RUN);
    flag_run(m)
}

/// Follows the tower; only animates until it has left entirely. Original:
/// `TaskHandler_083b92+$2E`.
pub fn flag_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    let p = m.read_u32(t + L::PARENT);
    let x = m.read_u16(p + L::X);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(p + L::Y);
    m.write_u16(t + L::Y, y);
    let inside = (x as i16) >= L::FLAG_MIN_X;
    if taken(m, inside, 16) {
        anim::step(m, t);
    }
    Flow::Return
}

/// Blit `k` of the `SDS_*` table. Original: `SDS_0863d6` … `SDS_0864a8`.
pub fn sds_blit(m: &mut impl Memory, k: usize) {
    m.spend(36);
    super::layer::blit(m, L::SDS_BLITS[k]);
    m.spend(16);
}
