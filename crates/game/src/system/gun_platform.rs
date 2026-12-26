//! Gun platform (four variants): the base waits, aims and fires bursts
//! alternating two cannons; its children (cannon, hatch, shield and crewman)
//! watch its state (`+$20`) to animate and die with it. Breaking the shield
//! also destroys it. When destroyed, the pieces go backwards (relative to its
//! facing), fly with their script and explode on touching the ground or being
//! hit; the gunner jumps off screaming. Original:
//! `asm/enemies/vehicles/gun_platform_04bb9a.s` (`GunPlatform_*`,
//! `$04BB9A`–`$04CAA6`).

use super::{anim, boss_part, collision, explosion, fort, hits, items, m5_boss, manual_icons, motion, platforms, scroll, slug, soldier, sound, spawner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken, RTS};
use crate::layout::{collision as C, gun_platform as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Flying piece: launch script and rises a little; without a speed of its own,
/// takes it from the difficulty table with the flight script. Original:
/// `GunPlatform_FlyingPart_04c846`.
pub fn part(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    anim::start(m, t, L::PART_SCRIPT);
    let y = m.read_u16(t + L::Y).wrapping_sub(L::PART_RISE);
    m.write_u16(t + L::Y, y);
    let speed = m.read_u16(t + L::SPEED);
    if branch(m, speed as i16 > 0) {
        return launch(m, t, speed);
    }
    m.spend(20 + 8);
    // The original reads and compares the speed again (it always fails: it is
    // already known not to be positive) before falling into `part_fly`.
    part_fly(m)
}

/// Entry halfway through the piece's routine: speed by difficulty and flight
/// script. Original: `GunPlatform_FlyingPart_04c846+$28`.
pub fn part_fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 36);
    let speed = soldier::by_difficulty(m, t, L::FLY_SPEEDS);
    anim::start(m, t, L::FLY_SCRIPT);
    launch(m, t, speed)
}

/// Entry halfway through the piece's routine (without initial script or rise):
/// flies at its own speed if it has one, otherwise at the difficulty's.
/// Original: `GunPlatform_FlyingPart_04c846+$1C` (`$04C862`).
pub fn part_by_speed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let speed = m.read_u16(t + L::SPEED);
    if branch(m, speed as i16 > 0) {
        m.spend(36);
        anim::start(m, t, L::FLY_SCRIPT);
        return launch(m, t, speed);
    }
    part_fly(m)
}

/// Speed backwards (positive if facing left), graphic, flight attributes and
/// the loop.
fn launch(m: &mut impl Machine, t: u32, speed: u16) -> Flow {
    m.spend(16 + 128);
    let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
    let v = if !taken(m, !left, 4) { speed } else { speed.wrapping_neg() };
    m.write_u16(t + L::VEL_X, v);
    anim::alloc_entry(m, t, L::PART_GFX);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::FLAG_6B_BIT4);
    anim::set_attr(m, t, L::FLY_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_LAYER_KEEP) | L::ATTR_LAYER_FLY);
    set_handler(m, t, L::PART_LOOP);
    part_loop(m)
}

/// Flight loop: moves (two collision steps: if the first touches ground the
/// second is not taken) and on touching it, or being hit, falls; script and
/// attacks; out of view, removed. Original:
/// `GunPlatform_FlyingPart_04c846+$7C`.
pub fn part_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let mut r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    r.a[5] = C::SCRATCH_BASE;
    m.set_regs(r);
    let first = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    let mut landed = branch(m, first);
    if !first {
        m.spend(16);
        landed = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
        branch(m, !landed);
    }
    if landed {
        m.spend(28);
        set_handler(m, t, L::PART_LAND);
    }
    anim::step(m, t);
    hits::run_attack_list(m, t);
    m.spend(48 + 20 + 16);
    let spent = m.read_u8(t + L::FLAGS_13) & L::SPENT != 0;
    tasks::when(m, t, spent, L::PART_LAND);
    let out = items::out_of_view_seen(m, t, None);
    tasks::when(m, t, out, L::PART_GONE);
    Flow::Return
}

/// On falling: ground attributes, no attacks, and explodes. Original:
/// `GunPlatform_FlyingPartLand_04c910`.
pub fn part_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::set_attr(m, t, L::LAND_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_LAYER_KEEP) | L::ATTR_LAYER_LAND);
    m.write_u32(t + L::ATTACKS, L::NO_ATTACKS);
    explosion::start(m, L::LAND_EXPLOSION)
}

/// Out of view: kills its children and is removed. Original:
/// `GunPlatform_FlyingPartLand_04c910+$24`.
pub fn part_gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// The gunner's scream; releases him slightly higher than the platform. Returns
/// the created task. Original: `GunPlatform_SpawnExplosionMusic_04ca58`.
pub fn spawn_gunner(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(104);
    sound::play(m, L::GUNNER_SOUND);
    let g = tasks::spawn(m, L::GUNNER, t);
    anim::copy_sprite_pos(m, t, g);
    let y = m.read_u16(g + L::Y).wrapping_sub(L::GUNNER_DY);
    m.write_u16(g + L::Y, y);
    g
}

