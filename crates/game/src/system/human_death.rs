//! Death of the humans (rebel soldier, POW, others): the type of human and of
//! damage pick how they fall (tumble, collapse, thrown, flying at the camera,
//! burning…), with blood, pieces and flames; at the end they blink and are
//! removed.
//!
//! Original: `asm/pow/human_death_049ff2.s` (`HumanDeath_EntryKind0_04a014` …
//! `HumanDeath_PickGibPtr_04aba8`) and `$08F308`.

use crate::cycles::{branch, JSR, RTS};
use super::{anim, collision, motion, platforms, player_ground, rng, slope, slug, soldier, sound, tasks, video};
use crate::layout::{ground_fx as G, human_death as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn flag(on: bool) -> u8 {
    if on { 0xFF } else { 0 }
}

fn rand(m: &mut impl Memory) -> u16 {
    rng::next(m).0
}

/// Graphic by blood setting (`pair.0` with blood, `pair.1` without).
fn blood_gfx(m: &mut impl Memory, pair: (u16, u16)) -> u16 {
    let blood = m.read_u8(L::BLOOD) != 0;
    if branch(m, blood) {
        return pair.0;
    }
    m.spend(4);
    pair.1
}

/// Releases the sprites and takes graphics `gfx`; like the original, leaves the
/// new entry in `d4` (the row the ground probe then looks at). Original: the
/// entries of `HumanDeath_PlayCryByKind_04a0d4` (`$013600` + `$00236E`).
pub fn set_gfx(m: &mut impl Machine, t: u32, gfx: u16) {
    m.spend(14 + 64);
    swap_gfx(m, t, gfx);
}

/// The same written inline (the caller counts both `jsr`).
fn swap_gfx(m: &mut impl Machine, t: u32, gfx: u16) {
    video::release_task_entries(m, t);
    alloc_regs(m, t, gfx);
}

/// `$00236E` (takes graphics `gfx`) leaving `d3`/`d4` like the original.
pub fn alloc_regs(m: &mut impl Machine, t: u32, gfx: u16) {
    let before = m.read_u16(t + T::PAL_SLOT_COUNT);
    let read = m.read_u16(L::FREE_READ);
    anim::alloc_entry(m, t, gfx);
    let mut r = m.regs();
    // `$00236E` leaves in `d3` the read position of the free ring if it took a
    // new entry.
    let fresh = m.read_u16(L::FREE_READ) != read;
    r.d[3] = (r.d[3] & 0xFFFF_0000) | u32::from(if fresh { read } else { 0 });
    if m.read_u16(t + T::PAL_SLOT_COUNT) != before {
        let entry = m.read_u16(t + L::ENTRY);
        let base = (u32::from(gfx) << 6).wrapping_add(L::GFX_BASE);
        r.d[4] = (base & 0xFFFF_0000) | u32::from(entry);
    }
    m.set_regs(r);
}

/// Requests the scream stored in the task. Original:
/// `HumanDeath_LoadTimer_04a1ba`.
pub fn play_cry(m: &mut impl Machine, t: u32) {
    m.spend(44);
    let code = m.read_u16(t + L::CRY);
    sound::play(m, code);
}

/// Body graphic (with or without blood). Original:
/// `HumanDeath_PlayCryByKind_04a0d4`.
pub fn body_gfx(m: &mut impl Machine, t: u32) {
    m.spend(20 + 10 + 64);
    let g = blood_gfx(m, L::GFX_BODY);
    swap_gfx(m, t, g);
}

/// `+$70` = is it on ground? Original: `$027F60` + `scc +$70`.
fn mark_grounded(m: &mut impl Machine, t: u32) {
    let g = soldier::on_ground(m, t);
    let mut r = m.regs();
    r.d[3] = (r.d[3] & 0xFFFF_FF00) | u32::from(flag(g));
    m.set_regs(r);
    // The original does `scc` after `$027F60`, which always leaves with C = 0
    // (the final `move.w`s clear it): the flag is always set.
    m.write_u8(t + L::GROUNDED, 0xFF);
}

/// X speed `v` backwards (negated if facing left). Original:
/// `HumanDeath_SetVelXByFacing_04a1f0`.
fn vel_back(m: &mut impl Memory, t: u32, v: u16) {
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    m.spend(16 + 28);
    if !branch(m, left) {
        m.spend(4);
    }
    let v = if !left { v.wrapping_neg() } else { v };
    m.write_u16(t + L::VEL_X, v);
}

/// X speed `v` forwards. Original: `$05DCA4`.
fn vel_fwd(m: &mut impl Memory, t: u32, v: u16) {
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    m.spend(16 + 28);
    if !branch(m, !left) {
        m.spend(4);
    }
    let v = if left { v.wrapping_neg() } else { v };
    m.write_u16(t + L::VEL_X, v);
}

/// Slows both speeds by 1/32 (at least 1). Original:
/// `HumanDeath_DampVelocity_04a1c6`.
pub fn damp(m: &mut impl Memory, t: u32) {
    for f in [L::VEL_X, L::VEL_Y] {
        let v = m.read_u16(t + f);
        m.spend(12);
        if !branch(m, v == 0) {
            m.spend(40);
            let d = (v as i16) >> 5;
            let d = if d == 0 { 1 } else { d };
            m.write_u16(t + f, v.wrapping_sub(d as u16));
        }
    }
    m.spend(RTS);
}

/// Is a random number below the low byte of Y? Original:
/// `HumanDeath_RandBelowY_04a202`.
fn rand_below_y(m: &mut impl Memory, t: u32) -> bool {
    m.spend(48);
    let r = rand(m) as u8;
    r < m.read_u16(t + L::Y) as u8
}

/// Solid cell under the feet (and the tile type allows it)? Leaves in `d3`/`d4`
/// the cell looked at, like the original, and also returns the tile class (its
/// `d0`). Original: `$027FD8` (with the scene) and
/// `Entity_TestSolidAtFeet_027fac`.
fn feet(m: &mut impl Machine, t: u32, scene: bool, mark_d3: bool) -> (bool, u8) {
    if scene {
        m.spend(JSR + 4);
        platforms::move_with_scene(m, t);
    }
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y).wrapping_sub(1));
    m.spend(12 + 12 + 4 + JSR);
    let tile = collision::lookup_tile(m, t, x, y);
    let mut r = m.regs();
    let (col, row) = tile.frac.unwrap_or((r.d[3] as u16, r.d[4] as u16));
    m.spend(JSR);
    let solid = slope::solid_bit_d5(m, tile.record, x, col, row);
    slope::spend_mask_bit(m, solid);
    let on = !branch(m, !solid) && {
        let no_stand = m.read_u8(tile.record + G::T_NO_STAND) != 0;
        m.spend(16);
        !branch(m, no_stand)
    };
    m.spend(20 + RTS);
    r.d[3] = (r.d[3] & 0xFFFF_0000) | u32::from(col);
    if mark_d3 {
        r.d[3] = (r.d[3] & 0xFFFF_FF00) | u32::from(flag(on));
    }
    r.d[4] = (r.d[4] & 0xFFFF_0000) | u32::from(row);
    m.set_regs(r);
    (on, tile.kind)
}

