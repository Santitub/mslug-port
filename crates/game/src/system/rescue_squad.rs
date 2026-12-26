//! Rescue squad and flying transport (miniboss scene): the breakable targets
//! that release smoke on dying (by type), the immortal decoy that only moves
//! with the scene and the flying transport that goes up and down between two
//! heights, glides and drops its load.
//!
//! Original: `asm/enemies/squad/rescue_squad_084836.s` (`TaskHandler_084db0` …
//! `TaskHandler_0850c6`) and the flight helpers of
//! `asm/enemies/bosses/m4_carrier_boss_helpers_085134.s`
//! (`Flight_WobbleArm_085ee8` … `Flight_AltitudeCheck_085f60`).

use super::{anim, contact, fort, fortress, items, layer, manual_icons, motion, platforms, rng, score, scroll, soldier, sound,
            spawner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{fort as F, rescue_squad as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn full_size(m: &mut impl Memory, t: u32) {
    m.write_u8(t + F::SHRINK_Y, F::FULL_SIZE);
    m.write_u8(t + F::SHRINK_X, F::FULL_SIZE);
    m.write_u8(t + F::FLIP, 0);
}

/// Breakable target: its type (`KIND`, 0–2) picks hit box, smoke and margins;
/// the health comes in `HP_BYTE`. Original: `TaskHandler_084db0`.
pub fn target(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 108);
    full_size(m, t);
    let k = usize::from(m.read_u8(t + L::KIND).min(2));
    if !taken(m, k == 0, 118) {
        m.spend(16);
        if !taken(m, k == 1, 118) {
            m.spend(108);
        }
    }
    let (hitbox, smoke, margins) = L::TARGETS[k];
    m.write_u32(t + F::HITBOX, hitbox);
    m.write_u32(t + L::SMOKE, smoke);
    m.write_u32(t + L::MARGINS, margins);
    let mut r = m.regs();
    r.a[0] = margins;
    m.set_regs(r);
    let hp = u16::from(m.read_u8(t + L::HP_BYTE));
    m.write_u16(t + F::HP, hp);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::TARGET_SCRIPT);
    m.write_u32(t + T::HANDLER, L::TARGET_RUN);
    target_run(m)
}

/// On dying releases its smoke `COUNT` times and is removed; also when out of
/// view. Original: `TaskHandler_084db0` (from `$084E5A`).
pub fn target_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 16);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = fort::take_hit(m, t, Some(F::HIT_SOUNDS));
    if taken(m, hit, 52) {
        fort::clear_hit(m, t);
    }
    let dead = fort::dead(m, t);
    if taken(m, dead, 16) {
        let smoke = m.read_u32(t + L::SMOKE);
        let mut left = m.read_u8(t + L::COUNT) != 0;
        branch(m, !left);
        while left {
            m.spend(48);
            spawner::install(m, t, smoke);
            let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
            m.write_u8(t + L::COUNT, n);
            left = taken(m, n != 0, 10);
        }
        m.spend(8);
        return tasks::finish(m);
    }
    let margins = m.read_u32(t + L::MARGINS);
    m.spend(32);
    let out = items::out_of_view(m, t, Some(margins));
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Decoy: it cannot be killed, only moves with the scene until out of view.
/// Original: `TaskHandler_084ec2`.
pub fn decoy(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    let rec = m.read_u32(t + F::REC_PTR);
    fort::place_from_record(m, t, rec);
    anim::start(m, t, L::DECOY_SCRIPT);
    full_size(m, t);
    m.write_u32(t + T::HANDLER, L::DECOY_RUN);
    decoy_run(m)
}

pub fn decoy_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let f = m.read_u8(t + F::FLAGS2) & !(F::HIT | F::DEAD);
    m.write_u8(t + F::FLAGS2, f);
    m.write_u16(t + F::HP, L::DECOY_HP);
    let mut r = m.regs();
    r.a[0] = L::DECOY_MARGINS;
    m.set_regs(r);
    let out = items::out_of_view(m, t, Some(L::DECOY_MARGINS));
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