/// Releases a piece (enters through [`part_fly`]) to the left and slightly
/// lower. Returns the created task. Original:
/// `GunPlatform_SpawnFlyingPart_04ca7c`.
pub fn spawn_part(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(92);
    let p = tasks::spawn(m, L::PART_FLY, t);
    anim::copy_sprite_pos(m, t, p);
    let x = m.read_u16(p + L::X).wrapping_sub(L::PART_SPAWN_DX);
    m.write_u16(p + L::X, x);
    let y = m.read_u16(p + L::Y).wrapping_add(L::PART_SPAWN_DY);
    m.write_u16(p + L::Y, y);
    p
}

// --- The platform -----------------------------------------------------------

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

/// The parent's state (`+$20`).
fn owner_state(m: &mut impl Memory, t: u32) -> u8 {
    let p = owner(m, t);
    m.read_u8(p + L::STATE)
}

/// Attributes and layer.
fn attr(m: &mut impl Memory, t: u32, attr: u16, layer: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_LAYER_KEEP) | layer);
}

/// Creates a child at `t`'s position.
fn child(m: &mut impl Memory, t: u32, routine: u32) -> u32 {
    let c = tasks::spawn(m, routine, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Graphic and priority timer common to the parts.
fn piece_gfx(m: &mut impl Machine, t: u32) {
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::PRIO_TIMER, L::PRIO_TIMER_INIT);
    slug::add_timer(m, t);
}

/// Out of view goes to `gone`.
fn cull(m: &mut impl Memory, t: u32, gone: u32) -> Flow {
    m.spend(40);
    let go = items::out_of_view(m, t, Some(L::MARGINS));
    when(m, t, go, gone);
    m.spend(RTS);
    Flow::Return
}

/// Setup of platform `variant` (0–3): health by difficulty, onto the ground,
/// its scenery and the cannon. Original: `GunPlatform_Spawn_04bb9a` (four
/// entries, one per variant).
pub fn spawn(m: &mut impl Machine, variant: u16) -> Flow {
    let t = m.task_register();
    m.spend(if variant == 3 { 12 } else { 22 } + 404);
    m.write_u16(t + L::VARIANT, variant);
    piece_gfx(m, t);
    attr(m, t, L::BASE_ATTR, L::LAYER_BASE);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::DAMAGED, 0);
    let h = soldier::by_difficulty(m, t, L::BASE_HEALTHS);
    m.write_u16(t + L::HEALTH, h);
    manual_icons::stop_motion(m, t);
    collision::snap_to_ground(m, t);
    let cells = m.read_u32(L::CELLS + u32::from(variant & 3) * 4);
    scroll::blit_cells(m, t, cells);
    let gun = child(m, t, L::GUN);
    m.write_u16(gun + L::VARIANT, variant);
    set_handler(m, t, L::CREW);
    Flow::Return
}

/// Depending on the variant creates the crewman, the hatch and the shield, and
/// waits. Original: `GunPlatform_SpawnCrewAndIdle_04bc48`.
pub fn crew(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50);
    let v = m.read_u16(t + L::VARIANT);
    let k = i32::from(v as i16) as u32;
    let kind = m.read_u8(L::RIDERS.wrapping_add(k));
    if !branch(m, kind != 1) {
        m.spend(74);
    } else {
        m.spend(18);
        taken(m, kind == 2, 64);
    }
    let rider = match kind {
        1 => Some(L::RIDER_A),
        2 => Some(L::RIDER_B),
        _ => None,
    };
    if let Some(r) = rider {
        let c = child(m, t, r);
        add16(m, c + L::Y, L::RIDER_DY);
    }
    let has = m.read_u8(L::HAS_HATCH.wrapping_add(k)) != 0;
    m.spend(46 + 46);
    if taken(m, has, 122) {
        let c = child(m, t, L::HATCH);
        m.write_u16(c + L::VARIANT, v);
        let dy = m.read_u16(L::HATCH_DYS + 2 + u32::from(v) * 4);
        m.write_u16(c + L::HATCH_DY, dy);
    }
    let has = m.read_u8(L::HAS_SHIELD.wrapping_add(k)) != 0;
    if taken(m, has, 68) {
        let c = child(m, t, L::SHIELD);
        m.write_u16(c + L::VARIANT, v);
    }
    idle(m)
}

/// Wait: how long depends on the difficulty. Original:
/// `GunPlatform_SpawnCrewAndIdle_04bc48+$B0` (`$04BCF8`).
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    load_idle_timer(m, t);
    m.write_u8(t + L::STATE, L::ST_IDLE);
    m.write_u16(t + L::TIMER, 0);
    set_handler(m, t, L::IDLE_RUN);
    idle_run(m)
}

/// Original: `GunPlatform_SpawnCrewAndIdle_04bc48+$C4` (`$04BD0C`).
pub fn idle_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    base_frame(m, t);
    let go = tick_idle(m, t);
    if taken(m, go, 40) {
        m.write_u8(t + L::STATE, L::ST_AIM);
        set_handler(m, t, L::ARM);
    }
    base_tail(m, t)
}

