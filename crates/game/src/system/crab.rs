//! Crab: waits for the player, charges, stops and (depending on its parameter)
//! goes back; or patrols from side to side. Two claws and three legs hang from
//! it: the legs lunge at the player when it attacks and end up loose as pieces
//! that do damage. Killed, it bursts; without ground, it falls and splashes.
//! Original: `Crab_*` (`$07CF02`–`$07DFA6`).

use super::{anim, collision, explosion, fort, grunt, hits, items, manual_icons, motion, pickup, platforms, player_death, rng, slug, soldier, sound, spawner, tasks, trig};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{collision as C, crab as L, fort::HIT_SOUNDS, task as T, PLAYER_ENTITY};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

/// The body as seen from a leg (owner of its claw).
fn body(m: &mut impl Memory, t: u32) -> u32 {
    let p = owner(m, t);
    owner(m, p)
}

fn attr(m: &mut impl Memory, t: u32, (attr, layer): (u16, u16)) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | layer);
}

fn child(m: &mut impl Memory, t: u32, routine: u32) -> u32 {
    let c = tasks::spawn(m, routine, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

fn set_flag(m: &mut impl Memory, a: u32, bits: u8) {
    let f = m.read_u8(a);
    m.write_u8(a, f | bits);
}

fn clear_flag(m: &mut impl Memory, a: u32, bits: u8) {
    let f = m.read_u8(a);
    m.write_u8(a, f & !bits);
}

fn facing(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & 1 != 0
}

/// `v`, with its sign changed when facing the other way.
fn turned(m: &mut impl Memory, t: u32, v: u16) -> u16 {
    if facing(m, t) { v.wrapping_neg() } else { v }
}

/// `$027CEE`.
fn move_free(m: &mut impl Machine, t: u32) -> bool {
    let mut r = m.regs();
    r.a[5] = C::SCRATCH_BASE;
    m.set_regs(r);
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at))
}

// --- Body ---------------------------------------------------------------------

/// Graphic, priority, state and health common to both setups.
fn body_init(m: &mut impl Machine, t: u32) {
    claw_gfx(m, t);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::DONE, 0);
}

fn claw_gfx(m: &mut impl Machine, t: u32) {
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::PRIO_TIMER, L::PRIO);
    slug::add_timer(m, t);
}

/// Setup of the one that waits and charges: `kind` 0 = also waits for the
/// scroll to arrive. Original: `Crab_Tmpl138_07cf02` y `Crab_Tmpl139_07cf0c`.
pub fn spawn(m: &mut impl Machine, kind: u16) -> Flow {
    let t = m.task_register();
    m.spend(if kind == 0 { 22 } else { 12 } + 224);
    m.write_u16(t + L::KIND, kind);
    body_init(m, t);
    let dry = m.read_u8(t + L::P_DRY);
    m.write_u8(t + L::DRY, dry);
    let h = soldier::by_difficulty(m, t, L::HEALTHS);
    m.write_u16(t + L::HEALTH, h);
    manual_icons::stop_motion(m, t);
    let f = m.read_u8(t + L::P_FACING);
    m.write_u8(t + L::FACING, f);
    set_handler(m, t, L::SPAWN_CLAWS);
    Flow::Return
}

/// On the ground, with its two claws.
fn settle(m: &mut impl Machine, t: u32) {
    collision::snap_to_ground(m, t);
    attr(m, t, L::BODY_ATTR);
    for c in L::CLAWS {
        child(m, t, c);
    }
}

/// Original: `Crab_SpawnClaws_07cf5c`.
pub fn spawn_claws(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    settle(m, t);
    idle(m)
}

/// Original: `Crab_Idle_07cf98`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    m.write_u8(t + L::SIDE, 0);
    m.write_u16(t + L::SWAY, 0);
    anim::start(m, t, L::S_STAND);
    set_handler(m, t, L::IDLE_RUN);
    idle_run(m)
}

/// Nearest player in X (player 2 if there is none, like the original).
fn nearest(m: &mut impl Memory, t: u32) -> u32 {
    pickup::nearest_player_x(m, t).unwrap_or(PLAYER_ENTITY[1])
}

