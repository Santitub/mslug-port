//! Floating barrel of the mission 1 river and its water mine. The barrel waits
//! facing the player; with the player in range it spins a few times, sinks
//! (with a splash), surfaces again, drifts towards the player and, if it
//! touches water, splashes and disappears. When hit it bursts: drops a
//! splinter, is thrown with the speed of whatever hit it and ends up bobbing in
//! the water. Its script drops mines that ride the wave, arm once stable and
//! explode on contact.
//!
//! Original: `Barrel_Tmpl8D_065f40` / `Barrel_Idle_065fba`
//! (`asm/enemies/soldiers/sniper_camper_mortar_062008.s`) and `FloatBarrel_*` /
//! `FloatMine_*` (`$06600E`–`$0666AE`,
//! `asm/enemies/soldiers/barrel_paratrooper_shield_tank_066000.s`).

use super::{anim, collision, fort, ground_fx, hits, items, manual_icons, motion, pickup, platforms};
use super::{slug, soldier, sound, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{barrel as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Column and row the original leaves in `d3`/`d4`.
fn at(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// Absolute value of a word (`$8000` stays the same). Original:
/// `Math_AbsW_08b58e`.
pub fn abs16(v: u16) -> u16 {
    if v & 0x8000 != 0 {
        v.wrapping_neg()
    } else {
        v
    }
}

/// Time of [`abs16`] (with its `rts`).
pub fn abs16_cycles(v: u16) -> u32 {
    34 + if v & 0x8000 != 0 { 8 + 4 } else { 10 } + 16
}

/// Nearest player in X (player 2 if there is none, as `a0` ends up).
fn nearest(m: &mut impl Memory, t: u32) -> u32 {
    pickup::nearest_player_x(m, t).unwrap_or(crate::layout::PLAYER_ENTITY[1])
}

/// Faces the nearest player. Original: `FloatBarrel_FaceTarget_066622`.
pub fn face_target(m: &mut impl Memory, t: u32) {
    m.spend(40 + 28);
    let p = nearest(m, t);
    let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X));
    branch(m, (d as i16) < 0);
    m.write_u8(t + L::FACING, u8::from((d as i16) < 0));
}

/// Is the nearest player within `RANGE` × 16 px in X? Returns the player if so.
/// Original: `FloatBarrel_TargetInRange_066644` (C).
pub fn target_in_range(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(72);
    let p = nearest(m, t);
    let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X));
    m.spend(abs16_cycles(d));
    let d = abs16(d);
    let n = u16::from(m.read_u8(t + L::RANGE));
    // The original multiplies by adding in a loop.
    m.spend(u32::from(n) * (8 + 8 + 22) + 8 + 10 + 4 + 36);
    let range = n.wrapping_mul(L::RANGE_STEP);
    (!branch(m, (range as i16) < (d as i16))).then_some(p)
}

/// Child at the position of `t`'s sprite.
fn child(m: &mut impl Memory, t: u32, handler: u32) -> u32 {
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Splash behind, slightly lower.
fn splash_fx(m: &mut impl Memory, t: u32) {
    let c = child(m, t, L::SMOKE);
    let y = m.read_u16(c + L::Y).wrapping_add(L::SMOKE_DY);
    m.write_u16(c + L::Y, y);
    let f = m.read_u8(c + L::FLAGS_12);
    m.write_u8(c + L::FLAGS_12, f | L::BEHIND);
}

/// Lost when it leaves the screen.
fn cull(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(40);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Bursts if hit (with a splinter if `shard`).
fn check_hit(m: &mut impl Memory, t: u32, shard: bool) {
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, if shard { 76 } else { 28 }) {
        if shard {
            child(m, t, L::SHARD);
        }
        set_handler(m, t, L::POP);
    }
}

/// Standing on water? (with [`ground_fx::solid_at_feet`]).
fn on_water(m: &mut impl Machine, t: u32) -> bool {
    let at = at(m);
    let (on, raw) = ground_fx::solid_at_feet(m, t, at);
    taken(m, on, 8) && taken(m, raw == L::WATER, 0)
}

/// Floating on water? (with [`collision::probe_floor`]).
fn floats(m: &mut impl Machine, t: u32) -> bool {
    let at = at(m);
    let f = collision::probe_floor(m, t, at);
    taken(m, !f.in_air, 8) && taken(m, f.tile.raw == L::WATER, 0)
}

fn move_probe(m: &mut impl Machine, t: u32) {
    let at = at(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

fn move_e(m: &mut impl Machine, t: u32) {
    let at = at(m);
    motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
}

/// Setup: still on the surface, 1 health and the waiting script. Original:
/// `Barrel_Tmpl8D_065f40`.
pub fn barrel(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    anim::alloc_entry(m, t, L::GFX);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | L::BEHIND);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    manual_icons::stop_motion(m, t);
    move_probe(m, t);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::SCRIPT_WAIT);
    set_handler(m, t, L::LOOP);
    barrel_loop(m)
}

/// Waits with the scene until the player is in range. Original:
/// `Barrel_Tmpl8D_065f40+$3A`.
pub fn barrel_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    face_target(m, t);
    let near = target_in_range(m, t);
    taken(m, near.is_some(), 44);
    if let Some(p) = near {
        m.write_u32(t + L::TARGET, p);
        set_handler(m, t, L::IDLE);
    }
    cull(m, t)
}