// ---------------------------------------------------------------------
// Flying carrier
// ---------------------------------------------------------------------

/// `d3`/`d4` with which the original enters (for the step with collision).
fn entry_at(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

fn probe_move(m: &mut impl Memory, t: u32, at: (u16, u16)) {
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

/// If not wobbling, now and then starts to. Original:
/// `Flight_WobbleArm_085ee8`.
fn wobble_arm(m: &mut impl Memory, t: u32) {
    m.spend(16 + 16);
    let busy = m.read_u16(t + L::TIMER) as i16 > 0;
    if branch(m, busy) {
        return;
    }
    m.spend(24);
    let (v, _) = rng::next(m);
    if taken(m, v & L::WOBBLE_MASK == 0, 12) {
        m.write_u16(t + L::TIMER, L::WOBBLE_STEPS);
    }
}

/// One step of the wobble: moves one pixel up or down without touching its
/// speed. Original: `Flight_WobbleStep_085f08`.
fn wobble_step(m: &mut impl Memory, t: u32, at: (u16, u16)) {
    m.spend(16 + 16);
    let n = m.read_u16(t + L::TIMER);
    if branch(m, n as i16 <= 0) {
        return;
    }
    let n = n.wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    m.spend(36 + 92);
    taken(m, n & 1 == 0, 4);
    let v = if n & 1 != 0 { L::WOBBLE_VEL } else { L::WOBBLE_VEL.wrapping_neg() };
    let saved = m.read_u16(t + L::VEL_Y);
    m.write_u16(t + L::VEL_Y, v);
    probe_move(m, t, at);
    m.write_u16(t + L::VEL_Y, saved);
}

/// Publishes its deck as a platform. Original: `Flight_HitboxParams_085f44`.
fn deck(m: &mut impl Memory, t: u32) {
    m.spend(76);
    let x = m.read_u16(t + F::X).wrapping_sub(L::DECK_DX);
    let y = m.read_u16(t + F::Y);
    platforms::record(m, t, x, y, L::DECK_W);
}

/// Has it reached the height at which it turns back? Original:
/// `Flight_AltitudeCheck_085f60`.
fn at_turn(m: &mut impl Memory, t: u32) -> bool {
    m.spend(124 + 4 + 36);
    let (x, y) = (m.read_u16(t + F::X), m.read_u16(t + F::Y));
    let (_, wy) = fortress::from_screen(m, x, y);
    let wy = wy as i16;
    let up = (u16::from(m.read_u8(t + L::TURN_UP)) << 4) as i16;
    let down = (u16::from(m.read_u8(t + L::TURN_DOWN)) << 4) as i16;
    let falling = m.read_u16(t + L::VEL_Y) & 0x8000 != 0;
    if !branch(m, !falling) {
        !branch(m, down <= wy)
    } else {
        branch(m, up >= wy)
    }
}

fn leave_if_out(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(40);
    let out = items::out_of_view(m, t, Some(L::FLYER_MARGINS));
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Transport setup: by its height starts going down or up. Original:
/// `TaskHandler_084f26`.
pub fn flyer(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92 + 44);
    anim::alloc_entry(m, t, L::FLYER_GFX);
    m.write_u16(t + L::TIMER, 0);
    m.write_u16(t + L::ATTR, L::FLYER_ATTR);
    manual_icons::stop_motion(m, t);
    deck(m, t);
    let turn = at_turn(m, t);
    branch(m, !turn);
    let next = if turn { L::DESCEND } else { L::CLIMB };
    m.write_u32(t + T::HANDLER, next);
    Flow::Return
}

fn flap(m: &mut impl Machine, script: u32, down: bool) -> u32 {
    let t = m.task_register();
    sound::play(m, L::SND_FLAP);
    anim::start(m, t, script);
    let v = u16::from(m.read_u8(t + L::SPEED)) << 3;
    m.write_u16(t + L::VEL_Y, if down { v.wrapping_neg() } else { v });
    t
}

/// One frame of flight; `turn_when` = whether it starts gliding on reaching the
/// turning height (`true`) or on leaving it (`false`).
fn fly(m: &mut impl Machine, turn_when: bool) -> Flow {
    let t = m.task_register();
    m.spend(96);
    let at = entry_at(m);
    probe_move(m, t, at);
    wobble_arm(m, t);
    wobble_step(m, t, at);
    anim::step(m, t);
    deck(m, t);
    let go = at_turn(m, t) == turn_when;
    when(m, t, go, L::GLIDE);
    leave_if_out(m, t)
}

/// Sube. Original: `TaskHandler_084f5e`.
pub fn climb(m: &mut impl Machine) -> Flow {
    m.spend(124);
    let t = flap(m, L::CLIMB_SCRIPT, false);
    m.write_u32(t + T::HANDLER, L::CLIMB_RUN);
    climb_run(m)
}

pub fn climb_run(m: &mut impl Machine) -> Flow {
    fly(m, true)
}

/// Does task `t` come before the next one in the list (lower priority)?
/// Original: `$0006F0`.
fn before_next(m: &mut impl Memory, t: u32) -> bool {
    m.spend(40 + 16);
    let next = m.read_u32(t + T::NEXT);
    let c = m.read_u8(t + T::PRIORITY) < m.read_u8(next + T::PRIORITY);
    // The caller's `bcs`.
    branch(m, c)
}

/// Goes down; if the camera has not yet passed `DROP_PROGRESS`, drops the load.
/// Original: `TaskHandler_084fca`.
pub fn descend(m: &mut impl Machine) -> Flow {
    m.spend(132 + 28);
    let t = flap(m, L::DESCEND_SCRIPT, true);
    let early = m.read_u16(L::PROGRESS) as i16 <= L::DROP_PROGRESS;
    if taken(m, early, 16) && !before_next(m, t) {
        m.spend(48);
        let c = tasks::spawn(m, L::CARGO, t);
        anim::copy_sprite_pos(m, t, c);
    }
    m.write_u32(t + T::HANDLER, L::DESCEND_RUN);
    descend_run(m)
}

pub fn descend_run(m: &mut impl Machine) -> Flow {
    fly(m, false)
}

/// Glides with the scene for a few frames. Original: `TaskHandler_085062`.
pub fn glide(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    sound::play(m, L::SND_GLIDE);
    anim::start(m, t, L::GLIDE_SCRIPT);
    m.write_u16(t + L::TIMER, L::GLIDE_FRAMES);
    m.write_u32(t + T::HANDLER, L::GLIDE_RUN);
    glide_run(m)
}

pub fn glide_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    let at = entry_at(m);
    platforms::move_with_scene(m, t);
    wobble_step(m, t, at);
    anim::step(m, t);
    deck(m, t);
    let done = m.read_u16(t + L::TIMER) as i16 <= 0;
    when(m, t, done, L::HOVER);
    leave_if_out(m, t)
}

/// Stays still and then goes up or down again by its height. Original:
/// `TaskHandler_0850c6`.
pub fn hover(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::start(m, t, L::GLIDE_SCRIPT);
    m.write_u16(t + L::TIMER, L::HOVER_FRAMES);
    m.write_u32(t + T::HANDLER, L::HOVER_RUN);
    hover_run(m)
}

pub fn hover_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    deck(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, (n as i16) < 0, 16) {
        let turn = at_turn(m, t);
        if !taken(m, turn, 38) {
            m.spend(28);
        }
        let next = if turn { L::DESCEND } else { L::CLIMB };
        m.write_u32(t + T::HANDLER, next);
    }
    leave_if_out(m, t)
}