/// Attacks when the player comes from the left closer than `P_TRIGGER`; class 0
/// first waits for the scroll to reach that same value. Original:
/// `Crab_Idle_07cf98+$1C` (`$07CFB4`).
pub fn idle_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let trigger = m.read_u16(t + L::P_TRIGGER) as i16;
    let kind = m.read_u16(t + L::KIND);
    let scroll = m.read_u16(L::SCROLL_X) as i16;
    if branch(m, kind != 0) || {
        m.spend(28);
        !branch(m, scroll < trigger)
    } {
        m.spend(52);
        let p = nearest(m, t);
        let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X)) as i16;
        if taken(m, d <= trigger, 52) {
            m.write_u8(t + L::STATE, L::ST_ATTACK);
            m.write_u16(t + L::DIST, 0);
            set_handler(m, t, L::CHARGE);
        }
    }
    take_hits(m, t);
    body_tail(m, t)
}

/// Hits: they only sound ([`body_tail`] checks the health).
fn take_hits(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, HIT_SOUNDS);
        clear_flag(m, t + L::FLAGS_13, L::HIT);
    }
}

/// End of every body state: falls without ground, dies without health and is
/// removed out of view.
fn body_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let go = collision::probe_floor_regs(m);
    when(m, t, go, L::KNOCK);
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::DEATH);
    cull(m, t, L::MARGINS)
}

fn cull(m: &mut impl Memory, t: u32, margins: u32) -> Flow {
    m.spend(40);
    let go = items::out_of_view(m, t, Some(margins));
    when(m, t, go, L::OUT);
    m.spend(16);
    Flow::Return
}

/// Starts walking from rest with acceleration `a` (by facing).
fn start_walk(m: &mut impl Memory, t: u32, a: u16) {
    let right = facing(m, t);
    taken(m, right, 12);
    let a = turned(m, t, a);
    m.write_u16(t + L::ACC_X, a);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::SWAY, 0);
}

/// With the speed outside `[min, max]` stops accelerating and goes at `v`.
fn limit(m: &mut impl Memory, t: u32, out: bool, v: u16) {
    if out {
        let right = facing(m, t);
        taken(m, right, 12);
        m.write_u16(t + L::ACC_X, 0);
        let v = turned(m, t, v);
        m.write_u16(t + L::VEL_X, v);
    }
}

fn limit_run(m: &mut impl Memory, t: u32, v: u16) {
    let x = m.read_u16(t + L::VEL_X) as i16;
    m.spend(16);
    if !branch(m, x < -L::MAX_VEL) {
        m.spend(16);
        branch(m, x < L::MAX_VEL);
    }
    let out = !(-L::MAX_VEL..L::MAX_VEL).contains(&x);
    m.spend(if out { 40 } else { 0 });
    limit(m, t, out, v);
}

/// Adds the speed to the distance; returns its absolute value.
fn add_distance(m: &mut impl Memory, t: u32) -> i16 {
    let v = m.read_u16(t + L::VEL_X);
    add16(m, t + L::DIST, v);
    let d = m.read_u16(t + L::DIST) as i16;
    taken(m, d < 0, 4);
    d.wrapping_abs()
}

/// Original: `Crab_Charge_07d056`.
pub fn charge(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    manual_icons::stop_motion(m, t);
    start_walk(m, t, L::ACCEL.wrapping_neg());
    m.spend(124);
    m.write_u8(t + L::SIDE, 0);
    anim::start(m, t, L::S_BACKWARD);
    set_handler(m, t, L::CHARGE_RUN);
    charge_run(m)
}

/// Until it hits something or covers 96 pixels. Original:
/// `Crab_Charge_07d056+$40` (`$07D096`).
pub fn charge_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let wall = motion::walk_c(m, t);
    if taken(m, wall, 12) {
        m.write_u8(t + L::SIDE, 0xFF);
    }
    limit_run(m, t, L::MAX_VEL.wrapping_neg() as u16);
    anim::step(m, t);
    m.spend(28);
    let side = m.read_u8(t + L::SIDE) != 0;
    if branch(m, side) || {
        m.spend(36);
        let far = add_distance(m, t) >= L::CHARGE_DIST;
        m.spend(8);
        !branch(m, !far)
    } {
        m.spend(36 + 52);
        m.write_u8(t + L::STATE, L::ST_REACHED);
        m.write_u8(t + L::SIDE, 0);
        let d = m.read_u16(t + L::DIST) as i16;
        taken(m, d < 0, 4);
        let d = d.wrapping_abs();
        m.write_u16(t + L::RANGE, d as u16);
        m.write_u16(t + L::TIMER, L::REACHED_FRAMES);
        set_handler(m, t, L::PAUSE);
    }
    take_hits(m, t);
    body_tail(m, t)
}