/// Stores in `+$70` whether it is on ground. If so, the original first compares
/// the flag with the `d0` left by the probe (`kind`, the tile class): only the
/// path changes, not the result. Original: `$04A21E`–`$04A240`.
fn set_grounded(m: &mut impl Memory, t: u32, on: bool, kind: u8) {
    m.spend(16);
    if !branch(m, on) {
        m.spend(22);
    } else {
        let old = m.read_u8(t + L::GROUNDED);
        m.spend(12);
        let differs = branch(m, old != kind);
        m.spend(if differs { 12 } else { 22 });
    }
    m.write_u8(t + L::GROUNDED, flag(on));
}

/// The `d0` left by `$027F08`: the class of the platform or of the tile.
fn floor_kind(f: &collision::Floor) -> u8 {
    if f.platform.is_some() { 0x11 } else { f.tile.kind }
}

fn row(m: &mut impl Machine) -> u16 {
    m.regs().d[4] as u16
}

fn at(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// Airborne physics: if not on ground, falls with gravity; if on it, walks
/// along it. Original: `HumanDeath_PhysicsAir_04a218`.
pub fn physics_air(m: &mut impl Machine, t: u32) {
    let f = soldier::probe(m, t);
    set_grounded(m, t, !f.in_air, floor_kind(&f));
    m.spend(30);
    damp(m, t);
    if !branch(m, !f.in_air) {
        m.spend(56);
        m.write_u16(t + L::ACC_Y, L::FALL_ACC);
        let row = row(m);
        let c = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
        m.write_u8(t + L::GROUNDED, flag(c));
        return;
    }
    m.spend(50);
    damp(m, t);
    player_ground::move_ground(m, t);
}

/// Ground-bound physics. Original: `HumanDeath_PhysicsGround_04a268`.
pub fn physics_ground(m: &mut impl Machine, t: u32) {
    let (on, kind) = feet(m, t, true, true);
    set_grounded(m, t, on, kind);
    m.spend(30);
    damp(m, t);
    if !branch(m, on) {
        m.spend(44);
        let at = at(m);
        let c = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
        m.write_u8(t + L::GROUNDED, flag(c));
        return;
    }
    m.spend(78);
    damp(m, t);
    player_ground::move_ground(m, t);
    let (on, _) = feet(m, t, false, false);
    m.write_u8(t + L::GROUNDED, flag(on));
}

/// Second fall step (without slowing) and looks at the ground again. Original:
/// `HumanDeath_PhysicsFall_04a2be`.
pub fn physics_fall(m: &mut impl Machine, t: u32) {
    let f = soldier::probe(m, t);
    set_grounded(m, t, !f.in_air, floor_kind(&f));
    m.spend(12);
    if !branch(m, !f.in_air) {
        m.spend(40);
        m.write_u16(t + L::ACC_Y, L::FALL_ACC);
        let row = row(m);
        let c = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
        m.write_u8(t + L::GROUNDED, flag(c));
    }
    m.spend(60);
    player_ground::move_ground(m, t);
    let at = at(m);
    let f = collision::probe_floor(m, t, at);
    m.write_u8(t + L::GROUNDED, flag(!f.in_air));
}

/// Outside the area (by the sides or below) is removed. Original:
/// `HumanDeath_PhysicsFall_04a2be__L04a35e`.
fn cull(m: &mut impl Machine, t: u32) -> Flow {
    let x = m.read_u16(t + L::X).wrapping_add(L::CULL_X.0);
    m.spend(28);
    m.note_d0_d1(Some((x, 0xFFFF)), None);
    if branch(m, x < L::CULL_X.1) {
        let y = m.read_u16(t + L::Y);
        m.spend(16);
        if branch(m, y >= L::CULL_Y) {
            m.spend(RTS);
            return Flow::Return;
        }
    }
    gone(m)
}

/// Jumps to the removal. Original: `$04A210`.
fn gone(m: &mut impl Machine) -> Flow {
    m.spend(8 + 8);
    tasks::finish(m)
}

/// Stores the position in the ring of the fallen. Original: `$08F308`.
pub fn ring_push(m: &mut impl Memory, t: u32) {
    m.spend(104 + 16);
    let head = m.read_u16(L::RING + 2);
    let e = L::RING + 8 + u32::from(head);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.write_u16(e, x);
    m.write_u16(e + 2, y);
    let n = m.read_u16(L::RING + 6);
    if !crate::cycles::branch(m, n >= L::RING_MAX) {
        m.spend(24 + 24);
        let next = head + 4;
        let fits = crate::cycles::branch(m, next < L::RING_SIZE);
        m.spend(if fits { 0 } else { 4 });
        m.write_u16(L::RING + 2, if fits { next } else { 0 });
        m.write_u16(L::RING + 6, n + 1);
    }
}

/// New body: follows the scene, body graphics, no box or extra routine, no
/// acceleration, and in front. Original: `HumanDeath_ResetBody_04a09c`.
pub fn reset_body(m: &mut impl Machine, t: u32) {
    m.spend(158);
    platforms::move_with_scene(m, t);
    body_gfx(m, t);
    set_bits(m, t + L::FLAGS_12, L::BIT_12_1, false);
    m.write_u16(t + L::FIELD_34, 0xFFFF);
    m.write_u32(t + L::HANDLER_60, L::NIL);
    mark_grounded(m, t);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::ATTR, L::BODY_ATTR);
}