/// The load only settles into its loop on the next frame. Original:
/// `SetTaskHandler_08512c`.
pub fn cargo(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    m.write_u32(t + T::HANDLER, L::CARGO_RUN);
    Flow::Return
}

// ---------------------------------------------------------------------
// Rescued prisoners of the miniboss
// ---------------------------------------------------------------------

fn no_shrink(m: &mut impl Memory, t: u32) {
    m.write_u8(t + F::SHRINK_Y, F::FULL_SIZE);
    m.write_u8(t + F::SHRINK_X, F::FULL_SIZE);
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn parent(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + L::PARENT)
}

/// Script `k` (0 = waiting, 1 = walking) of rescued prisoner `+$21`, if it has
/// one.
fn start_step_script(m: &mut impl Memory, t: u32, k: u32) {
    let i = u32::from(m.read_u8(t + L::STEP));
    let s = m.read_u32(L::STEP_SCRIPTS + ((i * 2 + k) << 2));
    if taken(m, s != L::NO_SCRIPT, 16) {
        anim::start(m, t, s);
    }
}

/// Goes up and down one pixel on alternate frames. Original:
/// `Entity_BobY1_0863a0`.
fn bob(m: &mut impl Memory, t: u32) {
    m.spend(28 + 32);
    let n = m.read_u8(t + L::BOB).wrapping_add(1);
    m.write_u8(t + L::BOB, n);
    branch(m, n & 1 != 0);
    let y = m.read_u16(t + F::Y);
    let y = if n & 1 != 0 { y.wrapping_add(1) } else { y.wrapping_sub(1) };
    m.write_u16(t + F::Y, y);
}