/// Stands still and silences its steps.
fn stand(m: &mut impl Machine, t: u32) {
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::SWAY, 0);
    sound::stop(m, L::WALK_SOUND);
    anim::start(m, t, L::S_STAND);
}

/// Stopped after the charge (or already back). Original: `Crab_Pause_07d178`.
pub fn pause(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    stand(m, t);
    set_handler(m, t, L::PAUSE_RUN);
    pause_run(m)
}

/// Original: `Crab_Pause_07d178+$26` (`$07D19E`).
pub fn pause_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let returns = m.read_u8(t + L::P_RETURNS) != 0;
    let home = m.read_u8(t + L::STATE) == L::ST_HOME;
    if !branch(m, !returns) && {
        m.spend(16);
        !branch(m, home)
    } {
        m.spend(12);
        add16(m, t + L::TIMER, 0xFFFF);
        let end = m.read_u16(t + L::TIMER) == 0;
        if taken(m, end, 52) {
            m.write_u8(t + L::STATE, L::ST_RETREAT);
            m.write_u16(t + L::DIST, 0);
            set_handler(m, t, L::RETREAT);
        }
    }
    take_hits(m, t);
    body_tail(m, t)
}

/// Goes back the way it came. Original: `Crab_Retreat_07d22e`.
pub fn retreat(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    manual_icons::stop_motion(m, t);
    start_walk(m, t, L::ACCEL);
    m.spend(112);
    anim::start(m, t, L::S_FORWARD);
    set_handler(m, t, L::RETREAT_RUN);
    retreat_run(m)
}

/// Original: `Crab_Retreat_07d22e+$3C` (`$07D26A`).
pub fn retreat_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let wall = motion::walk_c(m, t);
    if taken(m, wall, 40) {
        m.write_u8(t + L::STATE, L::ST_HOME);
        set_handler(m, t, L::PAUSE);
    }
    limit_run(m, t, L::MAX_VEL as u16);
    m.spend(52 + 12);
    anim::step(m, t);
    let d = add_distance(m, t);
    let back = d >= m.read_u16(t + L::RANGE) as i16;
    if taken(m, back, 40) {
        m.write_u8(t + L::STATE, L::ST_HOME);
        set_handler(m, t, L::PAUSE);
    }
    take_hits(m, t);
    body_tail(m, t)
}

/// Dies: an explosion and its animation. Original: `Crab_Death_07d332`.
pub fn death(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    child(m, t, L::EXPLOSION);
    m.write_u8(t + L::STATE, L::ST_DEAD);
    clear_flag(m, t + L::FLAGS_12, L::SOLID);
    anim::start(m, t, L::S_DEATH);
    sound::stop(m, L::WALK_SOUND);
    set_handler(m, t, L::DEATH_RUN);
    death_run(m)
}

/// Original: `Crab_Death_07d332+$3A` (`$07D36C`).
pub fn death_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::EXPLODE);
    m.spend(16);
    let go = collision::probe_floor_regs(m);
    when(m, t, go, L::EXPLODE);
    cull(m, t, L::MARGINS)
}

/// Bursts into pieces. Original: `Crab_Explode_07d3b0`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    attr(m, t, L::DIE_ATTR);
    spawner::install(m, t, L::DIE_FX);
    sound::play(m, L::DIE_SOUND);
    explosion::start(m, L::EXPLOSION_KIND)
}

/// Loses the ground and falls. Original: `Crab_Knockback_07d3e2`.
pub fn knock(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(216);
    m.write_u8(t + L::DONE, 0);
    m.write_u8(t + L::STATE, L::ST_FALLING);
    clear_flag(m, t + L::FLAGS_12, L::SOLID);
    let v = m.read_u16(t + L::VEL_X) as i16 >> 1;
    m.write_u16(t + L::VEL_X, v as u16);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u16(t + L::ACC_Y, L::FALL_GRAVITY);
    attr(m, t, L::FALL_ATTR);
    anim::start(m, t, L::S_FALL);
    sound::stop(m, L::WALK_SOUND);
    set_handler(m, t, L::KNOCK_RUN);
    knock_run(m)
}