/// One frame of the base: moves with the scene and animates its sprite.
fn base_frame(m: &mut impl Machine, t: u32) {
    platforms::move_with_scene(m, t);
    sprite_by_variant(m, t, L::BASE_SCRIPTS);
    anim::step(m, t);
}

/// End of every state of the base: hits and out of view.
fn base_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    m.write_u8(L::GLOBAL_FLAG, 0);
    hit_check_unless_dead(m, t);
    cull(m, t, L::MARK_DEAD)
}

/// After a shot aims again without waiting. Original:
/// `GunPlatform_Rearm_04bd5e`.
pub fn rearm(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50);
    m.write_u16(t + L::TIMER, 0);
    set_handler(m, t, L::AIM);
    aim(m)
}

/// Prepares a burst: shots and rate by difficulty and a while before the first.
/// Original: `GunPlatform_Rearm_04bd5e+$E` (`$04BD6C`).
pub fn arm(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    load_burst(m, t);
    m.write_u16(t + L::TIMER, L::ARM_FRAMES);
    m.write_u8(t + L::STATE, L::ST_AIM);
    set_handler(m, t, L::ARM_RUN);
    arm_run(m)
}

/// Original: `GunPlatform_Rearm_04bd5e+$24` (`$04BD82`).
pub fn arm_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let go = count_down(m, t);
    when(m, t, go, L::AIM);
    aim(m)
}

/// Subtracts 1 from the counter; has it reached 0?
fn count_down(m: &mut impl Memory, t: u32) -> bool {
    add16(m, t + L::TIMER, 0xFFFF);
    m.read_u16(t + L::TIMER) == 0
}

/// Aims and, at the set rate, fires alternating the two cannons. Original:
/// `GunPlatform_Aim_04bd90`.
pub fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    base_frame(m, t);
    let ready = m.read_u16(t + L::TIMER) == 0;
    let mut go = false;
    if taken(m, ready, 16) {
        go = tick_fire(m, t);
        branch(m, !go);
    }
    if go {
        let even = m.read_u8(t + L::SHOT_PARITY) & 1 == 0;
        m.spend(16);
        let cost = if branch(m, !even) { 40 } else { 50 };
        m.spend(cost);
        let (st, h) = if even {
            (L::ST_FIRE_A, L::FIRE_A)
        } else {
            (L::ST_FIRE_B, L::FIRE_B)
        };
        m.write_u8(t + L::STATE, st);
        set_handler(m, t, h);
    }
    base_tail(m, t)
}

/// Shot of cannon A (the children do the recoil through `+$20`). Original:
/// `GunPlatform_FireA_04be04`.
pub fn fire_a(m: &mut impl Machine) -> Flow {
    fire(m, L::FIRE_A_RUN)
}

/// Shot of cannon B. Original: `GunPlatform_FireB_04be72`.
pub fn fire_b(m: &mut impl Machine) -> Flow {
    fire(m, L::FIRE_B_RUN)
}

fn fire(m: &mut impl Machine, run: u32) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::TIMER, L::FIRE_FRAMES);
    set_handler(m, t, run);
    fire_run(m)
}

/// Loop of both shots: at the end, another of the burst or wait. Original:
/// `GunPlatform_FireA_04be04+$C` y `GunPlatform_FireB_04be72+$C`.
pub fn fire_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    base_frame(m, t);
    let end = count_down(m, t);
    if taken(m, end, 24) {
        let p = m.read_u8(t + L::SHOT_PARITY).wrapping_add(1);
        m.write_u8(t + L::SHOT_PARITY, p);
        let left = m.read_u8(t + L::SHOTS).wrapping_sub(1);
        m.write_u8(t + L::SHOTS, left);
        let cost = if branch(m, left != 0) { 28 } else { 38 };
        m.spend(cost);
        set_handler(m, t, if left == 0 { L::IDLE } else { L::REARM });
    }
    base_tail(m, t)
}

// --- Hatch ---------------------------------------------------------------

/// Hatch setup. Original: `GunPlatform_Hatch_04bee0`.
pub fn hatch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(144);
    piece_gfx(m, t);
    attr(m, t, L::HATCH_ATTR, L::LAYER_BASE);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::DAMAGED, 0);
    manual_icons::stop_motion(m, t);
    hatch_wait(m)
}

/// Original: `GunPlatform_Hatch_04bee0+$3C` (`$04BF1C`).
pub fn hatch_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::HATCH_WAIT_RUN);
    hatch_wait_run(m)
}

/// Closed (not drawn) until the platform aims. Original:
/// `GunPlatform_Hatch_04bee0+$42` (`$04BF22`).
pub fn hatch_wait_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let go = owner_state(m, t) == L::ST_AIM;
    when(m, t, go, L::HATCH_OPEN);
    part_tail(m, t)
}