/// Plays `TURNS` loops of its script before sinking. Original:
/// `Barrel_Idle_065fba`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::start(m, t, L::SCRIPT_IDLE);
    let n = m.read_u8(t + L::TURNS);
    m.write_u8(t + L::COUNT, n);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `Barrel_Idle_065fba+$18`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 12) {
        let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
        m.write_u8(t + L::COUNT, n);
        when(m, t, n == 0, L::SUBMERGE);
    }
    cull(m, t)
}

/// Sinks (more slowly the higher `SINK & 7`) leaving a splash. Original:
/// `FloatBarrel_Submerge_06600e`.
pub fn submerge(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68 + 18 + 144);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, L::SUBMERGE_VEL_Y);
    m.write_u16(t + L::ACC_X, 0);
    let n = u16::from(m.read_u8(t + L::SINK) & 7);
    m.spend(u32::from(n) * (8 + 8 + 30));
    m.write_u16(t + L::ACC_Y, L::SUBMERGE_ACC_Y.wrapping_add(n * L::SINK_STEP));
    anim::start(m, t, L::SCRIPT_SUBMERGE);
    splash_fx(m, t);
    set_handler(m, t, L::SUBMERGE_LOOP);
    submerge_loop(m)
}

/// Until it starts to rise. Original: `FloatBarrel_Submerge_06600e+$60`.
pub fn submerge_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    move_probe(m, t);
    anim::step(m, t);
    let go = m.read_u16(t + L::VEL_Y) & 0x8000 != 0;
    when(m, t, go, L::SURFACE);
    check_hit(m, t, true);
    cull(m, t)
}

/// Surfaces, slowing its rise, facing the player. Original:
/// `FloatBarrel_Surface_0660cc`.
pub fn surface(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let a = m.read_u16(t + L::ACC_Y) as i16 >> 1;
    m.write_u16(t + L::ACC_Y, a as u16);
    face_target(m, t);
    anim::start(m, t, L::SCRIPT_SURFACE);
    set_handler(m, t, L::SURFACE_LOOP);
    surface_loop(m)
}

/// With the player near (but not on top) it starts to drift; splashes in water.
/// Original: `FloatBarrel_Surface_0660cc+$20`.
pub fn surface_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    move_probe(m, t);
    anim::step(m, t);
    let near = pickup::player_in_box(m, t, L::NEAR_BOX).is_some();
    if taken(m, near, 36) {
        let close = pickup::player_in_box(m, t, L::CLOSE_BOX).is_some();
        when(m, t, !close, L::DRIFT);
    }
    m.spend(16);
    if on_water(m, t) {
        m.spend(28);
        set_handler(m, t, L::SPLASH);
    }
    check_hit(m, t, true);
    cull(m, t)
}

/// Drift. Original: `FloatBarrel_Drift_066174`.
pub fn drift(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::SCRIPT_DRIFT);
    set_handler(m, t, L::DRIFT_LOOP);
    drift_loop(m)
}

/// Original: `FloatBarrel_Drift_066174+$12`.
pub fn drift_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    move_probe(m, t);
    anim::step(m, t);
    if floats(m, t) {
        m.spend(28);
        set_handler(m, t, L::SPLASH);
    }
    check_hit(m, t, false);
    cull(m, t)
}

/// Enters the water: splash (if visible) and goes down. Original:
/// `FloatBarrel_Splash_0661d8`.
pub fn splash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40 + 28);
    let seen = !items::out_of_view_seen(m, t, Some(L::MARGINS));
    if taken(m, seen, 100) {
        sound::play(m, L::SND_SPLASH);
        splash_fx(m, t);
    }
    set_handler(m, t, L::SPLASH_LOOP);
    splash_loop(m)
}

/// Original: `FloatBarrel_Splash_0661d8+$42`.
pub fn splash_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    anim::step(m, t);
    tasks::finish(m)
}