/// Death of a human of type `kind` (0–3): where they were hit from, the state
/// from their table by damage type, new body and ring. Original:
/// `HumanDeath_EntryKind0_04a014` / `1_04a024` / `2_04a034` / `__L04a044` (and
/// `__L04a050`).
pub fn entry(m: &mut impl Machine, kind: usize) -> Flow {
    let t = m.task_register();
    m.spend(if kind == 3 { 32 } else { 42 });
    mark_grounded(m, t);
    let state = pick_state(m, t, kind);
    run(m, state)
}

fn pick_state(m: &mut impl Machine, t: u32, kind: usize) -> u32 {
    m.spend(140 + 92);
    let ahead = m.read_u16(t + L::X) >= m.read_u16(t + L::HIT_X);
    let facing = m.read_u8(t + L::FACING) & 1 != 0;
    m.write_u8(t + L::BEHIND, flag(ahead) ^ flag(facing));
    let mut k = m.read_u8(t + L::HIT_KIND);
    if !branch(m, k < L::HIT_KINDS) {
        m.spend(4);
        k = L::HIT_KIND_DEFAULT;
    }
    let state = m.read_u32(L::STATE_TABLES[kind] + u32::from(k) * 4);
    reset_body(m, t);
    ring_push(m, t);
    state
}

/// Runs death state `state` (an entry of the tables).
pub fn run(m: &mut impl Machine, state: u32) -> Flow {
    match state {
        0x04_A3F8 => tumble(m),
        0x04_A568 => fall(m),
        0x04_A5A6 => slump(m),
        0x04_A5B4 => crumple(m),
        0x04_A604 => shot(m),
        0x04_A680 => sit_or_flip(m),
        0x04_A68C => sit(m),
        0x04_A702 => burst_pick(m),
        0x04_A72E => burst_high(m),
        0x04_A7B0 => burst_ground(m),
        0x04_A88C => burst_ground_probe(m, true),
        0x04_A89A => blown_back(m),
        0x04_A8FA => blown_up(m),
        0x04_A948 => on_fire(m),
        other => Flow::Goto(other),
    }
}

/// Animates to the end and fades out. Original:
/// `HumanDeath_PhysicsFall_04a2be__L04a382`.
pub fn anim_loop_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::ANIM_LOOP);
    anim_loop(m)
}

/// Original: `HumanDeath_PhysicsFall_04a2be+$CA`.
pub fn anim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    physics_air(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        set_handler(m, t, L::FADE);
    }
    m.spend(10);
    cull(m, t)
}

fn start_and_loop(m: &mut impl Machine, script: u32) -> Flow {
    let t = m.task_register();
    m.spend(42);
    anim::start(m, t, script);
    anim_loop_start(m)
}

/// Still for a few frames, then blinks until gone. Original:
/// `HumanDeath_FadeOut_04a39e`.
pub fn fade(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::COUNT, L::FADE_FRAMES);
    set_handler(m, t, L::FADE_LOOP);
    fade_loop(m)
}

/// Original: `HumanDeath_FadeOut_04a39e+$0C`.
pub fn fade_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(46);
    physics_air(m, t);
    anim::step(m, t);
    let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
    m.write_u8(t + L::COUNT, n);
    if !branch(m, n != 0) {
        m.spend(28);
        set_handler(m, t, L::BLINK);
    }
    m.spend(10);
    cull(m, t)
}

/// Original: `HumanDeath_FadeOut_04a39e+$26`.
pub fn blink(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::COUNT, L::FADE_FRAMES);
    set_handler(m, t, L::BLINK_LOOP);
    blink_loop(m)
}