/// End of the parts: if the platform has died or leaves the view, they go.
fn part_tail(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(16);
    free_if_parent_dead(m, t);
    cull(m, t, L::FREE_CHILD)
}

/// Starts the script of `table` for its own damage, if any.
fn hatch_script(m: &mut impl Memory, t: u32, table: u32) {
    let k = u32::from(m.read_u8(t + L::DAMAGED));
    let s = m.read_u32(table + k * 4);
    let go = s != L::NO_SCRIPT;
    if taken(m, go, 16) {
        anim::start(m, t, s);
    }
}

/// Copies the parent's position.
fn follow(m: &mut impl Memory, t: u32) {
    let p = owner(m, t);
    for f in [L::X, L::Y] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
}

fn hatch_follow(m: &mut impl Memory, t: u32) {
    follow(m, t);
    let dy = m.read_u16(t + L::HATCH_DY);
    add16(m, t + L::Y, dy);
}

/// If the parent blinks from a hit, so does the part.
fn blink_with_parent(m: &mut impl Memory, t: u32) {
    let p = owner(m, t);
    let go = m.read_u8(p + L::DRAW_FLAGS) & L::BLINK != 0;
    if taken(m, go, 16) {
        let f = m.read_u8(t + L::DRAW_FLAGS);
        m.write_u8(t + L::DRAW_FLAGS, f | L::BLINK_CHILD);
    }
}

/// Original: `GunPlatform_HatchOpen_04bf58`.
pub fn hatch_open(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    hatch_script(m, t, L::HATCH_OPEN_SCRIPTS);
    m.spend(28);
    set_handler(m, t, L::HATCH_OPEN_RUN);
    hatch_open_run(m)
}

/// Original: `GunPlatform_HatchOpen_04bf58+$2A` (`$04BF82`).
pub fn hatch_open_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    hatch_follow(m, t);
    anim::apply_depth(m, t);
    blink_with_parent(m, t);
    m.spend(48);
    anim::step(m, t);
    let go = owner_state(m, t) == L::ST_FIRE_A;
    when(m, t, go, L::HATCH_FIRE);
    part_tail(m, t)
}

/// Dispara. Original: `GunPlatform_HatchFire_04bff0`.
pub fn hatch_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    hatch_script(m, t, L::HATCH_FIRE_SCRIPTS);
    m.spend(28);
    set_handler(m, t, L::HATCH_FIRE_RUN);
    hatch_fire_run(m)
}

/// Original: `GunPlatform_HatchFire_04bff0+$2A` (`$04C01A`).
pub fn hatch_fire_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    hatch_follow(m, t);
    anim::apply_depth(m, t);
    blink_with_parent(m, t);
    m.spend(48);
    anim::step(m, t);
    let go = owner_state(m, t) != L::ST_FIRE_A;
    when(m, t, go, L::HATCH_HOLD);
    part_tail(m, t)
}

/// Open between shots (requests its script every frame): closes when the
/// platform goes back to waiting. Original: `GunPlatform_HatchHold_04c088`.
pub fn hatch_hold(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(154);
    hatch_follow(m, t);
    anim::apply_depth(m, t);
    hatch_script(m, t, L::HATCH_HOLD_SCRIPTS);
    m.spend(32);
    blink_with_parent(m, t);
    anim::step(m, t);
    m.spend(44 + 16);
    let st = owner_state(m, t);
    when(m, t, st == L::ST_IDLE, L::HATCH_CLOSE);
    when(m, t, st == L::ST_FIRE_A, L::HATCH_FIRE);
    part_tail(m, t)
}

/// Original: `GunPlatform_HatchClose_04c128`.
pub fn hatch_close(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    hatch_script(m, t, L::HATCH_CLOSE_SCRIPTS);
    m.spend(28);
    set_handler(m, t, L::HATCH_CLOSE_RUN);
    hatch_close_run(m)
}

/// Original: `GunPlatform_HatchClose_04c128+$2A` (`$04C152`).
pub fn hatch_close_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    hatch_follow(m, t);
    blink_with_parent(m, t);
    m.spend(16);
    let go = anim::step(m, t);
    when(m, t, go, L::HATCH_WAIT);
    part_tail(m, t)
}

// --- Shield --------------------------------------------------------------------

/// Shield setup, with its own health. Original: `GunPlatform_Shield_04c1b0`.
pub fn shield(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(236);
    piece_gfx(m, t);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | L::SOLID);
    attr(m, t, L::SHIELD_ATTR, L::LAYER_BASE);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::DAMAGED, 0);
    let h = soldier::by_difficulty(m, t, L::SHIELD_HEALTHS);
    m.write_u16(t + L::HEALTH, h);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, L::SHIELD_RUN);
    shield_run(m)
}

/// Original: `GunPlatform_Shield_04c1b0+$58` (`$04C208`).
pub fn shield_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    follow(m, t);
    sprite_by_parent(m, t, L::SHIELD_SCRIPTS);
    blink_with_parent(m, t);
    m.spend(48);
    anim::step(m, t);
    let go = owner_state(m, t) == L::ST_FIRE_A;
    when(m, t, go, L::SHIELD_FIRE);
    shield_tail(m, t)
}