/// Has it just reached the water level? (only once).
fn reaches_water(m: &mut impl Memory, t: u32) -> bool {
    let above = m.read_u16(t + L::Y) as i16 > L::WATER_Y;
    let done = m.read_u8(t + L::DONE) != 0;
    if branch(m, above) || {
        m.spend(12);
        branch(m, done)
    } {
        return false;
    }
    m.write_u8(t + L::DONE, 0xFF);
    true
}

fn ring(m: &mut impl Memory, t: u32, routine: u32) {
    let c = child(m, t, routine);
    m.write_u16(c + L::ATTR, L::RING_ATTR);
}

/// Original: `Crab_Knockback_07d3e2+$54` (`$07D436`).
pub fn knock_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    set_flag(m, t + L::FLAGS_13, L::FREE_MOVE);
    move_free(m, t);
    clear_flag(m, t + L::FLAGS_13, L::FREE_MOVE);
    explosion::follow_layer(m, t);
    anim::step(m, t);
    if reaches_water(m, t) {
        m.spend(24);
        let wet = m.read_u8(t + L::DRY) == 0;
        if taken(m, wet, 64) {
            ring(m, t, L::RING_BODY);
        }
    }
    cull(m, t, L::FALL_MARGINS)
}

/// Out of view: tells claws and legs and is removed. Original:
/// `Crab_MarkDetached_07dba2` (falls into `Crab_Free_07dba8`).
pub fn out(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    m.write_u8(t + L::STATE, L::ST_OUT);
    tasks::finish(m)
}

// --- Claws -----------------------------------------------------------------------

/// Setup of claw `k` (0 front, with the three legs; 1 rear). Original:
/// `Crab_Claw_Init_07d4aa` y `+$76` (`$07D520`).
pub fn claw(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 334 } else { 180 });
    claw_gfx(m, t);
    manual_icons::stop_motion(m, t);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::DONE, 0);
    m.write_u16(t + L::SIDE, k as u16);
    m.write_u16(t + L::LAYER, L::CLAW_LAYERS[k]);
    if k == 0 {
        for leg in L::LEGS {
            child(m, t, leg);
        }
    }
    anim::start(m, t, L::S_CLAW[k]);
    set_handler(m, t, L::CLAW_FOLLOW);
    claw_follow(m)
}

/// Follows the body, blinks with it and animates; has the script ended?
fn claw_frame(m: &mut impl Machine, t: u32) -> bool {
    m.spend(48);
    claw_pos(m, t);
    let p = owner(m, t);
    let blink = m.read_u8(p + L::DRAW_FLAGS) & L::BLINK != 0;
    if taken(m, blink, 16) {
        set_flag(m, t + L::DRAW_FLAGS, L::BLINK_CHILD);
    }
    m.spend(16);
    anim::step(m, t)
}

/// Is the body gone (dead, falling or out of view)?
fn body_gone(m: &mut impl Memory, body: u32) -> bool {
    let st = m.read_u8(body + L::STATE);
    branch(m, st == L::ST_DEAD)
        || {
            m.spend(16);
            branch(m, st == L::ST_FALLING)
        }
        || {
            m.spend(16);
            !branch(m, st != L::ST_OUT)
        }
}

fn claw_tail(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(32);
    let p = owner(m, t);
    if body_gone(m, p) {
        m.spend(28);
        set_handler(m, t, L::FREE);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `Crab_Claw_Follow_07d564`.
pub fn claw_follow(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    claw_frame(m, t);
    m.spend(32);
    let p = owner(m, t);
    let go = m.read_u8(p + L::STATE) == L::ST_ATTACK;
    when(m, t, go, L::CLAW_OPEN);
    claw_tail(m, t)
}

/// Starts this claw's script from `table`, if any.
fn claw_script(m: &mut impl Memory, t: u32, table: u32) {
    let k = u32::from(m.read_u16(t + L::SIDE));
    let s = m.read_u32(table + k * 4);
    let go = s != L::NO_SCRIPT;
    if taken(m, go, 16) {
        anim::start(m, t, s);
    }
}

/// Opens the claw on attacking. Original: `Crab_Claw_Open_07d5c0`.
pub fn claw_open(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50);
    claw_script(m, t, L::CLAW_OPEN_SCRIPTS);
    m.spend(28);
    set_handler(m, t, L::CLAW_OPEN_RUN);
    claw_open_run(m)
}

/// Original: `Crab_Claw_Open_07d5c0+$26` (`$07D5E6`).
pub fn claw_open_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let go = claw_frame(m, t);
    when(m, t, go, L::CLAW_CLOSE);
    claw_tail(m, t)
}