/// Original: `HumanDeath_FadeOut_04a39e+$32`.
pub fn blink_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    physics_air(m, t);
    let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
    m.write_u8(t + L::COUNT, n);
    if !branch(m, n != 0) {
        return gone(m);
    }
    m.spend(16);
    if !branch(m, n & 1 != 0) {
        m.spend(JSR);
        anim::step(m, t);
    }
    m.spend(10);
    cull(m, t)
}

/// Blood and a tumble in the direction the hit pushed. Original:
/// `HumanDeath_FadeOut_04a39e__L04a3f8`.
pub fn tumble(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(30);
    spawn_blood(m, t, 1);
    let back = m.read_u8(t + L::BEHIND) != 0;
    if !branch(m, back) {
        m.spend(10);
    }
    tumble_start(m, back)
}

/// Original: `HumanDeath_TumbleBackStart_04a420` / `TumbleFwdStart_04a4c8`.
pub fn tumble_start(m: &mut impl Machine, back: bool) -> Flow {
    let t = m.task_register();
    m.spend(18);
    let below = rand_below_y(m, t);
    if branch(m, below) {
        return flip(m);
    }
    m.spend(20);
    let r = rand(m) as i16;
    if branch(m, r < 0) {
        return fall(m);
    }
    m.spend(12);
    m.write_u8(t + L::FRAME, 0);
    tumble_step(m, back)
}

/// One bounce of the tumble. Original: `HumanDeath_TumbleBack_04a438` /
/// `HumanDeath_TumbleFwd_04a4e0`.
pub fn tumble_step(m: &mut impl Machine, back: bool) -> Flow {
    let t = m.task_register();
    m.spend(60);
    let table = if back { L::TUMBLE_BACK } else { L::TUMBLE_FWD };
    let k = u32::from(m.read_u8(t + L::FRAME));
    let s = m.read_u32(table + k * 4);
    if branch(m, s == 0) {
        return if back { tumble_land(m) } else { collapse(m) };
    }
    m.spend(126);
    anim::start(m, t, s);
    m.write_u8(t + L::FRAME, (k as u8).wrapping_add(1));
    set_bits(m, t + L::FLAGS_13, L::BIT_13_3, false);
    vel_back(m, t, if back { L::TUMBLE_VEL.wrapping_neg() } else { L::TUMBLE_VEL });
    add16(m, t + L::VEL_Y, L::TUMBLE_VEL);
    add16(m, t + L::Y, 2);
    set_handler(m, t, if back { L::TUMBLE_BACK_LOOP } else { L::TUMBLE_FWD_LOOP });
    tumble_loop(m, back)
}

/// Original: `HumanDeath_TumbleBack_04a438+$3E` / `TumbleFwd_04a4e0+$3E`.
pub fn tumble_loop(m: &mut impl Machine, back: bool) -> Flow {
    let t = m.task_register();
    m.spend(34);
    physics_air(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(16);
        let again = super::fort::hit_side(m, t).is_some();
        branch(m, !again);
        m.spend(if again { 38 } else { 28 });
        let h = match (again, back) {
            (true, true) => L::TUMBLE_BACK_STATE,
            (true, false) => L::TUMBLE_FWD_STATE,
            (false, true) => L::TUMBLE_BACK_LAND,
            (false, false) => L::COLLAPSE,
        };
        set_handler(m, t, h);
    }
    m.spend(10);
    cull(m, t)
}

/// Original: `HumanDeath_TumbleBackLand_04a4a2`.
pub fn tumble_land(m: &mut impl Machine) -> Flow {
    start_and_loop(m, L::S_TUMBLE_LAND)
}

/// For mounted humans (who fall off their vehicle): to the ground and tumble
/// backwards. Original: `HumanDeath_PlayCryByKind_04a0d4+$72`.
pub fn fall_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(38);
    mark_grounded(m, t);
    tumble_land(m)
}

/// Like [`fall_land`] but with the new body and collapsing. Original:
/// `HumanDeath_PlayCryByKind_04a0d4+$80`.
pub fn fall_slump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    mark_grounded(m, t);
    body_gfx(m, t);
    slump(m)
}

/// Collapses (one of two ways). Original: `HumanDeath_Collapse_04a54a`.
pub fn collapse(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let k = usize::from((rand(m) as i16) < 0);
    if !branch(m, k == 0) {
        m.spend(16);
    }
    start_and_loop(m, L::S_COLLAPSE[k])
}

/// Falls on their back or face down. Original:
/// `HumanDeath_Collapse_04a54a__L04a568`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let behind = m.read_u8(t + L::BEHIND) != 0;
    m.spend(12 + 34);
    if !branch(m, !behind) {
        m.spend(64);
        anim::start(m, t, L::S_FALL_BACK);
        vel_back(m, t, L::FALL_VEL_X.wrapping_neg());
    } else {
        m.spend(54);
        anim::start(m, t, L::S_FALL_FWD);
        vel_back(m, t, L::FALL_VEL_X);
    }
    m.write_u16(t + L::VEL_Y, L::FALL_VEL_Y);
    add16(m, t + L::Y, 2);
    anim_loop_start(m)
}

/// Original: `HumanDeath_Collapse_04a54a__L04a5a6`.
pub fn slump(m: &mut impl Machine) -> Flow {
    start_and_loop(m, L::S_SLUMP)
}

/// Original: `HumanDeath_Collapse_04a54a+$6A`.
pub fn crumple(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let k = usize::from(m.read_u8(t + L::BEHIND) != 0);
    m.spend(12);
    if !branch(m, k == 0) {
        m.spend(16);
    }
    start_and_loop(m, L::S_CRUMPLE[k])
}