/// While shooting. Original: `GunPlatform_ShieldFire_04c276`.
pub fn shield_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    follow(m, t);
    blink_with_parent(m, t);
    m.spend(84);
    sprite_by_parent(m, t, L::SHIELD_SCRIPTS);
    anim::step(m, t);
    let go = owner_state(m, t) != L::ST_FIRE_A;
    when(m, t, go, L::SHIELD_RUN);
    shield_tail(m, t)
}

fn shield_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    free_if_parent_dead(m, t);
    part_hit_check(m, t);
    cull(m, t, L::FREE_CHILD)
}

// --- Tripulantes ------------------------------------------------------------------

fn rider_init(m: &mut impl Machine, t: u32) {
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::DAMAGED, 0);
    m.write_u16(t + L::HEALTH, 1);
    anim::alloc_entry(m, t, L::RIDER_GFX);
    collision::snap_to_ground(m, t);
    manual_icons::stop_motion(m, t);
}

/// Starts a script and falls into its loop.
fn rider_start(m: &mut impl Memory, t: u32, script: u32, run: u32) {
    m.spend(64);
    anim::start(m, t, script);
    set_handler(m, t, run);
}

/// Moves with the scene and animates; has the script ended?
fn rider_frame(m: &mut impl Machine, t: u32) -> bool {
    platforms::move_with_scene(m, t);
    anim::step(m, t)
}

/// End of the crewman: any hit kills him.
fn rider_tail(m: &mut impl Machine, t: u32, death: u32) -> Flow {
    m.spend(26);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 32) {
        set_handler(m, t, death);
    }
    part_tail(m, t)
}

/// Crew member B. Original: `GunPlatform_RiderB_Init_04c2e4`.
pub fn rider_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(208);
    rider_init(m, t);
    add16(m, t + L::X, L::RIDER_B_SHIFT.0);
    add16(m, t + L::Y, L::RIDER_B_SHIFT.1.wrapping_neg());
    m.write_u32(t + L::ATTACKS, L::RIDER_B_HITBOX);
    attr(m, t, L::RIDER_ATTR, L::LAYER_BASE);
    rider_b_idle(m)
}

/// Original: `GunPlatform_RiderB_Idle_04c334`.
pub fn rider_b_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    rider_start(m, t, L::RIDER_B_SCRIPTS[0], L::RIDER_B_IDLE_RUN);
    rider_b_idle_run(m)
}

/// Original: `GunPlatform_RiderB_Idle_04c334+$12` (`$04C346`).
pub fn rider_b_idle_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    rider_frame(m, t);
    let go = owner_state(m, t) != L::ST_IDLE;
    when(m, t, go, L::RIDER_B_ALERT);
    rider_tail(m, t, L::RIDER_B_DEATH)
}

/// Original: `GunPlatform_RiderB_Alert_04c368`.
pub fn rider_b_alert(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    anim::start(m, t, L::RIDER_B_SCRIPTS[1]);
    rider_b_anim(m)
}

/// Original: `GunPlatform_RiderB_Anim_04c374`.
pub fn rider_b_anim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::RIDER_B_ANIM_RUN);
    rider_b_anim_run(m)
}

/// Finishes his animation and follows the platform: waits again or fires.
/// Original: `GunPlatform_RiderB_Anim_04c374+$6` (`$04C37A`).
pub fn rider_b_anim_run(m: &mut impl Machine) -> Flow {
    rider_anim_run(m, L::RIDER_B_RETURN, L::RIDER_B_FIRE, L::RIDER_B_DEATH)
}

fn rider_anim_run(m: &mut impl Machine, idle: u32, fire: u32, death: u32) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let end = rider_frame(m, t);
    if taken(m, end, 28 + 32) {
        let st = owner_state(m, t);
        when(m, t, st == L::ST_IDLE, idle);
        when(m, t, st == L::ST_FIRE_B, fire);
    }
    rider_tail(m, t, death)
}

/// Original: `GunPlatform_RiderB_Fire_04c3b4`.
pub fn rider_b_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    rider_start(m, t, L::RIDER_B_SCRIPTS[2], L::RIDER_B_FIRE_RUN);
    rider_b_fire_run(m)
}

/// Original: `GunPlatform_RiderB_Fire_04c3b4+$12` (`$04C3C6`).
pub fn rider_b_fire_run(m: &mut impl Machine) -> Flow {
    rider_fire_run(m, L::RIDER_B_ANIM, L::RIDER_B_DEATH)
}

fn rider_fire_run(m: &mut impl Machine, after: u32, death: u32) -> Flow {
    let t = m.task_register();
    m.spend(64);
    rider_frame(m, t);
    let go = owner_state(m, t) != L::ST_FIRE_B;
    when(m, t, go, after);
    rider_tail(m, t, death)
}