/// Closes it, and it no longer changes. Original: `Crab_Claw_Close_07d638`.
pub fn claw_close(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50);
    claw_script(m, t, L::CLAW_CLOSE_SCRIPTS);
    m.spend(28);
    set_handler(m, t, L::CLAW_CLOSE_RUN);
    claw_close_run(m)
}

/// Original: `Crab_Claw_Close_07d638+$26` (`$07D65E`).
pub fn claw_close_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    claw_frame(m, t);
    claw_tail(m, t)
}

// --- Legs --------------------------------------------------------------------------

/// Setup of leg `k`. Original: `Crab_Leg_Init_07d6a6` (three entries).
pub fn leg(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 2 { 24 } else { 34 } + 196);
    m.write_u16(t + L::KIND, k as u16);
    m.write_u16(t + L::SWAY, L::LEG_DY[k]);
    anim::alloc_entry(m, t, L::LEG_GFX);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::DONE, 0);
    set_flag(m, t + L::FLAGS_6B, L::FLAG_6B_BIT4);
    m.write_u16(t + L::HEALTH, 1);
    manual_icons::stop_motion(m, t);
    let dx = (rng::next(m).0 & 7).wrapping_sub(4);
    m.write_u16(t + L::SIDE, dx);
    anim::start(m, t, L::S_LEG);
    set_handler(m, t, L::LEG_RUN);
    leg_run(m)
}

/// Still until the body attacks. Original: `Crab_Leg_Init_07d6a6+$74`
/// (`$07D71A`).
pub fn leg_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    leg_pos(m, t);
    anim::step(m, t);
    let b = body(m, t);
    let go = m.read_u8(b + L::STATE) == L::ST_ATTACK;
    when(m, t, go, L::LEG_STEP);
    m.spend(16);
    leg_gone(m, t, b);
    m.spend(16);
    Flow::Return
}

/// With body `b` dead, falling or out of view, the leg goes (three tests in a
/// row in the original).
fn leg_gone(m: &mut impl Memory, t: u32, b: u32) {
    let st = m.read_u8(b + L::STATE);
    m.spend(16 + 16);
    for s in [L::ST_DEAD, L::ST_FALLING, L::ST_OUT] {
        when(m, t, st == s, L::FREE);
    }
}

/// Gathers momentum. Original: `Crab_Leg_Step_07d76e`.
pub fn leg_step(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::SPEED, 0);
    anim::start(m, t, L::S_LEG_STEP);
    set_handler(m, t, L::LEG_STEP_RUN);
    leg_step_run(m)
}

/// The tables are indexed by the claw's state (always 0), not the body's.
/// Original: `Crab_Leg_Step_07d76e+$1C` (`$07D78A`).
pub fn leg_step_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    leg_pos(m, t);
    let p = owner(m, t);
    let st = u32::from(m.read_u8(p + L::STATE));
    let leg = u32::from(m.read_u16(t + L::KIND)) * 4;
    let moves = m.read_u32(L::STEP_MOVES + leg) + st * 4;
    let dx = m.read_u16(moves);
    let right = facing(m, t);
    taken(m, right, 4);
    let dx = turned(m, t, dx);
    add16(m, t + L::X, dx);
    let x = m.read_u16(t + L::X);
    m.write_u16(t + L::DIST, x);
    let dy = m.read_u16(moves + 2);
    add16(m, t + L::Y, dy);
    let accel = m.read_u32(L::STEP_ACCELS + leg) + st * 2;
    let a = m.read_u16(accel);
    add16(m, t + L::SPEED, a);
    let r = m.read_u16(t + L::SPEED) as i16;
    let mut angle = m.read_u16(L::STEP_ANGLES + st * 2);
    m.spend(252);
    if taken(m, right, 20) {
        angle = angle.wrapping_neg().wrapping_sub(0x80) & 0xFF;
    }
    m.spend(72);
    let (vx, vy) = trig::polar(m, angle, r);
    m.write_u16(t + L::VEL_X, vx as u16);
    m.write_u16(t + L::VEL_Y, vy as u16);
    integrate(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::DETACH);
    let b = owner(m, p);
    m.spend(48);
    leg_gone(m, t, b);
    let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(t + L::DIST)) as i16;
    m.spend(24 + 8);
    taken(m, d < 0, 4);
    let d = d.wrapping_abs();
    let go = d >= L::STEP_MAX;
    when(m, t, go, L::DETACH);
    m.spend(16);
    Flow::Return
}