/// Blown apart by an explosion. Original: `HumanDeath_Collapse_04a54a+$84`.
pub fn blasted(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 16);
    mark_grounded(m, t);
    let g = blood_gfx(m, L::GFX_BLAST);
    swap_gfx(m, t, g);
    start_and_loop(m, L::S_BLAST)
}

/// Original: `HumanDeath_Collapse_04a54a+$BA`.
pub fn shot(m: &mut impl Machine) -> Flow {
    start_and_loop(m, L::S_SHOT)
}

/// Tumble along the ground (the other animation). Original:
/// `HumanDeath_Collapse_04a54a__L04a612`.
pub fn flip_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    anim::start(m, t, L::S_FLIP_B);
    flip_go(m, t)
}

/// Original: `HumanDeath_Collapse_04a54a__L04a620`.
pub fn flip(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    anim::start(m, t, L::S_FLIP);
    flip_go(m, t)
}

fn flip_go(m: &mut impl Machine, t: u32) -> Flow {
    let behind = m.read_u8(t + L::BEHIND) != 0;
    m.spend(12 + 74);
    if !branch(m, behind) {
        m.spend(16);
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f ^ 1);
    }
    vel_back(m, t, L::FLIP_VEL_X);
    m.write_u16(t + L::ACC_Y, L::FALL_ACC);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::FLIP_LOOP);
    flip_loop(m)
}

/// Original: `HumanDeath_Collapse_04a54a+$108`.
pub fn flip_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    physics_ground(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        let on = m.read_u8(t + L::GROUNDED) != 0;
        m.spend(12);
        if !branch(m, !on) {
            m.spend(28);
            set_handler(m, t, L::KNOCKDOWN);
        }
    }
    m.spend(10);
    cull(m, t)
}

/// Original: `HumanDeath_Knockdown_04a672`.
pub fn knockdown(m: &mut impl Machine) -> Flow {
    start_and_loop(m, L::S_KNOCKDOWN)
}

/// Original: `HumanDeath_Knockdown_04a672+$0E`.
pub fn sit_or_flip(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let r = rand(m) as i16;
    if branch(m, r < 0) {
        return flip_b(m);
    }
    sit(m)
}

/// Stays sitting and disappears at the end. Original:
/// `HumanDeath_Knockdown_04a672+$1A`.
pub fn sit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    anim::start(m, t, L::S_SIT);
    set_handler(m, t, L::SIT_LOOP);
    sit_loop(m)
}

/// Original: `HumanDeath_Knockdown_04a672+$2A`.
pub fn sit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    physics_ground(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        return gone(m);
    }
    m.spend(10);
    cull(m, t)
}

/// Launch speed: upwards with some randomness and in X away from the hit.
/// Original: `HumanDeath_InitBurst_04a6b2`.
pub fn init_burst(m: &mut impl Memory, t: u32) {
    m.spend(204);
    vel_fwd(m, t, 0);
    m.write_u16(t + L::VEL_Y, L::BURST_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::BURST_ACC_Y);
    m.write_u16(t + L::ACC_X, 0);
    let r = rand(m) & L::BURST_RAND;
    let away = if (m.read_u16(t + L::X).wrapping_sub(m.read_u16(t + L::HIT_X)) as i16) < 0 { 0xFFFF } else { 0 };
    m.write_u16(t + L::VEL_X, r ^ away);
    let r = rand(m) & L::BURST_RAND;
    add16(m, t + L::VEL_Y, r);
    m.write_u8(t + L::GROUNDED, 0);
}

/// At random: flies at the camera, tumbles, to the ground or thrown. Original:
/// `HumanDeath_InitBurst_04a6b2+$50`.
pub fn burst_pick(m: &mut impl Machine) -> Flow {
    m.spend(24);
    let r = rand(m);
    if branch(m, r & 0x7F == 0) {
        return launch(m);
    }
    m.spend(20);
    let r = rand(m) as i16;
    if branch(m, r < 0) {
        return tumble(m);
    }
    m.spend(24);
    let r = rand(m);
    if branch(m, r & 3 == 0) {
        return burst_ground(m);
    }
    m.spend(10);
    burst(m)
}

/// Thrown corpse (set as routine by other tasks, e.g. the transport's riders).
/// Original: `HumanDeath_CorpseA_04a18c`.
pub fn corpse_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    reset_body(m, t);
    burst_high(m)
}

/// Launches a child corpse (`corpse` = `CORPSE_A`/`CORPSE_B`) at its position.
/// Returns the created task. Quirk: the original meant to leave X and Y in
/// `+$54`/`+$56`, but writes both to `+$54` (Y remains). Original:
/// `HumanDeath_SpawnCorpseA_04a16e` / `HumanDeath_SpawnCorpseB_04a194`.
pub fn spawn_corpse(m: &mut impl Memory, t: u32, corpse: u32) -> u32 {
    m.spend(104);
    let c = tasks::spawn(m, corpse, t);
    anim::copy_sprite_pos(m, t, c);
    let x = m.read_u16(t + L::X);
    m.write_u16(c + L::CORPSE_POS, x);
    let y = m.read_u16(t + L::Y);
    m.write_u16(c + L::CORPSE_POS, y);
    c
}

/// Corpse launched upwards. Original: `HumanDeath_CorpseB_04a1b2`.
pub fn corpse_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    reset_body(m, t);
    launch(m)
}