/// Original: `GunPlatform_RiderB_Return_04c3ea`.
pub fn rider_b_return(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    rider_start(m, t, L::RIDER_B_SCRIPTS[3], L::RIDER_B_RETURN_RUN);
    rider_b_return_run(m)
}

/// Original: `GunPlatform_RiderB_Return_04c3ea+$12` (`$04C3FC`).
pub fn rider_b_return_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let go = rider_frame(m, t);
    when(m, t, go, L::RIDER_B_IDLE);
    rider_tail(m, t, L::RIDER_B_DEATH)
}

/// Crew member A. Original: `GunPlatform_RiderA_Init_04c44a`.
pub fn rider_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    rider_init(m, t);
    m.write_u32(t + L::ATTACKS, L::RIDER_A_HITBOX);
    attr(m, t, L::RIDER_ATTR, L::LAYER_BASE);
    rider_a_idle(m)
}

/// Original: `GunPlatform_RiderA_Idle_04c48e`.
pub fn rider_a_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    rider_start(m, t, L::RIDER_A_SCRIPTS[0], L::RIDER_A_IDLE_RUN);
    rider_a_idle_run(m)
}

/// Original: `GunPlatform_RiderA_Idle_04c48e+$12` (`$04C4A0`).
pub fn rider_a_idle_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    rider_frame(m, t);
    let go = owner_state(m, t) != L::ST_IDLE;
    when(m, t, go, L::RIDER_A_ALERT);
    rider_tail(m, t, L::RIDER_A_DEATH)
}

/// Original: `GunPlatform_RiderA_Alert_04c4c2`.
pub fn rider_a_alert(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    anim::start(m, t, L::RIDER_A_SCRIPTS[1]);
    rider_a_anim(m)
}

/// Original: `GunPlatform_RiderA_Anim_04c4ce`.
pub fn rider_a_anim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::RIDER_A_ANIM_RUN);
    rider_a_anim_run(m)
}

/// Original: `GunPlatform_RiderA_Anim_04c4ce+$6` (`$04C4D4`).
pub fn rider_a_anim_run(m: &mut impl Machine) -> Flow {
    rider_anim_run(m, L::RIDER_A_IDLE, L::RIDER_A_FIRE, L::RIDER_A_DEATH)
}

/// Original: `GunPlatform_RiderA_Fire_04c50e`.
pub fn rider_a_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    rider_start(m, t, L::RIDER_A_SCRIPTS[2], L::RIDER_A_FIRE_RUN);
    rider_a_fire_run(m)
}

/// Original: `GunPlatform_RiderA_Fire_04c50e+$12` (`$04C520`).
pub fn rider_a_fire_run(m: &mut impl Machine) -> Flow {
    rider_fire_run(m, L::RIDER_A_ANIM, L::RIDER_A_DEATH)
}

// --- Final -----------------------------------------------------------------------

/// Base out of view: tells the children, kills them and is removed. Original:
/// `GunPlatform_MarkDead_04c578` (falls into `$04C57E`).
pub fn mark_dead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    m.write_u8(t + L::STATE, L::ST_DEAD);
    part_gone(m)
}

/// No longer solid.
fn not_solid(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f & !L::SOLID);
}

/// Removal of a part. Original: `GunPlatform_FreeClearBit1_04c58c`.
pub fn free_child(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let solid = m.read_u8(t + L::FLAGS_12) & L::SOLID != 0;
    taken(m, solid, 16);
    m.spend(8);
    not_solid(m, t);
    tasks::finish(m)
}

/// Shot to pieces: prize, explosions and a few frames until the wreck.
/// Original: `GunPlatform_Destroyed_04c5a4`.
pub fn destroyed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(160);
    m.write_u8(t + L::JUST_HIT, 0);
    drop_item(m, t);
    sound::play(m, L::DEATH_SOUND);
    for fx in L::DEATH_FX {
        spawner::install(m, t, fx);
    }
    m.write_u16(t + L::TIMER, L::DEATH_FRAMES);
    set_handler(m, t, L::DESTROYED_RUN);
    destroyed_run(m)
}

/// Original: `GunPlatform_Destroyed_04c5a4+$36` (`$04C5DA`).
pub fn destroyed_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let end = count_down(m, t);
    if taken(m, end, 72) {
        m.write_u8(t + L::STATE, L::ST_DEAD);
        kill_cells(m, t);
        not_solid(m, t);
        set_handler(m, t, L::WRECK);
    }
    m.spend(RTS);
    Flow::Return
}

/// Falls because its shield was broken: if its variant has a collapse script it
/// runs it, with the wreck behind; otherwise, like [`destroyed`] (which drops
/// the prize again, as the original does). Original:
/// `GunPlatform_DestroyedWithWreck_04c606`.
pub fn fall_apart(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    m.write_u8(t + L::JUST_HIT, 0);
    drop_item(m, t);
    not_solid(m, t);
    let v = u32::from(m.read_u16(t + L::VARIANT));
    let s = m.read_u32(L::FALL_SCRIPTS + v * 4);
    if branch(m, s == L::NO_SCRIPT) {
        return destroyed(m);
    }
    m.spend(120);
    anim::start(m, t, s);
    let c = child(m, t, L::WRECK);
    let a = m.read_u16(t + L::ATTR).wrapping_sub(8);
    m.write_u16(c + L::ATTR, a);
    set_handler(m, t, L::FALL_APART_RUN);
    fall_apart_run(m)
}