/// Comes loose and flies off. Original: `Crab_Leg_Detach_07d898`.
pub fn detach(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(284);
    let r = rng::next(m).0 & 0x7F;
    let vx = (m.read_u16(t + L::VEL_X) as i16 >> 5) as u16;
    m.write_u16(t + L::VEL_X, r.wrapping_add(vx));
    let vy = m.read_u16(t + L::VEL_Y) as i16 >> 4;
    m.write_u16(t + L::VEL_Y, vy as u16);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u16(t + L::ACC_Y, L::LEG_GRAVITY);
    random_palette(m, t, 3);
    attr(m, t, L::SHARD_ATTR);
    let last = m.read_u16(t + L::KIND) == 2;
    m.spend(88);
    if taken(m, last, 20) {
        sound::play(m, L::LEG_SOUND);
    }
    m.write_u16(t + L::KIND, 0);
    m.write_u16(t + L::RANGE, 0xFFFF);
    anim::start(m, t, L::S_SHARD);
    set_handler(m, t, L::SHARD_RUN);
    shard_run(m)
}

/// One of the 4 palettes from `first`.
fn random_palette(m: &mut impl Machine, t: u32, first: u16) {
    let k = u32::from((rng::next(m).0 & 3) + first);
    let p = m.read_u32(L::SHARD_PALETTES + k * 4);
    m.write_u32(t + L::PALETTE, p);
}

/// Flight of a piece: damages whoever it touches until a class 2 or 3 hit
/// deflects it (adding the speed of whatever hit it), and splashes. Original:
/// `Crab_Leg_Detach_07d898+$90` (`$07D928`).
pub fn shard_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    move_free(m, t);
    anim::step(m, t);
    let live = m.read_u16(t + L::RANGE) != 0;
    if taken(m, live, 16) {
        let hit = fort::hit_side(m, t).is_some();
        if taken(m, hit, 68) {
            fort::hit_sound(m, t, HIT_SOUNDS);
            clear_flag(m, t + L::FLAGS_13, L::HIT);
            let kind = m.read_u8(t + L::HIT_KIND);
            if branch(m, kind == 2) || {
                m.spend(16);
                !branch(m, kind != 3)
            } {
                m.spend(132);
                anim::start(m, t, L::S_SHARD_SPENT);
                m.write_u32(t + L::PALETTE, L::SPENT_PALETTE);
                set_flag(m, t + L::FLAGS_13, L::HIT);
                let by = m.read_u32(t + L::HITTER);
                let v = m.read_u16(by + L::VEL_X);
                add16(m, t + L::VEL_X, v);
                m.write_u16(t + L::RANGE, 0);
            }
        }
        m.spend(12);
        let live = m.read_u16(t + L::RANGE) != 0;
        if !branch(m, !live) {
            shard_attacks(m, t);
        }
    }
    m.spend(16);
    if reaches_water(m, t) {
        m.spend(56);
        let b = body(m, t);
        let dry = m.read_u8(b + L::DRY) != 0;
        if branch(m, dry) {
            // The original jumps to the end of the body's fall.
            return cull(m, t, L::FALL_MARGINS);
        }
        m.spend(64);
        ring(m, t, L::RING_LEG);
    }
    m.spend(40);
    let go = items::out_of_view_seen(m, t, Some(L::FALL_MARGINS));
    when(m, t, go, L::FREE);
    m.spend(16);
    Flow::Return
}

/// Tests its attack boxes until one hits.
fn shard_attacks(m: &mut impl Memory, t: u32) {
    m.spend(62);
    let k = u32::from(m.read_u16(t + L::KIND));
    let mut list = m.read_u32(L::SHARD_ATTACKS + k * 4);
    loop {
        let a = m.read_u32(list);
        m.spend(24);
        if branch(m, a == L::END) {
            return;
        }
        m.spend(108);
        m.write_u32(t + L::ATTACK, a);
        slug::clear_flags13(m, t);
        hits::run_attack_list(m, t);
        list += 4;
        let spent = m.read_u8(t + L::FLAGS_13) & L::SPENT != 0;
        if !branch(m, !spent) {
            return;
        }
    }
}