/// Original: `HumanDeath_InitBurst_04a6b2__L04a72e`.
pub fn burst_high(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    add16(m, t + L::Y, 4);
    burst(m)
}

/// Thrown through the air. Original: `HumanDeath_InitBurst_04a6b2+$80`.
pub fn burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(126);
    anim::start(m, t, L::S_BURST);
    init_burst(m, t);
    m.write_u32(t + L::HITBOX, L::NIL);
    set_bits(m, t + L::FLAGS_13, L::BIT_13_3, false);
    set_handler(m, t, L::BURST_RISE);
    burst_rise(m)
}

/// Rising; when it starts to fall gets the box back. Original:
/// `HumanDeath_InitBurst_04a6b2+$A2`.
pub fn burst_rise(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let vy = m.read_u16(t + L::VEL_Y) as i16;
    if !branch(m, vy >= 0) {
        m.spend(60);
        m.write_u32(t + L::HITBOX, L::S_BURST_HITBOX);
        set_handler(m, t, L::BURST_FALL);
    }
    burst_fall(m)
}

/// Falling: random pieces, if hit again dies again, and on touching ground
/// falls. Original: `HumanDeath_InitBurst_04a6b2+$B8`.
pub fn burst_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 12);
    physics_ground(m, t);
    let r = rand(m);
    pick_gib(m, t, r);
    let hit = super::fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(18 + 32);
        mark_grounded(m, t);
        let state = pick_state(m, t, 3);
        let f = run(m, state);
        if !matches!(f, Flow::Return) {
            return f;
        }
    }
    let on = m.read_u8(t + L::GROUNDED) != 0;
    if !branch(m, !on) {
        m.spend(28);
        set_handler(m, t, L::BURST_LAND);
    }
    m.spend(10);
    cull(m, t)
}

/// Random piece and advances the animation (returns whether it ended, like the
/// original's carry). Original: `HumanDeath_PickGibPtr_04aba8`.
pub fn pick_gib(m: &mut impl Machine, t: u32, r: u16) -> bool {
    m.spend(96);
    let g = m.read_u32(L::GIBS + u32::from(r & 7) * 4);
    m.write_u32(t + L::GIB, g);
    anim::step(m, t)
}

/// Original: `HumanDeath_BurstLand_04a798`.
pub fn burst_land(m: &mut impl Machine) -> Flow {
    start_and_loop(m, L::S_BURST_LAND)
}

/// Original: `HumanDeath_BurstLand_04a798+$0E` (and
/// `HumanDeath_Launched_04a7f4+$98`).
pub fn burst_ground_probe(m: &mut impl Machine, jump: bool) -> Flow {
    let t = m.task_register();
    m.spend(if jump { 36 } else { 28 });
    mark_grounded(m, t);
    burst_ground(m)
}

/// Thrown low along the ground. Original:
/// `HumanDeath_BurstLand_04a798__L04a7b0`.
pub fn burst_ground(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(126);
    add16(m, t + L::Y, 4);
    anim::start(m, t, L::S_BURST_GROUND);
    init_burst(m, t);
    swap_gfx(m, t, L::GFX_BURST);
    set_handler(m, t, L::BURST_GROUND_LOOP);
    burst_ground_loop(m)
}

/// Original: `HumanDeath_BurstLand_04a798+$40`.
pub fn burst_ground_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    physics_ground(m, t);
    anim::step(m, t);
    let on = m.read_u8(t + L::GROUNDED) != 0;
    if !branch(m, !on) {
        m.spend(28);
        set_handler(m, t, L::LAUNCHED);
    }
    m.spend(10);
    cull(m, t)
}

/// Original: `HumanDeath_Launched_04a7f4`.
pub fn launched(m: &mut impl Machine) -> Flow {
    start_and_loop(m, L::S_LAUNCHED)
}

/// Flies at the camera (bigger and bigger). Original:
/// `HumanDeath_Launched_04a7f4__L04a802`.
pub fn launch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(232);
    mark_grounded(m, t);
    swap_gfx(m, t, L::GFX_LAUNCH);
    vel_fwd(m, t, L::LAUNCH_VEL.0);
    m.write_u16(t + L::VEL_Y, L::LAUNCH_VEL.1);
    m.write_u16(t + L::ACC_Y, L::LAUNCH_VEL.2);
    m.write_u16(t + L::ACC_X, 0);
    anim::start(m, t, L::S_LAUNCH);
    m.write_u16(t + L::COUNT, L::LAUNCH_ZOOM);
    m.write_u16(t + L::ATTR, 0xFFFF);
    set_bits(m, t + L::FLAGS_12, L::BIT_12_6, true);
    set_handler(m, t, L::LAUNCH_LOOP);
    launch_loop(m)
}

/// Original: `HumanDeath_Launched_04a7f4+$6A`.
pub fn launch_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 100);
    let z = m.read_u16(t + L::COUNT);
    let sum = z.checked_add(z >> 5);
    if !branch(m, sum.is_some()) {
        m.spend(4);
    }
    let z = sum.unwrap_or(0xFFFF);
    m.write_u16(t + L::COUNT, z);
    for f in L::ZOOM {
        m.write_u8(t + f, (z >> 8) as u8);
    }
    let at = at(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
    cull(m, t)
}