/// Original: `GunPlatform_DestroyedWithWreck_04c606+$50` (`$04C656`).
pub fn fall_apart_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::WRECK);
    cull(m, t, L::FREE_CHILD)
}

/// Restos. Original: `GunPlatform_Wreck_04c68a`.
pub fn wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    m.write_u8(t + L::JUST_HIT, 0);
    anim::alloc_entry(m, t, L::GFX);
    anim::start(m, t, L::WRECK_SCRIPT);
    set_handler(m, t, L::WRECK_RUN);
    wreck_run(m)
}

/// Original: `GunPlatform_Wreck_04c68a+$20` (`$04C6AA`).
pub fn wreck_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    cull(m, t, L::FREE_CHILD)
}

// --- Golpes -----------------------------------------------------------------------

/// Hits on the base, unless the shield has marked it destroyed: then erases the
/// scenery and collapses. Returns the C the original leaves (`None`: that of
/// the last thing it called). Original:
/// `GunPlatform_HitCheckUnlessDead_04c6d4`.
pub fn hit_check_unless_dead(m: &mut impl Machine, t: u32) -> Option<bool> {
    m.spend(16);
    let gone = m.read_u8(t + L::STATE) == L::ST_DEAD;
    if taken(m, gone, 60) {
        kill_cells(m, t);
        set_handler(m, t, L::FALL_APART);
        return None;
    }
    Some(hit_check(m, t))
}

/// Collects the hits: with little health it is left damaged (explosions by hit)
/// and without any, destroyed (returns `true`). Original:
/// `GunPlatform_HitCheck_04c6ea`.
pub fn hit_check(m: &mut impl Machine, t: u32) -> bool {
    m.spend(28);
    m.write_u8(t + L::JUST_HIT, 0);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 44) {
        m.write_u8(t + L::JUST_HIT, 1);
        clear_hit(m, t);
        let damaged = m.read_u8(t + L::DAMAGED) == 1;
        let weak = (m.read_u16(t + L::HEALTH) as i16) < L::DAMAGED_BELOW;
        if !branch(m, damaged) && {
            m.spend(16);
            !branch(m, !weak)
        } {
            m.spend(48);
            m.write_u8(t + L::DAMAGED, 1);
            sound::play(m, L::DAMAGE_SOUND);
            let first = m.read_u8(t + L::HIT_KIND) == 1;
            let cost = if branch(m, first) { 36 } else { 46 };
            m.spend(cost + 36);
            let by_kind = if first { L::DAMAGE_FX_KIND1 } else { L::DAMAGE_FX_OTHER };
            spawner::install(m, t, by_kind);
            spawner::install(m, t, L::DAMAGE_FX);
        }
    }
    let dead = fort::dead(m, t);
    m.spend(16);
    if !taken(m, dead, 64) {
        m.spend(36);
    } else {
        set_handler(m, t, L::DESTROYED);
    }
    dead
}

fn clear_hit(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !L::HIT);
}

/// If the platform has died, the part goes. Original:
/// `GunPlatform_FreeIfParentDead_04c942`.
pub fn free_if_parent_dead(m: &mut impl Memory, t: u32) {
    m.spend(32);
    let go = owner_state(m, t) == L::ST_DEAD;
    when(m, t, go, L::FREE_CHILD);
    m.spend(RTS);
}

/// Hits on the shield: on breaking marks the platform destroyed. Original:
/// `GunPlatform_PartHitCheck_04c958`.
pub fn part_hit_check(m: &mut impl Machine, t: u32) {
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, crate::layout::fort::HIT_SOUNDS);
        clear_hit(m, t);
    }
    m.spend(16 + RTS);
    let dead = fort::dead(m, t);
    if taken(m, dead, 28) {
        let p = owner(m, t);
        m.write_u8(p + L::STATE, L::ST_DEAD);
    }
}

// --- Cannon
// -----------------------------------------------------------------------

/// Cannon setup, at its place by variant. Original: `GunPlatform_Gun_04c776`.
pub fn gun(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(222);
    piece_gfx(m, t);
    let v = u32::from(m.read_u16(t + L::VARIANT) & 3);
    for (k, f) in L::GUN_OFFSET.into_iter().enumerate() {
        let d = m.read_u16(L::GUN_OFFSETS + v * 4 + k as u32 * 2);
        m.write_u16(t + f, d);
    }
    m.write_u32(t + L::ATTACK, L::GUN_ATTACK);
    anim::start(m, t, L::GUN_SCRIPT);
    set_handler(m, t, L::GUN_RUN);
    gun_run(m)
}