/// Bursts: thrown at 1/4 of the speed of whatever hit it, then bobs. Original:
/// `FloatBarrel_Pop_066228`.
pub fn pop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(138);
    sound::play(m, L::SND_POP);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f & !L::BEHIND);
    manual_icons::stop_motion(m, t);
    let a = m.read_u32(t + L::ATTACKER);
    let v = m.read_u16(a.wrapping_add(L::VEL_X)) as i16 >> 2;
    m.write_u16(t + L::VEL_X, v as u16);
    anim::start(m, t, L::SCRIPT_POP);
    bob(m)
}

/// Floats up until stepped on. Original: `FloatBarrel_Bob_066258`.
pub fn bob(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u16(t + L::ACC_Y, L::BOB_ACC_Y);
    set_handler(m, t, L::BOB_LOOP);
    bob_loop(m)
}

/// Original: `FloatBarrel_Bob_066258+$12`.
pub fn bob_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    move_e(m, t);
    let air = collision::probe_floor_here(m);
    when(m, t, !air, L::SETTLE);
    anim::step(m, t);
    cull(m, t)
}

/// Settles, slowing down in X; in water it splashes and leaves. Original:
/// `FloatBarrel_BobSettle_0662a4`.
pub fn settle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    if floats(m, t) {
        m.spend(108);
        sound::play(m, L::SND_SPLASH);
        splash_fx(m, t);
        return tasks::finish(m);
    }
    m.spend(132);
    let a = m.read_u16(t + L::VEL_X).wrapping_neg() as i16 >> 5;
    m.write_u16(t + L::ACC_X, a as u16);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u16(t + L::ACC_Y, 0);
    anim::start(m, t, L::SCRIPT_SETTLE);
    set_handler(m, t, L::SETTLE_LOOP);
    settle_loop(m)
}

/// Slows to a stop (without changing direction); if it loses the ground, bobs
/// again. Original: `FloatBarrel_BobSettle_0662a4+$68`.
pub fn settle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    let before = m.read_u16(t + L::VEL_X);
    move_e(m, t);
    let turned = (before ^ m.read_u16(t + L::VEL_X)) & 0x8000 != 0;
    if taken(m, turned, 24) {
        m.write_u16(t + L::VEL_X, 0);
        m.write_u16(t + L::ACC_X, 0);
    }
    m.spend(16);
    let air = collision::probe_floor_here(m);
    when(m, t, air, L::BOB);
    m.spend(16);
    let done = anim::step(m, t);
    if taken(m, done, 8) {
        return tasks::finish(m);
    }
    cull(m, t)
}

/// Called by the script: drops a mine. Original:
/// `FloatBarrel_SpawnMine_066680`.
pub fn spawn_mine(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    child(m, t, L::MINE);
    Flow::Return
}

/// Any children left? (the next task has higher priority). Original:
/// `FloatBarrel_HitCheck_066692` (C).
pub fn has_children(m: &mut impl Memory, t: u32) -> bool {
    m.spend(40 + 36);
    let next = m.read_u32(t + T::NEXT);
    let c = m.read_u8(t + T::PRIORITY) < m.read_u8(next + T::PRIORITY);
    branch(m, c)
}

/// On even frames swaps the two words of the sprite (blinking). Original:
/// `FloatBarrel_FlipByFrame_0665c6`.
pub fn flip_by_frame(m: &mut impl Memory, t: u32) {
    m.spend(24 + 16);
    let odd = m.read_u8(L::FRAME_COUNTER) & 1 != 0;
    if branch(m, odd) {
        return;
    }
    m.spend(56);
    let a = m.read_u16(t + L::SPRITE_A);
    let b = m.read_u16(t + L::SPRITE_B);
    m.write_u16(t + L::SPRITE_A, b);
    m.write_u16(t + L::SPRITE_B, a);
    m.write_u16(t + L::SPRITE_C, a);
}

/// Rides the wave: the acceleration pulls towards the resting height. Returns
/// whether it is nearly stable (and can arm). Original:
/// `FloatBarrel_WaveBob_0665e8` (C).
pub fn wave_bob(m: &mut impl Machine, t: u32) -> bool {
    m.spend(124 + 36);
    let w = m.read_u16(t + L::WAVE);
    let a = w.wrapping_sub(m.read_u16(t + L::VEL_Y)) as i16 >> 3;
    m.write_u16(t + L::ACC_Y, a as u16);
    move_probe(m, t);
    let w = m.read_u16(t + L::WAVE).wrapping_sub(m.read_u16(t + L::VEL_Y));
    m.write_u16(t + L::WAVE, w);
    m.spend(abs16_cycles(w));
    !branch(m, abs16(w) as i16 > L::WAVE_ARMED)
}