/// Thrown backwards with blood. Original: `HumanDeath_Launched_04a7f4+$A6`.
pub fn blown_back(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 92);
    anim::start(m, t, L::S_FALL_BACK);
    let a = m.read_u32(t + L::ATTACKER);
    let right = m.read_u16(a + L::COUNT) != 0;
    m.spend(if right { 26 } else { 16 });
    branch(m, !right);
    set_bits(m, t + L::FACING, 1, right);
    vel_back(m, t, L::BACK_VEL.0);
    m.write_u16(t + L::VEL_Y, L::BACK_VEL.1);
    add16(m, t + L::Y, 2);
    spawn_blood(m, t, 0);
    set_handler(m, t, L::BACK_LOOP);
    blown_back_loop(m)
}

/// Original: `HumanDeath_Launched_04a7f4+$EA`.
pub fn blown_back_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    physics_air(m, t);
    physics_fall(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        set_handler(m, t, L::FADE);
    }
    m.spend(10);
    cull(m, t)
}

/// Blown upwards with blood. Original: `HumanDeath_Launched_04a7f4+$106`.
pub fn blown_up(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(126);
    m.write_u16(t + L::VEL_X, 0);
    anim::start(m, t, L::S_BURST);
    m.write_u16(t + L::VEL_Y, L::UP_VEL_Y);
    add16(m, t + L::Y, 2);
    m.write_u16(t + L::VEL_X, 0);
    spawn_blood(m, t, 0);
    set_handler(m, t, L::UP_LOOP);
    blown_up_loop(m)
}

/// Original: `HumanDeath_Launched_04a7f4+$12C`.
pub fn blown_up_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(90);
    physics_air(m, t);
    m.write_u16(t + L::ACC_Y, 0);
    physics_fall(m, t);
    let r = rand(m);
    pick_gib(m, t, r);
    let on = m.read_u8(t + L::GROUNDED) != 0;
    if !branch(m, !on) {
        m.spend(28);
        set_handler(m, t, L::BURST_LAND);
    }
    m.spend(10);
    cull(m, t)
}

/// Burnt: sometimes starts running on fire. Original: `HumanDeath_Launched_04a7f4+$154`.
pub fn on_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::set_attr(m, t, L::FIRE_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a & L::LAYER_KEEP);
    let r = rand(m);
    if branch(m, r & 3 == 0) {
        return burn_run(m);
    }
    m.spend(72);
    anim::start(m, t, L::S_ON_FIRE);
    m.write_u16(t + L::TIMER, L::FIRE_FRAMES);
    set_handler(m, t, L::FIRE_LOOP);
    on_fire_loop(m)
}

/// Original: `HumanDeath_Launched_04a7f4+$18E`.
pub fn on_fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(46);
    physics_air(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER);
    if !branch(m, n == 0) {
        m.spend(26);
        m.write_u16(t + L::TIMER, n - 1);
    } else {
        let on = m.read_u8(t + L::GROUNDED) != 0;
        m.spend(12);
        if !branch(m, !on) {
            m.spend(28);
            set_handler(m, t, L::BURNING);
        }
    }
    m.spend(10);
    cull(m, t)
}

/// Original: `HumanDeath_Burning_04a9b0`.
pub fn burning(m: &mut impl Machine) -> Flow {
    start_and_loop(m, L::S_BURNING)
}

/// Runs burning, changing direction. Original:
/// `HumanDeath_Burning_04a9b0__L04a9be`.
pub fn burn_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(154 + 60);
    anim::start(m, t, L::S_BURN_RUN);
    sound::play(m, L::BURN_MUSIC);
    m.write_u8(t + L::DEAD, 0);
    tasks::spawn(m, L::FLAME, t);
    vel_back(m, t, L::BURN_VEL);
    m.write_u16(t + L::TIMER, L::BURN_FRAMES);
    let r = rand(m) as i16;
    let on = branch(m, r >= 0);
    m.spend(if on { 12 } else { 22 });
    let turns = if !on { L::BURN_TURNS.0 } else { L::BURN_TURNS.1 };
    m.write_u8(t + L::FRAME, turns);
    m.write_u8(t + L::FRAME_LEFT, turns);
    m.write_u16(t + L::ACC_Y, L::BURN_ACC_Y);
    set_handler(m, t, L::BURN_LOOP);
    burn_loop(m)
}

/// Original: `HumanDeath_Burning_04a9b0+$6E`.
pub fn burn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 12 + 12 + 8);
    physics_ground(m, t);
    anim::step(m, t);
    let down = m.read_u8(t + L::FLAGS_5A) & L::BIT_5A_5 != 0;
    if !branch(m, !down) {
        m.spend(28);
        set_handler(m, t, L::BURNED_DOWN);
    }
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if !branch(m, n != 0) {
        m.spend(28);
        set_handler(m, t, L::BURNED_DOWN);
    }
    let k = m.read_u8(t + L::FRAME_LEFT).wrapping_sub(1);
    m.write_u8(t + L::FRAME_LEFT, k);
    if !branch(m, k != 0) {
        m.spend(48);
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f ^ 1);
        let turns = m.read_u8(t + L::FRAME);
        m.write_u8(t + L::FRAME_LEFT, turns);
        let v = m.read_u16(t + L::VEL_X);
        m.write_u16(t + L::VEL_X, v.wrapping_neg());
    }
    cull(m, t)
}

/// Original: `HumanDeath_BurnedDown_04aa62`.
pub fn burned_down(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(54);
    anim::start(m, t, L::S_LAUNCHED);
    m.write_u8(t + L::DEAD, 0xFF);
    anim_loop_start(m)
}