/// Original: `GunPlatform_Gun_04c776+$4C` (`$04C7C2`).
pub fn gun_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = owner(m, t);
    let go = m.read_u8(p + L::DAMAGED) == 1;
    when(m, t, go, L::GUN_DAMAGED);
    gun_body(m)
}

/// Follows the platform, blinks with its hits, damages whoever touches it and
/// falls with it. Original: `GunPlatform_Gun_04c776+$60` (`$04C7D6`).
pub fn gun_body(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let p = m5_boss::copy_parent(m, t);
    let hit = m.read_u8(p + L::JUST_HIT) != 0;
    m.spend(128 + 16);
    if taken(m, hit, 16) {
        let f = m.read_u8(t + L::DRAW_FLAGS);
        m.write_u8(t + L::DRAW_FLAGS, f | L::BLINK_CHILD);
    }
    for (f, at) in L::GUN_OFFSET.into_iter().zip([L::X, L::Y]) {
        let d = m.read_u16(t + f);
        add16(m, t + at, d);
    }
    anim::step(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let go = owner_state(m, t) == L::ST_DEAD;
    when(m, t, go, L::PART_GONE);
    let go = boss_part::parent_gone(m, t);
    when(m, t, go, L::PART_GONE);
    m.spend(RTS);
    Flow::Return
}

/// Damaged cannon. Original: `GunPlatform_GunDamaged_04c832`.
pub fn gun_damaged(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    anim::start(m, t, L::GUN_DAMAGED_SCRIPT);
    set_handler(m, t, L::GUN_DAMAGED_RUN);
    gun_body(m)
}

// --- Auxiliares --------------------------------------------------------------------

/// Script by its own damage and variant. Original:
/// `GunPlatform_SpriteByStateVariant_04c98a`.
pub fn sprite_by_variant(m: &mut impl Memory, t: u32, table: u32) {
    m.spend(116);
    sprite_from(m, t, t, table);
}

/// Script by the parent's damage and its own variant. Original:
/// `GunPlatform_SpriteByParentState_04c9ae`.
pub fn sprite_by_parent(m: &mut impl Memory, t: u32, table: u32) {
    m.spend(132);
    let p = owner(m, t);
    sprite_from(m, t, p, table);
}

fn sprite_from(m: &mut impl Memory, t: u32, who: u32, table: u32) {
    let k = u32::from(m.read_u8(who + L::DAMAGED));
    let row = m.read_u32(table + k * 4);
    let v = u32::from(m.read_u16(t + L::VARIANT));
    let s = m.read_u32(row + v * 4);
    anim::start(m, t, s);
}

/// Is the wait over? Original: `GunPlatform_TickTimer_04c9d6` (C).
pub fn tick_idle(m: &mut impl Memory, t: u32) -> bool {
    m.spend(12);
    add16(m, t + L::IDLE_TIMER, 0xFFFF);
    let wait = m.read_u16(t + L::IDLE_TIMER) as i16 > 0;
    if branch(m, wait) {
        m.spend(36);
        return false;
    }
    m.spend(48);
    m.write_u16(t + L::IDLE_TIMER, 0);
    true
}

/// Time to fire? Original: `GunPlatform_TickFireInterval_04c9ee` (C).
pub fn tick_fire(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36);
    add16(m, t + L::FIRE_COUNT, 1);
    let wait = (m.read_u16(t + L::FIRE_COUNT) as i16) < m.read_u16(t + L::FIRE_PERIOD) as i16;
    if branch(m, wait) {
        m.spend(36);
        return false;
    }
    m.spend(48);
    m.write_u16(t + L::FIRE_COUNT, 0);
    true
}

/// Wait by difficulty. Original: `GunPlatform_LoadIdleTimer_04ca0e`.
pub fn load_idle_timer(m: &mut impl Memory, t: u32) {
    m.spend(76);
    let n = soldier::by_difficulty(m, t, L::IDLE_TIMES);
    m.write_u16(t + L::IDLE_TIMER, n);
    m.write_u8(t + L::SHOT_PARITY, 0);
}

/// Shots and rate by difficulty. Original:
/// `GunPlatform_LoadBurstParams_04ca24`.
pub fn load_burst(m: &mut impl Memory, t: u32) {
    m.spend(124);
    let n = soldier::by_difficulty(m, t, L::BURST_SHOTS);
    m.write_u8(t + L::SHOTS, n as u8);
    let p = soldier::by_difficulty(m, t, L::FIRE_PERIODS);
    m.write_u16(t + L::FIRE_PERIOD, p);
    m.write_u16(t + L::FIRE_COUNT, 0);
}

/// Erases the platform's cells from the map. Original:
/// `GunPlatform_RegisterKill_04ca4a`.
pub fn kill_cells(m: &mut impl Machine, t: u32) {
    m.spend(52);
    scroll::blit_cells(m, t, L::KILL_CELLS);
}

/// Drops the item its parameter says. Original:
/// `GunPlatform_SndByVariant_04ca98`.
pub fn drop_item(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(48);
    let k = m.read_u8(t + L::DROP_KIND);
    items::spawn_here(m, t, k, L::DROP_FIELD)
}