/// Jingle of rescued prisoners 1, 5 and 8. Original: `Boss_PhaseJingle_08601c`.
fn jingle(m: &mut impl Memory, t: u32) {
    let k = m.read_u8(t + L::STEP);
    m.spend(20);
    let mut first = branch(m, k == 1);
    if !first {
        m.spend(8);
        first = !branch(m, k != 5);
    }
    if first {
        m.spend(36);
        sound::play(m, L::SND_JINGLE);
        return;
    }
    m.spend(8 + 16);
    if taken(m, k == 8, 20) {
        sound::play(m, L::SND_JINGLE_LAST);
    }
}

fn clear_hitbox(m: &mut impl Memory, t: u32) {
    m.write_u32(t + F::HITBOX, F::NO_HITBOX);
}

fn leave_if_off(m: &mut impl Machine, t: u32) -> Flow {
    let out = fort::off_left(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Rescued prisoner of the step list: waits for his turn (the parent's `+$21`).
/// Original: `TaskHandler_084836`.
pub fn hostage(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(106 + 28);
    anim::alloc_entry(m, t, L::HOSTAGE_GFX);
    no_shrink(m, t);
    start_step_script(m, t, 0);
    set_handler(m, t, L::HOSTAGE_WAIT);
    hostage_wait(m)
}

/// Original: `TaskHandler_084836+$40`.
pub fn hostage_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let p = parent(m, t);
    let turn = m.read_u8(t + L::STEP) == m.read_u8(p + L::STEP);
    when(m, t, turn, L::HOSTAGE_FREED);
    m.spend(16);
    Flow::Return
}

/// His turn: animates his release. Original: `TaskHandler_08489a`.
pub fn hostage_freed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(66 + 28);
    start_step_script(m, t, 1);
    set_handler(m, t, L::HOSTAGE_FREED_RUN);
    hostage_freed_run(m)
}

/// Original: `TaskHandler_08489a+$2C`.
pub fn hostage_freed_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::HOSTAGE_RISE);
    m.spend(16);
    Flow::Return
}

/// Passes the turn to the next one and starts to rise. Original:
/// `TaskHandler_0848de`.
pub fn hostage_rise(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    let p = parent(m, t);
    let n = m.read_u8(p + L::STEP).wrapping_add(1);
    m.write_u8(p + L::STEP, n);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::ACCEL_Y, L::RISE_ACCEL);
    set_handler(m, t, L::HOSTAGE_RISE_RUN);
    hostage_rise_run(m)
}