/// The flame that follows the burning one. Original:
/// `HumanDeath_FlameChild_04aa76`.
pub fn flame(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    anim::alloc_entry(m, t, L::GFX_FLAME);
    anim::start(m, t, L::S_FLAME);
    set_handler(m, t, L::FLAME_LOOP);
    flame_loop(m)
}

/// Original: `HumanDeath_FlameChild_04aa76+$1A`.
pub fn flame_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let o = m.read_u32(t + T::OWNER);
    m.spend(JSR);
    let ending = super::boss_part::parent_finishing(m, t);
    if !branch(m, !ending) {
        m.spend(8);
        return tasks::finish(m);
    }
    let dead = m.read_u8(o + L::DEAD) != 0;
    m.spend(28);
    if !branch(m, !dead) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(104);
    let x = m.read_u16(o + L::X);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(o + L::Y).wrapping_add(L::FLAME_DY);
    m.write_u16(t + L::Y, y);
    let a = m.read_u16(o + L::ATTR);
    m.write_u16(t + L::ATTR, a);
    anim::step(m, t);
    Flow::Return
}

/// Blood splash `k` (0 = A, 1 = B) to one side. Original:
/// `HumanDeath_SpawnBloodSplash_04aad2` (and `__L04aae0`).
pub fn spawn_blood(m: &mut impl Memory, t: u32, k: usize) -> u32 {
    m.spend(if k == 0 { 42 } else { 32 } + 40 + 40);
    let c = tasks::spawn(m, L::BLOOD_SPLASH[k], t);
    let y = m.read_u16(t + L::Y);
    m.write_u16(c + L::Y, y);
    let mut d = L::BLOOD_DX;
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    if !branch(m, left) {
        m.spend(20);
        let f = m.read_u8(c + L::FACING);
        m.write_u8(c + L::FACING, f | 1);
        d = d.wrapping_neg();
    }
    let x = m.read_u16(t + L::X).wrapping_add(d);
    m.write_u16(c + L::X, x);
    c
}

/// Original: `HumanDeath_BloodSplashA_04ab10` / `B_04ab52`.
pub fn blood(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(20 + if k == 0 { 138 } else { 128 });
    let g = blood_gfx(m, L::GFX_BLOOD);
    anim::alloc_entry(m, t, g);
    anim::set_attr(m, t, L::BODY_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::LAYER_KEEP) | L::BLOOD_LAYER);
    anim::start(m, t, L::S_BLOOD[k]);
    set_handler(m, t, L::BLOOD_LOOP);
    blood_loop(m)
}

/// Original: `HumanDeath_BloodSplash_Loop_04ab90`.
pub fn blood_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Death between two smokes: leaves a child smoke slightly lower, changes its
/// graphics to the cloud's (by blood setting) and disappears at the end.
/// Original: `HumanDeath_SpawnSmokePair_04abc0`.
pub fn smoke_pair(m: &mut impl Machine) -> Flow {
    use crate::layout::human_smoke as S;
    let t = m.task_register();
    m.spend(100 + 76);
    let c = tasks::spawn(m, S::CHILD, t);
    anim::copy_sprite_pos(m, t, c);
    let y = m.read_u16(c + S::Y);
    m.write_u16(c + S::Y, y.wrapping_add(S::CHILD_DY));
    video::release_task_entries(m, t);
    let gfx = blood_gfx(m, S::GFX);
    anim::alloc_entry(m, t, gfx);
    anim::start(m, t, S::SCRIPT);
    m.write_u32(t + T::HANDLER, S::RUN);
    smoke_run(m)
}

/// Child smoke. Original: `HumanDeath_SmokeChild_04ac3a`.
pub fn smoke_child(m: &mut impl Machine) -> Flow {
    use crate::layout::human_smoke as S;
    let t = m.task_register();
    m.spend(90);
    anim::alloc_entry(m, t, S::CHILD_GFX);
    anim::start(m, t, S::CHILD_SCRIPT);
    m.write_u32(t + T::HANDLER, S::RUN);
    smoke_run(m)
}

/// Loop of both smokes. Original: `HumanDeath_SpawnSmokePair_04abc0+$44`.
pub fn smoke_run(m: &mut impl Machine) -> Flow {
    use crate::layout::human_smoke as S;
    let t = m.task_register();
    m.spend(32 + 20);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, S::FREE);
    }
    let out = super::items::out_of_view_seen(m, t, None);
    if !branch(m, !out) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, S::FREE);
    }
    m.spend(16);
    Flow::Return
}

/// Goes down. Original: `HumanDeath_SpawnSmokePair_04abc0+$72`.
pub fn smoke_free(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// Take-off launched by an animation script: drops `HOP_DY` and leaves with
/// speed backwards (by facing), upwards and with fall gravity. Original:
/// `HumanDeath_SpriteTbls_04ac56__L04b052` (code the decompilation had as data;
/// reached by a pointer in the table). Returns the X speed (the `d0` it
/// leaves).
pub fn script_hop(m: &mut impl Memory, t: u32) -> u16 {
    m.spend(96);
    let y = m.read_u16(t + L::Y).wrapping_add(L::HOP_DY);
    m.write_u16(t + L::Y, y);
    let vx = super::player_death::set_vx_facing(m, t, L::HOP_VX);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, L::HOP_VY);
    m.write_u16(t + L::ACC_Y, L::HOP_AY);
    m.write_u16(t + L::ACC_X, 0);
    vx
}