/// Random loose piece (`k`: 0 big, 1 small), harmless. Original:
/// `Crab_Shard_Big_07da46` y `Crab_Shard_Small_07daf4`.
pub fn shard(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(192);
    let (vy, g, mask) = L::SHARDS[k];
    let v = player_death::set_vx_facing(m, t, 0);
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::ACC_Y, g);
    m.write_u16(t + L::ACC_X, 0);
    let vx = rng::next(m).0 & L::SHARD_VEL_X_MASK;
    let r = rng::next(m).0 & mask;
    m.write_u16(t + L::VEL_Y, vy.wrapping_add(r));
    let f = m.read_u8(t + L::FACING) ^ (rng::next(m).0 as u8 & 1);
    m.write_u8(t + L::FACING, f);
    let right = facing(m, t);
    taken(m, right, 12);
    m.spend(252);
    let vx = turned(m, t, vx);
    m.write_u16(t + L::VEL_X, vx);
    random_palette(m, t, 0);
    attr(m, t, L::SHARD_ATTR);
    m.write_u16(t + L::KIND, 0);
    m.write_u16(t + L::RANGE, 0);
    set_flag(m, t + L::FLAGS_13, L::HIT);
    anim::start(m, t, L::S_SHARD_SPENT);
    set_handler(m, t, L::SHARD_RUN);
    shard_run(m)
}

// --- Patrol -----------------------------------------------------------------------

/// Setup of the patrolling one: speed by parameter, facing the centre of the
/// screen. Original: `Crab_Tmpl140_07dc3e`.
pub fn patrol_spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(278);
    body_init(m, t);
    let h = soldier::by_difficulty(m, t, L::HEALTHS);
    m.write_u16(t + L::HEALTH, h);
    let d = soldier::by_difficulty(m, t, L::SIGHTS);
    m.write_u16(t + L::SIGHT, d);
    manual_icons::stop_motion(m, t);
    let v = u16::from(m.read_u8(t + L::P_TRIGGER)) << 4;
    m.write_u16(t + L::MAX_SPEED, v);
    m.write_u16(t + L::MIN_SPEED, v.wrapping_neg());
    let right = m.read_u16(t + L::X) as i16 >= L::MIDDLE_X;
    taken(m, right, 12);
    m.spend(44);
    m.write_u8(t + L::FACING, u8::from(right));
    set_handler(m, t, L::PATROL);
    Flow::Return
}

/// Starts walking. Original: `Crab_Patrol_Walk_07dcb6`.
pub fn patrol(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(192);
    settle(m, t);
    start_walk(m, t, L::ACCEL);
    m.spend(156);
    m.write_u8(t + L::SIDE, 0);
    m.write_u16(t + L::DIST, 0);
    let dry = m.read_u8(t + L::P_PATROL_DRY);
    m.write_u8(t + L::DRY, dry);
    anim::start(m, t, L::S_FORWARD);
    set_handler(m, t, L::PATROL_RUN);
    patrol_run(m)
}

fn limit_patrol(m: &mut impl Memory, t: u32, v: u32) {
    let x = m.read_u16(t + L::VEL_X) as i16;
    let (max, min) = (m.read_u16(t + L::MAX_SPEED) as i16, m.read_u16(t + L::MIN_SPEED) as i16);
    m.spend(24);
    let out = branch(m, x > max) || {
        m.spend(12);
        !branch(m, x >= min)
    };
    m.spend(if out { 48 } else { 0 });
    let v = m.read_u16(t + v);
    limit(m, t, out, v);
}

/// Walks until it hits something or gets near the player. Original:
/// `Crab_Patrol_Walk_07dcb6+$80` (`$07DD36`).
pub fn patrol_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = motion::walk_c(m, t);
    when(m, t, go, L::PATROL_PAUSE);
    limit_patrol(m, t, L::MAX_SPEED);
    m.spend(16);
    anim::step(m, t);
    take_hits(m, t);
    m.spend(16);
    let go = sees_player(m, t);
    when(m, t, go, L::PATROL_PAUSE);
    body_tail(m, t)
}