/// On bumping lets go of his balloon. Original: `TaskHandler_0848de+$1A`.
pub fn hostage_rise_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 32);
    bob(m, t);
    let at = entry_at(m);
    let hit = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    // Also, a `jsr` to a lone `rts` (`$0434CE`).
    if taken(m, hit, 112 + 16) {
        let c = spawner::install(m, t, L::BALLOON);
        let f = m.read_u8(c + F::FLAGS) | L::BALLOON_FLAG;
        m.write_u8(c + F::FLAGS, f);
        let y = m.read_u16(c + F::Y).wrapping_sub(L::BALLOON_DY);
        m.write_u16(c + F::Y, y);
        set_handler(m, t, L::HOSTAGE_AWAY);
    }
    anim::step(m, t);
    Flow::Return
}

/// Original: `TaskHandler_084932`.
pub fn hostage_away(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    jingle(m, t);
    set_handler(m, t, L::HOSTAGE_AWAY_RUN);
    hostage_away_run(m)
}

/// Rises until he leaves at the top. Original: `TaskHandler_084932+$A`.
pub fn hostage_away_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    bob(m, t);
    let at = entry_at(m);
    probe_move(m, t, at);
    anim::step(m, t);
    let more = m.read_u16(t + F::Y) as i16 > L::AWAY_Y;
    if branch(m, more) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(8);
    tasks::finish(m)
}

/// Leader of the rescued: comes on screen and sets up his partner. Original:
/// `Sub_0008495E`.
pub fn lead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(188);
    anim::alloc_entry(m, t, L::LEAD_GFX);
    no_shrink(m, t);
    m.write_u8(t + F::FLIP, 0);
    let hp = soldier::by_difficulty(m, t, L::LEAD_HP);
    m.write_u16(t + F::HP, hp);
    m.write_u16(t + F::ATTR, 0);
    let x = m.read_u16(t + F::X).wrapping_add(L::LEAD_DXY.0);
    m.write_u16(t + F::X, x);
    let y = m.read_u16(t + F::Y).wrapping_sub(L::LEAD_DXY.1);
    m.write_u16(t + F::Y, y);
    m.write_u8(t + F::VARIANT, 0);
    set_handler(m, t, L::LEAD_WAIT);
    lead_wait(m)
}

/// Original: `Sub_0008495E+$4A`.
pub fn lead_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let seen = m.read_u16(t + F::X) as i16 <= L::LEAD_EDGE_X;
    if branch(m, seen) {
        return lead_arrive(m);
    }
    m.spend(16);
    Flow::Return
}

/// On screen: creates his partner and the bazooka soldier. Original:
/// `TaskHandler_0849ba`.
pub fn lead_arrive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(252);
    anim::start(m, t, L::LEAD_SCRIPT);
    clear_hitbox(m, t);
    let c = tasks::spawn(m, L::PARTNER, t);
    fort::place_child(m, t, c);
    let c = tasks::spawn(m, L::BAZOOKA, t);
    fort::place_child(m, t, c);
    let x = m.read_u16(c + F::X).wrapping_add(L::BAZOOKA_DX);
    m.write_u16(c + F::X, x);
    m.write_u8(c + F::FLIP, 1);
    m.write_u8(c + L::BAZOOKA_ARG, L::BAZOOKA_KIND);
    m.write_u32(t + L::CONTACT, L::LEAD_CONTACT);
    set_handler(m, t, L::LEAD_RUN);
    lead_run(m)
}

/// Armoured past a certain progress; on dying tells the partner. Original:
/// `TaskHandler_0849ba+$56`.
pub fn lead_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 32 + 16);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, F::HIT_SOUNDS);
        let f = m.read_u8(t + F::FLAGS2) & !F::HIT;
        m.write_u8(t + F::FLAGS2, f);
    }
    let armor = (m.read_u32(L::SCROLL) >> 16) as i16 >= L::ARMOR_SCROLL;
    if taken(m, armor, 36) {
        m.write_u32(t + F::HITBOX, L::LEAD_ARMOR);
    }
    let dead = fort::dead(m, t);
    if !taken(m, dead, 184) {
        m.spend(16);
        return Flow::Return;
    }
    m.write_u8(t + F::VARIANT, F::STATE_GONE);
    sound::play(m, L::SND_LEAD_DEAD);
    for list in L::LEAD_LISTS {
        spawner::install(m, t, list);
    }
    scroll::blit_cells(m, t, L::LEAD_CELLS);
    tasks::finish(m)
}