/// Mine setup: speed by difficulty in the barrel's facing, attacks, hit box and
/// health. Original: `FloatMine_Init_06637a`.
pub fn mine(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128 + 216);
    anim::alloc_entry(m, t, L::GFX);
    anim::alloc_entry(m, t, L::MINE_GFX);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    manual_icons::stop_motion(m, t);
    let mut v = soldier::by_difficulty(m, t, L::MINE_SPEED);
    let mut dx = L::MINE_DX;
    let flip = m.read_u8(t + L::FACING) & 1 == 0;
    if taken(m, flip, 8) {
        v = v.wrapping_neg();
        dx = dx.wrapping_neg();
    }
    m.write_u16(t + L::VEL_X, v);
    let x = m.read_u16(t + L::X).wrapping_add(dx);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(t + L::Y).wrapping_add(L::MINE_DY);
    m.write_u16(t + L::Y, y);
    anim::start(m, t, L::SCRIPT_MINE);
    m.write_u32(t + L::ATTACKS, L::MINE_ATTACKS);
    slug::clear_flags13(m, t);
    m.write_u32(t + L::HITBOX, L::MINE_HITBOX);
    m.write_u16(t + L::HP, L::MINE_HP);
    m.write_u16(t + L::WAVE, L::WAVE_INIT);
    set_handler(m, t, L::MINE_LOOP);
    mine_loop(m)
}

/// Rides the wave until stable. Original: `FloatMine_Init_06637a+$86`.
pub fn mine_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let calm = wave_bob(m, t);
    when(m, t, calm, L::ARMED);
    mine_tail(m, t)
}

/// Armada. Original: `FloatMine_Armed_066490`.
pub fn armed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::SCRIPT_ARMED);
    set_handler(m, t, L::ARMED_LOOP);
    armed_loop(m)
}

/// Original: `FloatMine_Armed_066490+$12`.
pub fn armed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    wave_bob(m, t);
    mine_tail(m, t)
}

/// Blinking, script, hits and explosion: when killed, on firm ground, on a hit
/// or off screen.
fn mine_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(48);
    flip_by_frame(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 36) {
        let f = m.read_u8(t + L::FLAGS_13);
        m.write_u8(t + L::FLAGS_13, f & !L::HIT_FLASH);
        sound::play(m, L::SND_HIT);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    let blast = branch(m, dead) || {
        m.spend(16);
        let at = at(m);
        let solid = ground_fx::solid_at_feet(m, t, at).0;
        branch(m, solid)
    } || {
        m.spend(32);
        hits::run_attack_list(m, t);
        let struck = m.read_u8(t + L::FLAGS_13) & L::ATTACK_HIT != 0;
        branch(m, struck)
    } || {
        m.spend(40);
        let out = items::out_of_view_seen(m, t, Some(L::MARGINS_SMALL));
        !branch(m, !out)
    };
    if !blast {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(80);
    sound::play(m, L::SND_BLAST);
    child(m, t, L::EXPLOSION);
    tasks::finish(m)
}

/// Barrel splinter: flies up with half the speed of whatever hit the barrel (or
/// `$400`). Original: `FloatBarrel_Shard_066528`.
pub fn shard(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148 + 48);
    anim::alloc_entry(m, t, L::GFX);
    anim::start(m, t, L::SCRIPT_SHARD);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y, L::SHARD_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::SHARD_ACC_Y);
    let o = m.read_u32(t + L::OWNER);
    let a = m.read_u32(o + L::ATTACKER);
    let mut v = m.read_u16(a.wrapping_add(L::VEL_X));
    if taken(m, v == 0, 4) {
        v = L::SHARD_VEL_X;
    }
    m.write_u16(t + L::VEL_X, (v as i16 >> 1) as u16);
    set_handler(m, t, L::SHARD_LOOP);
    shard_loop(m)
}

/// Flies until it touches ground (splashes in water) or leaves the screen.
/// Original: `FloatBarrel_Shard_066528+$4C`.
pub fn shard_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    move_probe(m, t);
    let at = at(m);
    let (on, raw) = ground_fx::solid_at_feet(m, t, at);
    if !branch(m, !on) {
        m.spend(8 + 8);
        if taken(m, raw == L::WATER, 62) {
            child(m, t, L::SMOKE);
        }
        return tasks::finish(m);
    }
    m.spend(56);
    anim::step(m, t);
    let out = items::out_of_view_seen(m, t, Some(L::MARGINS_SMALL));
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

#[cfg(test)]
mod tests {
    use super::abs16;

    #[test]
    fn abs16_extremes() {
        assert_eq!(abs16(0), 0);
        assert_eq!(abs16(0x0005), 5);
        assert_eq!(abs16(0xFFFB), 5);
        assert_eq!(abs16(0x7FFF), 0x7FFF);
        // Like `neg.w`, $8000 stays the same.
        assert_eq!(abs16(0x8000), 0x8000);
    }
}