/// Stops. Original: `Crab_Patrol_Pause_07dde0`.
pub fn patrol_pause(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    stand(m, t);
    set_handler(m, t, L::PATROL_PAUSE_RUN);
    patrol_pause_run(m)
}

/// After a second it goes backwards, unless it already hit something on the way
/// back. Original: `Crab_Patrol_Pause_07dde0+$26` (`$07DE06`).
pub fn patrol_pause_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    take_hits(m, t);
    m.spend(16);
    let again = m.read_u8(t + L::DONE) != 0xFF;
    if taken(m, again, 28 + 16) {
        add16(m, t + L::DIST, 1);
        let go = m.read_u16(t + L::DIST) as i16 >= L::PATROL_FRAMES;
        when(m, t, go, L::PATROL_BACK);
        sees_player(m, t);
    }
    body_tail(m, t)
}

/// Retrocede. Original: `Crab_Patrol_WalkBack_07de8e`.
pub fn patrol_back(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    manual_icons::stop_motion(m, t);
    start_walk(m, t, L::ACCEL.wrapping_neg());
    m.spend(112);
    anim::start(m, t, L::S_BACKWARD);
    set_handler(m, t, L::PATROL_BACK_RUN);
    patrol_back_run(m)
}

/// Original: `Crab_Patrol_WalkBack_07de8e+$3C` (`$07DECA`).
pub fn patrol_back_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let wall = motion::walk_c(m, t);
    if taken(m, wall, 40) {
        m.write_u8(t + L::DONE, 0xFF);
        set_handler(m, t, L::PATROL_PAUSE);
    }
    limit_patrol(m, t, L::MIN_SPEED);
    m.spend(16);
    anim::step(m, t);
    take_hits(m, t);
    body_tail(m, t)
}

// --- Auxiliares -----------------------------------------------------------------------

/// Position += speed (1/256). Original: `Crab_IntegrateVelFrac_07dbb0`.
pub fn integrate(m: &mut impl Memory, t: u32) {
    m.spend(156);
    for k in 0..2 {
        grunt::move_axis(m, t, k);
    }
}

/// The leg at its place on the claw; the third one also follows the body's
/// sway. Original: `Crab_Leg_PosFromParent_07dbda`.
pub fn leg_pos(m: &mut impl Memory, t: u32) {
    m.spend(160);
    let p = owner(m, t);
    let x = m.read_u16(p + L::X).wrapping_add(m.read_u16(t + L::SIDE));
    m.write_u16(t + L::X, x);
    let mut y = m.read_u16(p + L::Y);
    let last = m.read_u16(t + L::KIND) == 2;
    if taken(m, last, 28) {
        let b = owner(m, p);
        y = y.wrapping_add(m.read_u16(b + L::SWAY));
    }
    let y = y.wrapping_add(m.read_u16(t + L::SWAY));
    m.write_u16(t + L::Y, y);
    let a = m.read_u16(p + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::LEG_LAYER);
}

/// The claw at its place on the body. Original:
/// `Crab_Claw_PosFromParent_07dc1a`.
pub fn claw_pos(m: &mut impl Memory, t: u32) {
    m.spend(124);
    let p = owner(m, t);
    let x = m.read_u16(p + L::X);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(p + L::Y).wrapping_add(m.read_u16(p + L::SWAY));
    m.write_u16(t + L::Y, y);
    let a = m.read_u16(p + L::ATTR).wrapping_add(m.read_u16(t + L::LAYER));
    m.write_u16(t + L::ATTR, a);
}

/// Has it just seen the player? Starts attacking (only once) and resets the
/// counter while searching. Original: `Crab_Patrol_PlayerNear_07df6c` (C).
pub fn sees_player(m: &mut impl Memory, t: u32) -> bool {
    let seen = m.read_u8(t + L::STATE) == L::ST_ATTACK;
    m.spend(16);
    if branch(m, seen) {
        m.spend(36);
        return false;
    }
    m.write_u16(t + L::DIST, 0);
    let p = nearest(m, t);
    let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X)) as i16;
    m.spend(52 + 12);
    taken(m, d < 0, 4);
    let sight = m.read_u16(t + L::SIGHT);
    if branch(m, d.wrapping_abs() as u16 > sight) {
        m.spend(36);
        return false;
    }
    m.spend(48);
    m.write_u8(t + L::STATE, L::ST_ATTACK);
    true
}