/// Partner: waits for the leader to die and then parachutes. Original:
/// `TaskHandler_084aaa`.
pub fn partner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(196);
    anim::alloc_entry(m, t, L::PARTNER_GFX);
    no_shrink(m, t);
    m.write_u8(t + F::FLIP, 1);
    let x = m.read_u16(t + F::X).wrapping_add(L::PARTNER_DXY.0);
    m.write_u16(t + F::X, x);
    let y = m.read_u16(t + F::Y).wrapping_add(L::PARTNER_DXY.1);
    m.write_u16(t + F::Y, y);
    m.write_u16(t + F::ATTR, 0);
    anim::start(m, t, L::PARTNER_SCRIPT);
    clear_hitbox(m, t);
    set_handler(m, t, L::PARTNER_RUN);
    partner_run(m)
}

/// Original: `TaskHandler_084aaa+$48`.
pub fn partner_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let p = parent(m, t);
    let gone = m.read_u8(p + F::VARIANT) == F::STATE_GONE;
    if taken(m, gone, 76) {
        let c = tasks::spawn(m, L::CHUTE, t);
        fort::place_child(m, t, c);
        set_handler(m, t, L::JUMP);
    }
    m.spend(16);
    Flow::Return
}

fn jump_stage(m: &mut impl Machine, t: u32, script: u32, run: u32) {
    manual_icons::stop_motion(m, t);
    anim::start(m, t, script);
    clear_hitbox(m, t);
    set_handler(m, t, run);
}

/// Salta. Original: `TaskHandler_084b24`.
pub fn jump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::ACCEL_Y, L::JUMP_ACCEL);
    anim::start(m, t, L::JUMP_SCRIPTS[0]);
    clear_hitbox(m, t);
    set_handler(m, t, L::JUMP_RUN);
    jump_run(m)
}

/// Original: `TaskHandler_084b24+$26`.
pub fn jump_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 32);
    let at = entry_at(m);
    let hit = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    when(m, t, hit, L::OPEN);
    anim::step(m, t);
    Flow::Return
}

/// Opens the parachute. Original: `TaskHandler_084b62`.
pub fn open(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    jump_stage(m, t, L::JUMP_SCRIPTS[1], L::OPEN_RUN);
    open_run(m)
}

/// Original: `TaskHandler_084b62+$20`.
pub fn open_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::DRIFT);
    m.spend(16);
    Flow::Return
}

/// Original: `TaskHandler_084b9a`.
pub fn drift(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    jump_stage(m, t, L::JUMP_SCRIPTS[2], L::DRIFT_RUN);
    drift_run(m)
}

/// Original: `TaskHandler_084b9a+$20`.
pub fn drift_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GLIDE_AWAY);
    m.spend(16);
    Flow::Return
}

/// Glides away to the left. Original: `TaskHandler_084bd2`.
pub fn glide_away(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_X, L::GLIDE_VEL.0);
    m.write_u16(t + L::VEL_Y, L::GLIDE_VEL.1);
    anim::start(m, t, L::JUMP_SCRIPTS[3]);
    clear_hitbox(m, t);
    set_handler(m, t, L::GLIDE_AWAY_RUN);
    glide_away_run(m)
}

/// Original: `TaskHandler_084bd2+$2C`.
pub fn glide_away_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let at = entry_at(m);
    probe_move(m, t, at);
    anim::step(m, t);
    let more = m.read_u16(t + F::X) as i16 > L::GLIDE_SOUND_X;
    if branch(m, more) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(48 + 16);
    sound::play(m, L::SND_GLIDE_AWAY);
    set_handler(m, t, L::GONE);
    Flow::Return
}

/// Original: `TaskHandler_084c26`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::GONE_RUN);
    gone_run(m)
}

/// On leaving, marks the boss's phase (the grandparent) as finished. Original:
/// `TaskHandler_084c26+$6`.
pub fn gone_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let at = entry_at(m);
    probe_move(m, t, at);
    anim::step(m, t);
    let more = m.read_u16(t + F::X) as i16 > L::GONE_X;
    if branch(m, more) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(68);
    let p = parent(m, t);
    let g = parent(m, p);
    m.write_u8(g + L::STEP, F::STATE_GONE);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Parachute: follows its owner. Original: `TaskHandler_084c5e`.
pub fn chute(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    anim::alloc_entry(m, t, L::CHUTE_GFX);
    no_shrink(m, t);
    anim::start(m, t, L::CHUTE_SCRIPT);
    set_handler(m, t, L::CHUTE_RUN);
    chute_run(m)
}

/// Original: `TaskHandler_084c5e+$28`.
pub fn chute_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    let p = parent(m, t);
    let x = m.read_u16(p + F::X);
    m.write_u16(t + F::X, x);
    let y = m.read_u16(p + F::Y).wrapping_add(L::CHUTE_DY);
    m.write_u16(t + F::Y, y);
    anim::step(m, t);
    Flow::Return
}

/// Cage with a prize: on breaking gives points and draws its gap. Original:
/// `TaskHandler_084ca4`.
pub fn cage(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(144);
    let rec = m.read_u32(t + F::REC_PTR);
    fort::place_from_record(m, t, rec);
    m.write_u16(t + F::MARGIN, L::CAGE_MARGIN);
    m.write_u16(t + F::HP, L::CAGE_HP);
    let i = m.read_u16(t + F::ATTR) as u8;
    m.write_u8(t + L::STEP, i);
    m.write_u32(t + F::HITBOX, L::CAGE_HITBOX);
    set_handler(m, t, L::CAGE_RUN);
    cage_run(m)
}

/// Original: `TaskHandler_084ca4+$2E`.
pub fn cage_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, F::HIT_SOUNDS);
        let f = m.read_u8(t + F::FLAGS2) & !F::HIT;
        m.write_u8(t + F::FLAGS2, f);
    }
    let dead = fort::dead(m, t);
    if taken(m, dead, 88) {
        score::award_attacker(m, t, L::CAGE_POINTS);
        sound::play(m, L::SND_CAGE);
        clear_hitbox(m, t);
        cage_blit(m, t);
        m.spend(54);
        spawner::install(m, t, L::CAGE_LIST);
        return tasks::finish(m);
    }
    m.spend(16);
    leave_if_off(m, t)
}

/// Gap of cage `+$21`. Original: `Boss_BlitTable_D_086504`.
pub fn cage_blit(m: &mut impl Memory, t: u32) {
    m.spend(80);
    let i = u32::from(m.read_u8(t + L::STEP));
    let cmd = m.read_u32(L::CAGE_BLITS + (i << 2));
    layer::blit(m, cmd);
    m.spend(16);
}

/// Prisoner who falls and stays in the scenery. Original: `TaskHandler_084d42`.
pub fn prisoner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(208);
    let rec = m.read_u32(t + F::REC_PTR);
    fort::place_from_record(m, t, rec);
    anim::alloc_entry(m, t, L::PRISONER_GFX);
    m.write_u16(t + F::MARGIN, L::PRISONER_MARGIN);
    full_size(m, t);
    anim::start(m, t, L::PRISONER_SCRIPT);
    m.write_u16(t + F::ATTR, L::PRISONER_ATTR);
    manual_icons::stop_motion(m, t);
    let at = entry_at(m);
    probe_move(m, t, at);
    set_handler(m, t, L::PRISONER_RUN);
    prisoner_run(m)
}

/// Original: `TaskHandler_084d42+$50`.
pub fn prisoner_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    leave_if_off(m, t)
}
