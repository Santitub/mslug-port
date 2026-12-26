//! Mission 4 troop carrier (templates 129–131).
//!
//! The main task floats swaying, moves closer to and away from the players (the
//! AI of `Squad_AIDecide`), leaves platforms on the hull and drops falling
//! cannons. It creates:
//!
//! - three hull pieces that change script with the damage (level 0…3) and,
//!   broken or with the carrier wrecked, stay as remains that release smoke and
//!   two riders;
//! - the hatch (opens, opens further, comes loose and falls) and the contact
//!   markers on the sides;
//! - a spawner with three slots that sends soldiers out of the hatch (they come
//!   out, jump, run, wait, aim, fire, turn) and, with templates 129/131, two
//!   soldiers leaning out;
//! - when wrecked (`STATE` 3) after taking a few more hits, the cockpit, which
//!   is thrown off taking the gunner with it (reloads, fires, jumps, walks,
//!   mounts, waits and aims).
//!
//! Children watch the parent: `STATE` = $FF or `PHASE` = $FF (the parent has
//! ended) removes them; `STATE` 3, 4 or 5 changes their phase.
//!
//! Original: `Carrier_Tmpl129_07dfc4` … `Carrier_Gunner_Decide_07fb6e`
//! (`asm/enemies/bosses/boss2_crab_carrier_07a00a.s`),
//! `Squad_EscortInit_07fbd2` … `Squad_DeferredRelease_080054`
//! (`asm/enemies/squad/deploy_module_07fbd2.s`) and `Crew_Hatch_079b6e` /
//! `Crew_HatchB_*` (`$079B6E`–`$079E9A`,
//! `asm/props/fx_explosions_platforms_crew_076000.s`). The decompilation's
//! `Squad_*` are the carrier's helpers (`Squad_AIDecide` is its AI,
//! `Squad_EscortInit` the gunner's shot and `Squad_HatchRow*` the hull
//! remains).

use super::{anim, contact, fort, items, manual_icons, motion, pickup, platforms, rng, soldier, spawner, tasks, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{carrier as L, task as T, PLAYER_ENTITY};
use crate::mem::{Flow, Machine, Memory};
use L::h as H;

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn dec16(m: &mut impl Memory, a: u32) -> u16 {
    let v = m.read_u16(a).wrapping_sub(1);
    m.write_u16(a, v);
    v
}

fn set8(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | bits);
}

fn clear8(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v & !bits);
}

/// Random number (`$05E9B6`) with a mask.
fn random(m: &mut impl Memory, mask: u16) -> u16 {
    rng::next(m).0 & mask
}

/// Creates a child at `t`'s sprite position.
fn spawn_child(m: &mut impl Memory, t: u32, handler: u32) -> u32 {
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

fn follow(m: &mut impl Memory, t: u32) -> u32 {
    let p = owner(m, t);
    let (x, y) = (m.read_u16(p + L::X), m.read_u16(p + L::Y));
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    p
}

/// "E" ground probe at the entity's position (`$027CEE`).
fn probe(m: &mut impl Machine, t: u32) {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

/// Sets the death graphics (attribute and priority bits).
fn death_attr(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::DEATH_ATTR_MASK) | bits);
}

/// Starts script `s` and sets `loop_h` as the routine (which runs at once).
fn start_state(m: &mut impl Memory, t: u32, s: u32, loop_h: u32) {
    anim::start(m, t, s);
    set_handler(m, t, loop_h);
}

fn bit_of(m: &mut impl Memory, t: u32, field: u32) -> u8 {
    1 << (m.read_u16(t + field) & 7)
}

// --- Auxiliares compartidas (`$07FDA8`…`$080088`) -------------------------

/// Has the parent ended (`PHASE` = $FF)? Original:
/// `Squad_LeaderDeadGate_07fde0` (C).
pub fn leader_dead(m: &mut impl Memory, t: u32) -> bool {
    let p = owner(m, t);
    let dead = m.read_u8(p + L::PHASE) == L::DEAD;
    m.spend(32 + 36);
    !branch(m, !dead)
}

/// Out of view with the carrier's margins? Original: `Squad_ProbeLeader_07fdc4`
/// (C).
pub fn off_view(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36 + 36);
    let out = items::out_of_view(m, t, Some(L::VIEW_MARGINS));
    !branch(m, !out)
}

/// If the parent has ended, the task is removed on the next pass (`h` =
/// [`kill`] or [`mark_dead`]).
fn quit_if_leader_dead(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(32);
    let go = leader_dead(m, t);
    when(m, t, go, h);
}

fn quit_if_off_view(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(32);
    let go = off_view(m, t);
    when(m, t, go, h);
}

fn quit_if_seen_off(m: &mut impl Memory, t: u32, margins: Option<u32>) {
    m.spend(if margins.is_some() { 56 } else { 36 });
    let go = items::out_of_view_seen(m, t, margins);
    when(m, t, go, H::KILL);
}

/// Tells the parent it is gone and is removed. Original:
/// `Squad_LeaderNotify_07fda8`.
pub fn notify_gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(46);
    let p = owner(m, t);
    m.write_u8(p + L::STATE, L::STATE_GONE);
    tasks::finish(m)
}

/// Marks the task as ended (for its children) and is removed. Original:
/// `Squad_MarkLeaderDead_07fdb6`.
pub fn mark_dead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    m.write_u8(t + L::PHASE, L::DEAD);
    tasks::finish(m)
}

/// Original: `Squad_KillSelf_07fdbc`.
pub fn kill(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// If the parent is dead (`STATE` = $FF), dies as a corpse on the next pass.
/// Original: `Squad_LeaderGoneCheck_080034` (C, which nobody looks at).
pub fn leader_gone(m: &mut impl Memory, t: u32) -> bool {
    m.spend(32);
    let p = owner(m, t);
    let alive = m.read_u8(p + L::STATE) != L::DEAD;
    if branch(m, alive) {
        m.spend(36);
        return false;
    }
    m.spend(52 + 44);
    set_handler(m, t, H::CORPSE);
    true
}

/// Follows the parent in an arc through the hatch opening: X advances with
/// `ARC` and Y goes down the table (except slot 1). Original:
/// `Squad_TrackArc_07fdfa`.
pub fn track_arc(m: &mut impl Memory, t: u32) {
    m.spend(264);
    follow(m, t);
    let arc = (m.read_u16(t + L::ARC) as i16 >> 8) as u16;
    add16(m, t + L::X, arc);
    add16(m, t + L::Y, 8);
    let mut d1 = arc.wrapping_add(L::ARC_BIAS);
    if taken(m, (d1 as i16) < 0, 16) {
        m.write_u16(t + L::ARC, L::ARC_RESET.0);
        d1 = 0;
    }
    if taken(m, d1 as i16 > L::ARC_SPAN, 16) {
        m.write_u16(t + L::ARC, L::ARC_RESET.1);
        d1 = L::ARC_SPAN as u16;
    }
    let dy = u16::from(m.read_u8(L::ARC_TABLE + u32::from(d1 >> 2)));
    let side = m.read_u16(t + L::SLOT) != 1;
    if taken(m, side, 12) {
        add16(m, t + L::Y, dy);
    }
}

/// Position next to the cockpit (the grandparent stores the cockpit's).
fn cockpit_pos(m: &mut impl Memory, t: u32, dx: u16) {
    let p = owner(m, t);
    let g = owner(m, p);
    let (x, y) = (m.read_u16(g + L::COCKPIT_X), m.read_u16(g + L::COCKPIT_Y));
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    add16(m, t + L::X, 0u16.wrapping_sub(dx));
}

/// The gunner follows the cockpit, walks with `VEL_X` and, when jumping, goes
/// up and down by the table. Original: `$07FE66`.
pub fn gunner_track(m: &mut impl Memory, t: u32) {
    m.spend(182);
    cockpit_pos(m, t, L::GUNNER_TRACK_DX);
    let a = m.read_u16(t + L::ARC).wrapping_add(m.read_u16(t + L::VEL_X));
    m.write_u16(t + L::ARC, a);
    add16(m, t + L::X, (a as i16 >> 8) as u16);
    let hop = m.read_u16(t + L::GUNNER_STEP) != 0;
    if taken(m, hop, 96) {
        let dy = u16::from(m.read_u8(L::GUNNER_HOP_TABLE + u32::from((a >> 8) >> 1)));
        add16(m, t + L::Y, dy);
    }
}

/// Vertical sway by the sine table. Original: `$07FEB4`.
pub fn bob(m: &mut impl Memory, t: u32) {
    m.spend(238);
    let p = m.read_u16(t + L::BOB_PHASE).wrapping_add(2) & L::BOB_MASK;
    m.write_u16(t + L::BOB_PHASE, p);
    let off = m.read_u16(t + L::BOB_OFFSET);
    add16(m, t + L::Y, off.wrapping_neg());
    let s = m.read_u16(L::BOB_TABLE + u32::from(p) * 2) as i16;
    let d = ((i32::from(s) * 4) >> 8) as u16;
    add16(m, t + L::Y, d);
    m.write_u16(t + L::BOB_OFFSET, d);
}

/// Carrier AI: on reaching its place restores the health and sets the hit box;
/// then moves closer, away or brakes by the distance to the nearest player.
/// Sets the cannon period and the hatch frame. Original:
/// `Squad_AIDecide_07fee8`.
pub fn ai_decide(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let x = m.read_u16(t + L::X) as i16;
    let arrived = m.read_u16(t + L::HP_SAVE) == L::NO_HP_SAVE;
    if !branch(m, arrived) {
        let hp = m.read_u16(t + L::HP_SAVE);
        m.write_u16(t + L::HP, hp);
        let from_right = m.read_u8(t + L::FROM_LEFT) == 0;
        m.spend(32 + 16);
        if !branch(m, from_right) {
            if branch(m, x < L::ARRIVE_LEFT) {
                return ai_right(m, t);
            }
            m.spend(10);
        } else if branch(m, x > L::ARRIVE_RIGHT) {
            return ai_left(m, t);
        }
        m.spend(48);
        m.write_u16(t + L::HP_SAVE, L::NO_HP_SAVE);
        m.write_u32(t + L::HITBOX, L::HITBOX_ARRIVED);
    }
    m.spend(16);
    let near = pickup::nearest_player_x(m, t);
    branch(m, near.is_none());
    let Some(p) = near else {
        return ai_brake(m, t);
    };
    m.spend(36);
    let d = (x as u16).wrapping_sub(m.read_u16(p + L::X)) as i16;
    if branch(m, d < L::NEAR) {
        m.spend(42);
        let edge = (u16::from(m.read_u8(t + L::EDGE_LEFT)) << 4) as i16;
        if branch(m, edge <= x) {
            return ai_brake(m, t);
        }
        m.spend(4);
        return ai_right(m, t);
    }
    m.spend(8);
    if branch(m, d <= L::FAR) {
        return ai_brake(m, t);
    }
    m.spend(42);
    let edge = (u16::from(m.read_u8(t + L::EDGE_RIGHT)) << 4) as i16;
    if branch(m, edge >= x) {
        return ai_brake(m, t);
    }
    m.spend(4);
    ai_left(m, t)
}

fn ai_left(m: &mut impl Memory, t: u32) {
    m.spend(76);
    let mut v = m.read_u16(t + L::VEL_X).wrapping_sub(L::ACCEL);
    if taken(m, (v as i16) <= L::MAX_LEFT, 4) {
        v = L::MAX_LEFT as u16;
    }
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::PERIOD, L::PERIOD_LEFT);
    m.write_u16(t + L::DRIFT, 1);
}

fn ai_right(m: &mut impl Memory, t: u32) {
    m.spend(76);
    let mut v = m.read_u16(t + L::VEL_X).wrapping_add(L::ACCEL);
    if taken(m, v as i16 >= L::MAX_RIGHT, 4) {
        v = L::MAX_RIGHT as u16;
    }
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::PERIOD, L::PERIOD_RIGHT);
    m.write_u16(t + L::DRIFT, 2);
}

fn ai_brake(m: &mut impl Memory, t: u32) {
    m.spend(28);
    m.write_u16(t + L::PERIOD, L::PERIOD_IDLE);
    let v = m.read_u16(t + L::VEL_X);
    let nv = if !branch(m, (v as i16) >= 0) {
        m.spend(20);
        m.write_u16(t + L::DRIFT, 1);
        v.wrapping_add(L::BRAKE)
    } else {
        m.spend(24);
        m.write_u16(t + L::DRIFT, 2);
        v.wrapping_sub(L::BRAKE)
    };
    // Braking from the left it stops on passing 0; from the right it goes on
    // while not negative.
    branch(m, (nv as i16) >= 0);
    if ((v as i16) < 0) == ((nv as i16) < 0) {
        m.spend(28);
        m.write_u16(t + L::VEL_X, nv);
        return;
    }
    m.spend(44);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::DRIFT, 0);
}

/// Damage level of a hull piece: 3 − health / (maximum / 4), not below 0.
/// Original: `$07FFFC`.
pub fn hull_level(m: &mut impl Memory, t: u32) -> u16 {
    m.spend(348);
    let q = u32::from(m.read_u16(t + L::HULL_MAX)) / 4;
    let hp = u32::from(m.read_u16(t + L::HP));
    // The original would divide by zero (exception) with a maximum < 4.
    let r = (hp / q.max(1)) as u16;
    let d = 3u16.wrapping_sub(r);
    if taken(m, (d as i16) < 0, 4) { 0 } else { d }
}

/// Hit (gunner part): clears its bit in the manager and, if it is the reloading
/// one, reports it; then the soldier's death check. Original:
/// `Squad_DeferredRelease_080054`.
pub fn deferred_release(m: &mut impl Machine, t: u32) {
    m.spend(28 + 16);
    leader_gone(m, t);
    let idle = m.read_u8(t + L::GUNNER_BUSY) == 0;
    if !branch(m, idle) {
        m.spend(16);
        let hit = fort::hit_side(m, t).is_some();
        if !taken(m, hit, 48) {
            return;
        }
        let p = owner(m, t);
        let k = m.read_u16(t + L::GUNNER_KIND);
        clear8(m, p + L::GUNNER_BUSY, 1 << (k & 7));
        if taken(m, k == 0, 12) {
            m.write_u8(p + L::GUNNER_HOLD, 1);
        }
    }
    m.spend(16);
    soldier::check_death(m, t);
}

// --- Carrier ------------------------------------------------------------

fn template(m: &mut impl Machine, variant: u8, hp_table: u32, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(if variant == 0 { 192 } else { 188 });
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::PHASE, 0);
    m.write_u8(t + L::VARIANT, variant);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    let hp = soldier::by_difficulty(m, t, hp_table);
    m.write_u16(t + L::HP, hp);
    tasks::spawn(m, H::WATCHER, t);
    set_handler(m, t, next);
    Flow::Return
}

/// Template 129: spawner without leaning soldiers. Original:
/// `Carrier_Tmpl129_07dfc4`.
pub fn tmpl129(m: &mut impl Machine) -> Flow {
    template(m, 0, L::HP_TABLE, H::MAIN_B)
}

/// Template 130: with two leaning soldiers. Original: `Carrier_Tmpl130_07e000`.
pub fn tmpl130(m: &mut impl Machine) -> Flow {
    template(m, 0, L::HP_TABLE, H::MAIN)
}

/// Template 131: other health and another cockpit. Original:
/// `Carrier_Tmpl131_07e03c`.
pub fn tmpl131(m: &mut impl Machine) -> Flow {
    template(m, 0xFF, L::HP_TABLE_B, H::MAIN_B)
}

/// Setup with the simple spawner. Original: `Carrier_InitWithHatchB_07e078`.
pub fn start_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    spawn_child(m, t, H::SPAWNER);
    start_common(m, t)
}

/// Setup with the spawner with two leaning soldiers. Original:
/// `Carrier_Init_07e08c`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    spawn_child(m, t, H::SPAWNER_PAIR);
    start_common(m, t)
}

fn start_common(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(476);
    m.write_u16(t + L::PERIOD, L::PERIOD_INIT);
    for f in [L::CANNON_TIMER, L::BOB_PHASE, L::BOB_OFFSET, L::COCKPIT_X] {
        m.write_u16(t + f, 0);
    }
    m.write_u16(t + L::HITS_LEFT, L::HITS_INIT);
    m.write_u16(t + L::DRIFT, 0);
    m.write_u32(t + L::ZERO_LONG, 0);
    let hp = m.read_u16(t + L::HP);
    m.write_u16(t + L::HP_SAVE, hp);
    m.write_u32(t + L::HITBOX, L::HITBOX_INIT);
    for h in [H::HULL[0], H::HULL[1], H::HULL[2], H::HATCH, H::MARK_LEFT, H::MARK_RIGHT] {
        spawn_child(m, t, h);
    }
    set_handler(m, t, H::MAIN_LOOP);
    main_loop(m)
}

fn platforms_at(m: &mut impl Memory, t: u32, list: [(u16, u16, u16); 3]) {
    for (dx, dy, w) in list {
        let x = m.read_u16(t + L::X).wrapping_add(dx);
        let y = m.read_u16(t + L::Y).wrapping_add(dy);
        platforms::record(m, t, x, y, w);
    }
}

/// Carrier loop: AI, platforms, cannons every `PERIOD` passes, hits and sway;
/// when wrecked it takes `HITS_LEFT` more hits and releases the cockpit, the
/// gunner and its item. Original: `Carrier_Init_07e08c+$AC`.
pub fn main_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(244);
    ai_decide(m, t);
    probe(m, t);
    platforms_at(m, t, L::PLATFORMS);
    let n = m.read_u16(t + L::CANNON_TIMER).wrapping_add(1);
    m.write_u16(t + L::CANNON_TIMER, n);
    let fire = n as i16 >= m.read_u16(t + L::PERIOD) as i16;
    if taken(m, fire, 154) {
        let k = u32::from(random(m, 3));
        let p = m.read_u16(L::CANNON_PERIODS + k * 2);
        m.write_u16(t + L::CANNON_TIMER, p);
        let c = spawn_child(m, t, H::CANNON);
        add16(m, c + L::X, L::CANNON_DX);
        add16(m, c + L::Y, L::CANNON_DY);
    }
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear8(m, t + L::FLAGS2, L::HIT);
    }
    m.spend(32);
    bob(m, t);
    let dead = fort::dead(m, t);
    if taken(m, dead, 24) {
        m.write_u8(t + L::STATE, L::STATE_WRECKED);
        let last = dec16(m, t + L::HITS_LEFT) == 0;
        if taken(m, last, 212) {
            m.write_u8(t + L::PHASE, 1);
            m.write_u16(t + L::BOB_OFFSET, 0);
            m.write_u32(t + L::HITBOX, L::NO_HITBOX);
            spawn_child(m, t, H::GUNNER_MGR);
            spawn_child(m, t, H::COCKPIT);
            let kind = m.read_u8(t + L::DROP_KIND);
            items::spawn_here(m, t, kind, L::DROP_FIELD);
            set_handler(m, t, H::EJECTED);
        }
    }
    quit_if_off_view(m, t, H::MARK_DEAD);
    Flow::Return
}

/// With the cockpit thrown off: goes on with the scene until the cockpit leaves
/// (`STATE` 4) and releases the hatch. Original: `Carrier_Phase4_07e264`.
pub fn ejected(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let free = m.read_u8(t + L::STATE) == L::STATE_EJECTED;
    if taken(m, free, 56) {
        clear8(m, t + L::FLAGS, L::FLAGS_SOLID);
        m.write_u8(t + L::PHASE, 2);
        set_handler(m, t, H::GONE);
    }
    m.spend(16);
    bob(m, t);
    quit_if_off_view(m, t, H::MARK_DEAD);
    Flow::Return
}

/// Waits for the cockpit to leave the scene (`STATE` 5) and drops the hatch.
/// Original: `Carrier_Phase5_07e29a`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let free = m.read_u8(t + L::STATE) == L::STATE_GONE;
    if taken(m, free, 72) {
        m.write_u8(t + L::PHASE, 3);
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
        set_handler(m, t, H::WAIT_CHILDREN);
    }
    m.spend(32);
    platforms::move_with_scene(m, t);
    bob(m, t);
    quit_if_off_view(m, t, H::MARK_DEAD);
    Flow::Return
}

/// Waits for the hatch to fall (`PHASE` = $FF) and is removed. Original:
/// `Carrier_WaitChildrenGone_07e2d2`.
pub fn wait_children(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = m.read_u8(t + L::PHASE) == L::DEAD;
    when(m, t, go, H::KILL);
    quit_if_off_view(m, t, H::MARK_DEAD);
    Flow::Return
}

/// Lookout: while the carrier lives, clears a global flag every pass; leaves
/// once the hatch is released. Original: `Carrier_Child_FreeWhenDone_07e2f2`.
pub fn watcher(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    m.write_u8(L::CHILD_FLAG, 0);
    let p = owner(m, t);
    let out = m.read_u8(p + L::PHASE) == 2;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

// --- Hull pieces -------------------------------------------------------------

fn hull_init(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(108);
    let hi = m.regs().d[0] & 0xFFFF_0000;
    anim::alloc_entry(m, t, L::HULL_GFX);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::PHASE, 0);
    let p = owner(m, t);
    // Quirk: `move.w $66(a0),d0; divu.w #3,d0` divides all 32 bits of d0, with
    // the health in the low word and in the high one whatever the task had on
    // entry (allocating the sprite only touches the low one). If the quotient
    // does not fit in 16 bits, `divu` leaves d0 alone and the whole health
    // stays.
    let n = hi | u32::from(m.read_u16(p + L::HP));
    let q = n / 3;
    m.spend(if q > 0xFFFF { 76 } else { 140 });
    let hp = if q > 0xFFFF { n as u16 } else { q as u16 };
    m.write_u16(t + L::HP, hp);
    m.write_u16(t + L::HULL_MAX, hp);
    m.write_u16(t + L::HULL_LEVEL, L::NO_LEVEL);
    hull_rank(m, k)
}

/// Hull piece (left, centre, right): a third of the carrier's health. Original:
/// `Carrier_Hull_Init_07e30e`, `Carrier_HullB_Init_07e40c`,
/// `Carrier_HullC_Init_07e504`.
pub fn hull(m: &mut impl Machine, k: usize) -> Flow {
    hull_init(m, k)
}

/// Changes script when the damage level changes, with an explosion and smoke.
/// Original: `Carrier_Hull_Rank_07e33a`, `Carrier_HullB_Run_07e438`,
/// `Carrier_HullC_Run_07e530`.
pub fn hull_rank(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(44);
    clear8(m, t + L::FLAGS2, L::HIT);
    let level = hull_level(m, t);
    let changed = level != m.read_u16(t + L::HULL_LEVEL);
    if taken(m, changed, if k == 1 { 274 } else { 290 }) {
        m.write_u16(t + L::HULL_LEVEL, level);
        let s = m.read_u32(H::HULL_SCRIPTS[k] + u32::from(level) * 4);
        anim::start(m, t, s);
        let c = spawn_child(m, t, H::EXPLOSION_FIRE);
        // The left and right pieces shift the explosion's X, but the original
        // overwrites it at once with the sprite's.
        match k {
            0 => {
                add16(m, c + L::ATTR, L::HULL_SMOKE_ATTR);
                add16(m, c + L::X, 0xFFB8);
            }
            2 => add16(m, c + L::X, 0x40),
            _ => {}
        }
        let (sx, sy) = (m.read_u16(t + L::SPR_X), m.read_u16(t + L::SPR_Y));
        m.write_u16(c + L::X, sx);
        m.write_u16(c + L::Y, sy);
        if k != 0 {
            add16(m, c + L::ATTR, L::HULL_SMOKE_ATTR);
        }
        let s = spawner::install(m, t, L::HULL_SMOKE);
        m.write_u16(s + L::X, sx);
        m.write_u16(s + L::Y, sy);
        add16(m, s + L::ATTR, L::HULL_SMOKE_ATTR);
    }
    m.spend(28);
    set_handler(m, t, H::HULL_LOOP[k]);
    hull_loop(m, k)
}

/// Follows the carrier; when hit recomputes the level; with the carrier wrecked
/// or the piece broken turns into remains. Original: loops of
/// `Carrier_Hull_RankChanged_07e348`, `Carrier_HullB_Run_07e438` and
/// `Carrier_HullC_Run_07e530`.
pub fn hull_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(88);
    follow(m, t);
    anim::step(m, t);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, H::HULL_RANK[k]);
    m.spend(32);
    let p = owner(m, t);
    let go = m.read_u8(p + L::STATE) == L::STATE_WRECKED;
    when(m, t, go, H::HULL_WRECKED[k]);
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, H::HULL_BROKEN[k]);
    quit_if_leader_dead(m, t, H::KILL);
    Flow::Return
}

/// Broken piece: explosion and remains. Original:
/// `Squad_HatchRow3Spawn_07fc1a`, `Squad_HatchRowB_07fc54`,
/// `Squad_HatchRowC_07fc88`.
pub fn hull_broken(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 1 { 68 } else { 84 });
    let c = spawn_child(m, t, H::EXPLOSION_FLASH);
    add16(m, c + L::ATTR, L::HULL_SMOKE_ATTR);
    match k {
        0 => add16(m, c + L::X, 0xFFD0),
        2 => add16(m, c + L::X, 0x40),
        _ => {}
    }
    hull_wrecked(m, k)
}

/// Remains of the piece. Original: `Squad_HatchRow3Spawn_07fc1a+$1E` and its
/// equivalents in the other two pieces.
pub fn hull_wrecked(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 2 { 76 } else { 86 });
    m.write_u16(t + L::WRECK_DX, H::WRECK_DX[k]);
    start_state(m, t, H::WRECK_SCRIPTS[k], H::WRECK_LOOP);
    wreck_loop(m)
}

/// Remains: follow the carrier; when it is wrecked, the centre one releases
/// smoke and a rider and all stop taking hits. Original:
/// `Squad_HatchRowC_07fc88+$36`.
pub fn wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    follow(m, t);
    anim::step(m, t);
    clear8(m, t + L::FLAGS2, L::HIT);
    let p = owner(m, t);
    let down = m.read_u8(p + L::STATE) == L::STATE_WRECKED;
    if taken(m, down, 72) {
        let centre = m.read_u16(t + L::WRECK_DX) == 0;
        if taken(m, centre, 168) {
            for d in L::WRECK_SMOKE {
                let s = spawner::install(m, t, d);
                add16(m, s + L::ATTR, L::HULL_SMOKE_ATTR);
            }
            let r = spawn_child(m, t, H::RIDER);
            add16(m, r + L::ATTR, L::RIDER_ATTR);
        }
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
        set_handler(m, t, H::WRECK_DOWN);
    }
    quit_if_off_view(m, t, H::KILL);
    Flow::Return
}

/// Remains without a box: when the cockpit is released (`PHASE` 1) they move to
/// their place and explode. Original: `Squad_HatchDeployed_07fd48`.
pub fn wreck_down(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    let p = follow(m, t);
    anim::step(m, t);
    let loose = m.read_u8(p + L::PHASE) == 1;
    if taken(m, loose, 116) {
        let dx = m.read_u16(t + L::WRECK_DX);
        add16(m, t + L::X, dx);
        add16(m, t + L::ATTR, L::HULL_SMOKE_ATTR);
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
        taken(m, dx == 0, 32);
        set_handler(m, t, H::EXPLOSION_FLASH);
        // With `WRECK_DX` = 0 the original calls `$0434DC` (an `rts`).
    }
    quit_if_off_view(m, t, H::KILL);
    Flow::Return
}

// --- Cabina ------------------------------------------------------------------

/// Cockpit: health by variant, its script and its contact marker. Original:
/// `Carrier_Cockpit_Init_07e602`.
pub fn cockpit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(228);
    anim::alloc_entry(m, t, L::HULL_GFX);
    set8(m, t + L::FLAGS, L::FLAGS_SOLID);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::PHASE, 0);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    let p = owner(m, t);
    let k = usize::from(m.read_u8(p + L::VARIANT) != 0);
    let cost = if branch(m, k == 1) { 48 } else { 58 };
    m.spend(cost);
    let hp = soldier::by_difficulty(m, t, L::COCKPIT_HP[k]);
    m.write_u16(t + L::HP, hp);
    anim::start(m, t, L::COCKPIT_SCRIPT);
    spawn_child(m, t, H::MARK_COCKPIT);
    set_handler(m, t, H::COCKPIT_LOOP);
    Flow::Return
}

fn cockpit_follow(m: &mut impl Memory, t: u32) -> u32 {
    let p = follow(m, t);
    add16(m, t + L::Y, L::COCKPIT_DY.wrapping_neg());
    p
}

fn cockpit_report(m: &mut impl Memory, t: u32, p: u32) {
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.write_u16(p + L::COCKPIT_X, x);
    m.write_u16(p + L::COCKPIT_Y, y);
}

/// Cockpit on the carrier: platforms and hits; without health it becomes
/// invulnerable and, once broken, is thrown off. Original:
/// `Carrier_Cockpit_Run_07e674` (with `Carrier_Cockpit_MarkHit_07e708`).
pub fn cockpit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(312);
    let p = cockpit_follow(m, t);
    cockpit_report(m, t, p);
    anim::step(m, t);
    platforms_at(m, t, L::COCKPIT_PLATFORMS);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        clear8(m, t + L::FLAGS2, L::HIT);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
    }
    m.spend(12);
    let empty = m.read_u16(t + L::HP) == 0;
    if taken(m, empty, 16) {
        set8(m, t + L::FLAGS2, L::INVULNERABLE);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, H::COCKPIT_EJECT);
    quit_if_leader_dead(m, t, H::MARK_DEAD);
    Flow::Return
}

/// The cockpit is thrown upwards with an explosion. Original:
/// `Carrier_Cockpit_Eject_07e72e`.
pub fn cockpit_eject(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(324);
    let p = cockpit_follow(m, t);
    m.write_u8(p + L::STATE, L::STATE_EJECTED);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y, L::COCKPIT_EJECT_VY);
    m.write_u8(t + L::PHASE, 0);
    for f in [L::HP, L::BOB_PHASE, L::BOB_OFFSET] {
        m.write_u16(t + f, 0);
    }
    // `$0434DC` is an `rts`.
    clear8(m, t + L::FLAGS, L::FLAGS_SOLID);
    anim::start(m, t, L::COCKPIT_EJECT_SCRIPT);
    spawn_child(m, t, H::EXPLOSION_FLASH);
    set_handler(m, t, H::COCKPIT_EJECT_LOOP);
    cockpit_eject_loop(m)
}

/// Rises with the gunner on top; past the Y limit tells the carrier (`STATE` 5)
/// and speeds up. Original: `Carrier_Cockpit_Eject_07e72e+$68`.
pub fn cockpit_eject_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(388);
    probe(m, t);
    let p = owner(m, t);
    cockpit_report(m, t, p);
    for b in L::COCKPIT_BOXES {
        m.write_u32(t + L::CONTACT_BOX, b);
        contact::touch_players(m, t);
    }
    anim::step(m, t);
    platforms_at(m, t, L::COCKPIT_PLATFORMS);
    bob(m, t);
    let high = m.read_u16(t + L::Y) as i16 <= L::COCKPIT_GONE_Y;
    if taken(m, high, 40) {
        let p = owner(m, t);
        m.write_u8(p + L::STATE, L::STATE_GONE);
        m.write_u16(t + L::VEL_Y, L::COCKPIT_GONE_VY);
    }
    quit_if_leader_dead(m, t, H::MARK_DEAD);
    Flow::Return
}

// --- Contact markers ---------------------------------------------------------

fn mark(m: &mut impl Machine, (box_, dx): (u32, u16)) -> Flow {
    let t = m.task_register();
    m.spend(72);
    m.write_u32(t + L::CONTACT_BOX, box_);
    m.write_u16(t + L::MARK_DX, dx);
    set_handler(m, t, H::MARK_LOOP);
    Flow::Return
}

/// Left side contact marker. Original: `Carrier_Mark_Left_07e854`.
pub fn mark_left(m: &mut impl Machine) -> Flow {
    mark(m, L::MARK_LEFT)
}

/// Right side contact marker. Original: `Carrier_Mark_Right_07e86a`.
pub fn mark_right(m: &mut impl Machine) -> Flow {
    mark(m, L::MARK_RIGHT)
}

/// Pushes the players from its side until the cockpit is released. Original:
/// `Carrier_Mark_Run_07e880`.
pub fn mark_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    let p = follow(m, t);
    let dx = m.read_u16(t + L::MARK_DX);
    add16(m, t + L::X, dx);
    contact::touch_players(m, t);
    let out = m.read_u8(p + L::PHASE) == 1;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Cockpit contact marker. Original: `Carrier_Mark_Cockpit_07e8b4`.
pub fn mark_cockpit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    m.write_u32(t + L::CONTACT_BOX, L::MARK_COCKPIT_BOX);
    set_handler(m, t, H::MARK_COCKPIT_LOOP);
    mark_cockpit_loop(m)
}

/// Original: `Carrier_Mark_Cockpit_07e8b4+$0E`.
pub fn mark_cockpit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    let p = follow(m, t);
    add16(m, t + L::X, L::MARK_COCKPIT_DX);
    contact::touch_players(m, t);
    let out = m.read_u8(p + L::PHASE) != 0;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

// --- Hatch ---------------------------------------------------------------

/// Hatch: on top of the hull, with its frame by the direction it moves in.
/// Original: `Carrier_Hatch_Init_07e8f2`.
pub fn hatch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(172);
    anim::alloc_entry(m, t, L::HATCH_GFX);
    let p = owner(m, t);
    let a = m.read_u16(p + L::ATTR).wrapping_add(L::HATCH_ATTR);
    m.write_u16(t + L::ATTR, a);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::PHASE, 0);
    m.write_u16(t + L::HATCH_FRAME, 0);
    start_state(m, t, L::HATCH_SCRIPTS[0], H::HATCH_LOOP);
    hatch_loop(m)
}

fn hatch_follow(m: &mut impl Memory, t: u32) -> u32 {
    let p = follow(m, t);
    let off = m.read_u16(p + L::BOB_OFFSET);
    add16(m, t + L::Y, off.wrapping_neg());
    p
}

/// Original: `Carrier_Hatch_Init_07e8f2+$38` (with `$080026`).
pub fn hatch_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(280);
    let p = hatch_follow(m, t);
    let f = m.read_u16(p + L::DRIFT);
    m.write_u16(t + L::HATCH_FRAME, f);
    let v = m.read_u32(L::HATCH_FRAMES + u32::from(f & 3) * 4);
    m.write_u32(t + L::SCRIPT_VAR, v);
    anim::step(m, t);
    let go = m.read_u8(p + L::PHASE) == 1;
    when(m, t, go, H::HATCH_OPEN);
    quit_if_leader_dead(m, t, H::KILL);
    Flow::Return
}

fn hatch_wait(m: &mut impl Machine, phase: u8, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(128);
    let p = hatch_follow(m, t);
    anim::step(m, t);
    let go = m.read_u8(p + L::PHASE) == phase;
    when(m, t, go, next);
    quit_if_leader_dead(m, t, H::KILL);
    Flow::Return
}

/// Opens when the cockpit is released. Original: `Carrier_Hatch_Open_07e986`.
pub fn hatch_open(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    start_state(m, t, L::HATCH_SCRIPTS[1], H::HATCH_OPEN_LOOP);
    hatch_open_loop(m)
}

/// Original: `Carrier_Hatch_Open_07e986+$12`.
pub fn hatch_open_loop(m: &mut impl Machine) -> Flow {
    hatch_wait(m, 2, H::HATCH_OPEN2)
}

/// Opens fully when the cockpit leaves. Original: `Carrier_Hatch_Open2_07e9da`.
pub fn hatch_open2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    start_state(m, t, L::HATCH_SCRIPTS[2], H::HATCH_OPEN2_LOOP);
    hatch_open2_loop(m)
}

/// Original: `Carrier_Hatch_Open2_07e9da+$12`.
pub fn hatch_open2_loop(m: &mut impl Machine) -> Flow {
    hatch_wait(m, 3, H::HATCH_DROP)
}

/// Comes loose. Original: `Carrier_Hatch_Drop_07ea2e`.
pub fn hatch_drop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    start_state(m, t, L::HATCH_SCRIPTS[3], H::HATCH_DROP_LOOP);
    hatch_drop_loop(m)
}

/// Original: `Carrier_Hatch_Drop_07ea2e+$12`.
pub fn hatch_drop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    hatch_follow(m, t);
    let dx = m.read_u16(t + L::HATCH_DROP_DX);
    add16(m, t + L::X, dx.wrapping_neg());
    let go = anim::step(m, t);
    when(m, t, go, H::HATCH_FALL);
    quit_if_leader_dead(m, t, H::KILL);
    Flow::Return
}

/// Falls: tells the carrier (`PHASE` = $FF) and goes when the script ends.
/// Original: `Carrier_Hatch_Fall_07ea80`.
pub fn hatch_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    anim::alloc_entry(m, t, L::HATCH_FALL_GFX);
    let p = owner(m, t);
    m.write_u8(p + L::PHASE, L::DEAD);
    add16(m, t + L::Y, 0xFFFC);
    start_state(m, t, L::FALL_SCRIPT, H::HATCH_FALL_LOOP);
    hatch_fall_loop(m)
}

/// Original: `Carrier_Hatch_Fall_07ea80+$2A`.
pub fn hatch_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::KILL);
    m.spend(16);
    Flow::Return
}

// --- Cannons -----------------------------------------------------------------

/// Cannon dropped by the carrier. Original: `Carrier_Cannon_Init_07eac2`.
pub fn cannon(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    anim::alloc_entry(m, t, L::CANNON_GFX);
    let p = owner(m, t);
    let a = m.read_u16(p + L::ATTR).wrapping_add(L::CANNON_ATTR);
    m.write_u16(t + L::ATTR, a);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::PHASE, 0);
    manual_icons::stop_motion(m, t);
    start_state(m, t, L::CANNON_SCRIPT, H::CANNON_LOOP);
    cannon_loop(m)
}

/// Original: `Carrier_Cannon_Init_07eac2+$3A`.
pub fn cannon_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::CANNON_FALL);
    quit_if_seen_off(m, t, None);
    Flow::Return
}

/// Original: `Carrier_Cannon_Fall_07eb2a`.
pub fn cannon_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y, L::CANNON_FALL_VY);
    start_state(m, t, L::CANNON_FALL_SCRIPT, H::CANNON_FALL_LOOP);
    cannon_fall_loop(m)
}

/// Original: `Carrier_Cannon_Fall_07eb2a+$1E`.
pub fn cannon_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    probe(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::KILL);
    quit_if_seen_off(m, t, None);
    Flow::Return
}

// --- Soldier spawner ---------------------------------------------------------

fn spawner_common(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(120);
    m.write_u8(t + L::PHASE, 0);
    m.write_u8(t + L::SLOTS, 0);
    for f in L::SLOT_TIMERS {
        m.write_u8(t + f, 0);
    }
    m.write_u16(t + L::KILLS, 0);
    set_handler(m, t, H::SPAWNER_LOOP);
    Flow::Return
}

/// Original: `Carrier_Spawner_Init_07eb76`.
pub fn spawner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(22);
    m.write_u8(t + L::STATE, 0);
    spawner_common(m, t)
}

/// Spawner with two soldiers leaning out at the sides of the hatch. Original:
/// `Carrier_Spawner_Init_07eb76+$08`.
pub fn spawner_pair(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    m.write_u8(t + L::STATE, 0);
    for (k, (arc, slot)) in L::CREW_ARC.into_iter().enumerate() {
        let c = spawn_child(m, t, H::CREW);
        if k == 1 {
            m.write_u8(c + L::FACING, 1);
        }
        m.write_u16(c + L::SLOT, slot);
        m.write_u16(c + L::ARC, arc);
    }
    spawner_common(m, t)
}

/// Sends out a soldier for each free slot every `RATE` passes; with the carrier
/// wrecked, waits for the cockpit. Original: `Carrier_Spawner_Run_07ebe6`.
pub fn spawner_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    spawn_rate(m, t);
    for k in 0..3 {
        m.spend(16);
        let busy = m.read_u8(t + L::SLOTS) & (1 << k) != 0;
        if branch(m, busy) {
            continue;
        }
        let n = m.read_u8(t + L::SLOT_TIMERS[k]).wrapping_add(1);
        m.write_u8(t + L::SLOT_TIMERS[k], n);
        let early = n < m.read_u8(t + L::RATE);
        m.spend(36);
        if !taken(m, !early, 84) {
            continue;
        }
        m.write_u8(t + L::SLOT_TIMERS[k], 0);
        let c = spawn_child(m, t, H::TROOPER);
        m.write_u16(c + L::TARGET_DX, L::SLOT_DX[k]);
        m.write_u16(c + L::SLOT, k as u16);
    }
    m.spend(72);
    let p = follow(m, t);
    let wrecked = m.read_u8(p + L::STATE) == L::STATE_WRECKED;
    if taken(m, wrecked, 40) {
        m.write_u8(t + L::STATE, L::DEAD);
        set_handler(m, t, H::SPAWNER_WAIT);
    }
    quit_if_leader_dead(m, t, H::MARK_DEAD);
    Flow::Return
}

/// Follows the carrier until the cockpit is released. Original:
/// `Carrier_Spawner_WaitParent_07ecd0`.
pub fn spawner_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    let p = follow(m, t);
    let go = m.read_u8(p + L::PHASE) == 1;
    when(m, t, go, H::KILL);
    quit_if_leader_dead(m, t, H::MARK_DEAD);
    Flow::Return
}

/// Spawn rate (passes) by difficulty and kills. Original:
/// `Carrier_Spawner_RateFromTbl_07ed00` / `…B_07ed2a`.
pub fn spawn_rate(m: &mut impl Memory, t: u32) {
    m.spend(178);
    let k = usize::from(m.read_u16(t + L::KILLS) as i16 > L::KILLS_HARD);
    branch(m, k == 1);
    let v = soldier::by_difficulty(m, t, L::RATE_TABLES[k]) as u8;
    m.write_u8(t + L::RATE, (u32::from(v) * L::RATE_SCALE) as u8);
}

/// Wait by difficulty and the spawner's kills. Original:
/// `Carrier_Trooper_HPFromTbl_07ed4a`.
pub fn trooper_wait(m: &mut impl Memory, t: u32) {
    m.spend(96);
    let p = owner(m, t);
    let k = usize::from(m.read_u16(p + L::KILLS) as i16 > L::KILLS_HARD);
    branch(m, k == 1);
    let v = soldier::by_difficulty(m, t, L::WAIT_TABLES[k]);
    m.write_u16(t + L::WAIT, v);
}

/// Long wait. Original: `Carrier_Trooper_HPFromTblB_07ed6a`.
pub fn trooper_wait_b(m: &mut impl Memory, t: u32) {
    m.spend(64);
    let v = soldier::by_difficulty(m, t, L::WAIT_TABLES[1]);
    m.write_u16(t + L::WAIT, v);
}

// --- Hatch soldier -----------------------------------------------------------

/// Hit: frees his slot, counts the kill and dies as a soldier. Original:
/// `Carrier_Trooper_OnHit_07ef12`.
pub fn trooper_hit(m: &mut impl Machine, t: u32) {
    m.spend(32);
    let hit = fort::hit_side(m, t).is_some();
    if !taken(m, hit, 124) {
        return;
    }
    let b = bit_of(m, t, L::SLOT);
    let p = owner(m, t);
    clear8(m, p + L::SLOTS, b);
    add16(m, p + L::KILLS, 1);
    death_attr(m, t, L::DEATH_ATTR, L::DEATH_ATTR_BITS);
    soldier::check_death(m, t);
}

fn trooper_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    trooper_hit(m, t);
    leader_gone(m, t);
    quit_if_leader_dead(m, t, H::KILL);
    Flow::Return
}

fn trooper_tail_stand(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    rider_parent_dead(m, t);
    trooper_hit(m, t);
    quit_if_leader_dead(m, t, H::KILL);
    Flow::Return
}

/// Soldier who comes out of the hatch: takes his slot and comes out. Original:
/// `Carrier_Trooper_Init_07ed7c`.
pub fn trooper(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(220);
    let b = bit_of(m, t, L::SLOT);
    let p = owner(m, t);
    set8(m, p + L::SLOTS, b);
    m.write_u16(t + L::WALK_LIMIT, 0);
    anim::alloc_entry(m, t, L::TROOPER_GFX);
    m.write_u8(t + L::SCRIPT_VAR, 1);
    trooper_wait(m, t);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::PHASE, 0);
    m.write_u16(t + L::HP, 1);
    manual_icons::stop_motion(m, t);
    start_state(m, t, L::TROOPER_SCRIPTS.out, H::TROOPER_LOOP);
    trooper_loop(m)
}

fn trooper_step(m: &mut impl Machine, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(32);
    track_arc(m, t);
    let go = anim::step(m, t);
    when(m, t, go, next);
    trooper_tail(m, t)
}

/// Original: `Carrier_Trooper_Init_07ed7c+$4C`.
pub fn trooper_loop(m: &mut impl Machine) -> Flow {
    trooper_step(m, H::TROOPER_JUMP)
}

/// Jumps out. Original: `Carrier_Trooper_Jump_07edf4`.
pub fn trooper_jump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::RUN_GFX);
    start_state(m, t, L::TROOPER_SCRIPTS.jump, H::TROOPER_JUMP_LOOP);
    trooper_jump_loop(m)
}

/// Original: `Carrier_Trooper_Jump_07edf4+$1C`.
pub fn trooper_jump_loop(m: &mut impl Machine) -> Flow {
    trooper_step(m, H::TROOPER_JUMPED)
}

/// Aterriza. Original: `Carrier_Trooper_Land_07ee3c`.
pub fn trooper_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    start_state(m, t, L::TROOPER_SCRIPTS.land, H::TROOPER_LAND_LOOP);
    trooper_land_loop(m)
}

/// Original: `Carrier_Trooper_Land_07ee3c+$12`.
pub fn trooper_land_loop(m: &mut impl Machine) -> Flow {
    trooper_step(m, H::TROOPER_RUN)
}

/// Runs right to his place. Original: `Carrier_Trooper_Run_07ee7a`.
pub fn trooper_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(22);
    m.write_u8(t + L::FACING, 1);
    trooper_run_common(m, t)
}

/// After the jump: slot 0's runs at once; the others land first. Original:
/// `Carrier_Trooper_Run_07ee7a+$0A`.
pub fn trooper_jumped(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let side = m.read_u16(t + L::SLOT) != 0;
    if branch(m, side) {
        return trooper_land(m);
    }
    trooper_run_common(m, t)
}

fn walk_speed(m: &mut impl Memory, t: u32) {
    m.write_u16(t + L::VEL_X, L::WALK_VX);
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, right, 12) {
        let v = m.read_u16(t + L::VEL_X);
        m.write_u16(t + L::VEL_X, v.wrapping_neg());
    }
}

fn trooper_run_common(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(140);
    anim::alloc_entry(m, t, L::RUN_GFX);
    manual_icons::stop_motion(m, t);
    walk_speed(m, t);
    m.write_u16(t + L::ARC, 0);
    start_state(m, t, L::TROOPER_SCRIPTS.run, H::TROOPER_RUN_LOOP);
    trooper_run_loop(m)
}

/// Original: `Carrier_Trooper_Run_07ee7a+$4C`.
pub fn trooper_run_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(78);
    track_arc(m, t);
    anim::step(m, t);
    let a = m.read_u16(t + L::ARC);
    let there = (a as i16 >> 8) as u16 == m.read_u16(t + L::TARGET_DX);
    if taken(m, there, 54) {
        manual_icons::stop_motion(m, t);
        set_handler(m, t, H::TROOPER_STAND);
    } else {
        m.spend(36);
        let v = m.read_u16(t + L::VEL_X);
        m.write_u16(t + L::ARC, a.wrapping_add(v));
    }
    trooper_tail(m, t)
}

/// Standing. Original: `Carrier_Trooper_Stand_07ef4a`.
pub fn trooper_stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    start_state(m, t, L::TROOPER_SCRIPTS.stand, H::TROOPER_STAND_LOOP);
    trooper_stand_loop(m)
}

/// Original: `Carrier_Trooper_Stand_07ef4a+$12`.
pub fn trooper_stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    track_arc(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::TROOPER_IDLE);
    trooper_tail_stand(m, t)
}

/// Waits and, when done, decides by the player. Original:
/// `Carrier_Trooper_Idle_07ef88`.
pub fn trooper_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    start_state(m, t, L::TROOPER_SCRIPTS.idle, H::TROOPER_IDLE_LOOP);
    trooper_idle_loop(m)
}

/// Original: `Carrier_Trooper_Idle_07ef88+$12`.
pub fn trooper_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    track_arc(m, t);
    anim::step(m, t);
    let over = m.read_u16(t + L::WAIT) == 0;
    if taken(m, over, 16) {
        decide_by_player(m, t);
    }
    m.spend(12);
    dec16(m, t + L::WAIT);
    trooper_tail_stand(m, t)
}

/// With the player near ends as after firing; otherwise aims or fires depending
/// on his facing. Original: `Carrier_Trooper_DecideByPlayer_07efcc`.
pub fn decide_by_player(m: &mut impl Machine, t: u32) {
    m.spend(40);
    let p = pickup::nearest_player_x(m, t).unwrap_or(PLAYER_ENTITY[1]);
    let (px, x) = (m.read_u16(p + L::X), m.read_u16(t + L::X));
    let right = px as i16 > x as i16;
    branch(m, !right);
    m.spend(if right { 20 } else { 32 });
    let d = if right { px.wrapping_sub(x) } else { x.wrapping_sub(px) };
    if branch(m, (d as i16) < L::NEAR_PLAYER) {
        // The original jumps to the end of the shot from this subroutine: on
        // return, the waiting loop runs its end part (for a second time).
        fire_done(m, t);
        return;
    }
    let mirrored = m.read_u8(t + L::FACING) & 1 != 0;
    m.spend(16 + 44);
    if !branch(m, mirrored) && right {
        m.spend(10);
    }
    set_handler(m, t, if right == mirrored { H::TROOPER_FIRE } else { H::TROOPER_AIM });
}

/// Apunta. Original: `Carrier_Trooper_Aim_07f022`.
pub fn trooper_aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    start_state(m, t, L::TROOPER_SCRIPTS.aim, H::TROOPER_AIM_LOOP);
    trooper_aim_loop(m)
}

/// Original: `Carrier_Trooper_Aim_07f022+$12`.
pub fn trooper_aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    track_arc(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::TROOPER_FIRE);
    trooper_tail_stand(m, t)
}

/// Turns and walks. Original: `Carrier_Trooper_Walk_07f060`.
pub fn trooper_turn_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ 1);
    trooper_walk(m)
}

/// Walks to his place. Original: `Carrier_Trooper_Walk_07f060+$06`.
pub fn trooper_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    manual_icons::stop_motion(m, t);
    walk_speed(m, t);
    m.write_u16(t + L::WALK_LIMIT, 0);
    start_state(m, t, L::TROOPER_SCRIPTS.run, H::TROOPER_WALK_LOOP);
    trooper_walk_loop(m)
}

/// Walks until the wait ends or he reaches the edge of his side. Original:
/// `Carrier_Trooper_Walk_07f060+$38`.
pub fn trooper_walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    track_arc(m, t);
    anim::step(m, t);
    let over = dec16(m, t + L::WAIT) == 0;
    let stop = if branch(m, over) {
        true
    } else {
        m.spend(82 + 12);
        let v = m.read_u16(t + L::VEL_X);
        let a = m.read_u16(t + L::ARC).wrapping_add(v);
        m.write_u16(t + L::ARC, a);
        let d = a as i16 >> 8;
        if !branch(m, (v as i16) < 0) {
            let there = d >= m.read_u16(t + L::TARGET_DX) as i16;
            m.spend(if there { 0 } else { 10 });
            branch(m, there)
        } else {
            let there = d <= m.read_u16(t + L::WALK_LIMIT) as i16;
            !branch(m, !there)
        }
    };
    if stop {
        m.spend(44);
        manual_icons::stop_motion(m, t);
        set_handler(m, t, H::TROOPER_STOP);
    }
    trooper_tail(m, t)
}

/// Stops; with the wait over waits again, otherwise turns. Original:
/// `Carrier_Trooper_Stop_07f0fc`.
pub fn trooper_stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    start_state(m, t, L::TROOPER_SCRIPTS.stand, H::TROOPER_STOP_LOOP);
    trooper_stop_loop(m)
}

/// Original: `Carrier_Trooper_Stop_07f0fc+$12`.
pub fn trooper_stop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    track_arc(m, t);
    let ended = anim::step(m, t);
    if taken(m, ended, 40) {
        set_handler(m, t, H::TROOPER_TURN);
        let go = m.read_u16(t + L::WAIT) == 0;
        when(m, t, go, H::TROOPER_IDLE);
    }
    trooper_tail(m, t)
}

/// Original: `Carrier_Trooper_Turn_07f148`.
pub fn trooper_turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    start_state(m, t, L::TROOPER_SCRIPTS.land, H::TROOPER_TURN_LOOP);
    trooper_turn_loop(m)
}

/// Original: `Carrier_Trooper_Turn_07f148+$12`.
pub fn trooper_turn_loop(m: &mut impl Machine) -> Flow {
    trooper_step(m, H::TROOPER_TURN_WALK)
}

/// Fires (random flash variant). Original: `Carrier_Trooper_Fire_07f186`.
pub fn trooper_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    let v = random(m, 3) as u8;
    m.write_u8(t + L::SCRIPT_VAR, v);
    start_state(m, t, L::TROOPER_SCRIPTS.fire, H::TROOPER_FIRE_LOOP);
    trooper_fire_loop(m)
}

/// Original: `Carrier_Trooper_Fire_07f186+$20`.
pub fn trooper_fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    track_arc(m, t);
    let ended = anim::step(m, t);
    if !branch(m, !ended) {
        fire_done(m, t);
        return Flow::Return;
    }
    trooper_tail_stand(m, t)
}

/// After firing: new wait; with the carrier damaged, sometimes changes slot (0
/// or 2) and mounts again; slot 1's walks. Original:
/// `Carrier_Trooper_Fire_07f186+$2E`.
fn fire_done(m: &mut impl Machine, t: u32) {
    m.spend(92);
    trooper_wait(m, t);
    set_handler(m, t, H::TROOPER_IDLE);
    let p = owner(m, t);
    let g = owner(m, p);
    let low = m.read_u16(g + L::HP) as i16 <= L::BOSS_LOW_HP;
    if taken(m, low, 32) && {
        let change = random(m, 0xF) >= 9;
        taken(m, change, 92)
    } {
        let b = bit_of(m, t, L::SLOT);
        let p = owner(m, t);
        clear8(m, p + L::SLOTS, b);
        let s = random(m, 1) * 2;
        m.write_u16(t + L::SLOT, s);
        // `jmp $07F64A`: the middle of `Carrier_Rider_ParentDeadCheck` and its
        // `rts`.
        rider_reset(m, t);
        return;
    }
    m.spend(16);
    let go = m.read_u16(t + L::SLOT) == 1;
    when(m, t, go, H::TROOPER_WALK);
    trooper_tail_stand(m, t);
}

// --- Jinetes -------------------------------------------------------------------

/// Allocates the rider's graphic. Called by the rider's jump scripts with
/// command `$08`. Original: `AnimOp08_Sfx28_19c956`.
pub fn rider_gfx(m: &mut impl Machine) {
    let t = m.task_register();
    m.spend(36);
    let mut r = m.regs();
    r.d[1] = (r.d[1] & 0xFFFF_0000) | u32::from(L::RIDER_GFX);
    m.set_regs(r);
    anim::alloc_entry(m, t, L::RIDER_GFX);
}

/// With the parent dead (`STATE` = $FF) mounts again (or dies, if type 1).
/// Original: `Carrier_Rider_ParentDeadCheck_07f63c`.
pub fn rider_parent_dead(m: &mut impl Memory, t: u32) {
    m.spend(32);
    let p = owner(m, t);
    let dead = m.read_u8(p + L::STATE) == L::DEAD;
    if taken(m, dead, 0) {
        rider_reset(m, t);
    } else {
        m.spend(16);
    }
}

fn rider_reset(m: &mut impl Memory, t: u32) {
    m.spend(64);
    let p = owner(m, t);
    let y = m.read_u16(p + L::Y).wrapping_sub(L::RIDER_DY);
    m.write_u16(t + L::RIDER_BASE_Y, y);
    let corpse = m.read_u16(t + L::RIDER_KIND) == 1;
    m.spend(44);
    let h = if taken(m, corpse, 32) { H::CORPSE } else { H::RIDER_RIDE };
    set_handler(m, t, h);
}

/// Rider: random facing and type (0…2); type 1 dies at once. Original:
/// `Carrier_Rider_Init_07f22a`.
pub fn rider(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    let f = random(m, 1) as u8;
    m.write_u8(t + L::FACING, f);
    let mut k = random(m, 3);
    if taken(m, k == 3, 4) {
        k = 2;
    }
    m.write_u16(t + L::RIDER_KIND, k);
    m.write_u16(t + L::WALK_LIMIT, 0);
    let p = owner(m, t);
    let y = m.read_u16(p + L::Y).wrapping_sub(L::RIDER_DY);
    m.write_u16(t + L::RIDER_BASE_Y, y);
    m.spend(44);
    let h = if taken(m, k == 1, 32) { H::CORPSE } else { H::RIDER_JUMP };
    set_handler(m, t, h);
    Flow::Return
}

/// Mounted. Original: `Carrier_Rider_Ride_07f282`.
pub fn rider_ride(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::RIDER_GFX);
    start_state(m, t, L::RIDER_RIDE_SCRIPT, H::RIDER_RIDE_LOOP);
    rider_ride_loop(m)
}

/// Original: `Carrier_Rider_Ride_07f282+$1C`.
pub fn rider_ride_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    track_arc(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::RIDER_JUMP);
    quit_if_seen_off(m, t, None);
    Flow::Return
}

fn rider_jump_init(m: &mut impl Machine, t: u32, loop_h: u32) {
    anim::alloc_entry(m, t, L::RIDER_GFX);
    death_attr(m, t, L::DEATH_ATTR, L::DEATH_ATTR_BITS);
    m.write_u8(t + L::STATE, 0);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, loop_h);
    let k = usize::from(m.read_u16(t + L::RIDER_KIND) != 0);
    let cost = if branch(m, k == 1) { 36 } else { 46 };
    m.spend(cost);
    anim::start(m, t, L::RIDER_JUMP_SCRIPTS[k]);
}

/// Jumps off the remains. Original: `Carrier_Rider_Jump_07f2ca`.
pub fn rider_jump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    video::release_task_entries(m, t);
    rider_jump_init(m, t, H::RIDER_JUMP_LOOP);
    rider_jump_loop(m)
}

/// Follows the arc until the script lets go (`STATE` ≠ 0), then falls.
/// Original: `Carrier_Rider_JumpRun_07f324`.
pub fn rider_jump_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let loose = m.read_u8(t + L::STATE) != 0;
    if branch(m, loose) {
        m.spend(36);
        set_handler(m, t, H::RIDER_FALL);
        return rider_fall(m);
    }
    m.spend(24);
    track_arc(m, t);
    rider_fall_common(m, t)
}

/// Jumps off the cockpit (the gunner). Original: `Carrier_Rider_JumpB_07f33e`.
pub fn rider_jump_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    rider_jump_init(m, t, H::RIDER_JUMP_B_LOOP);
    rider_jump_b_loop(m)
}

/// Original: `Carrier_Rider_JumpBRun_07f392`.
pub fn rider_jump_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let loose = m.read_u8(t + L::STATE) != 0;
    if branch(m, loose) {
        m.spend(28);
        set_handler(m, t, H::RIDER_FALL);
        return rider_fall(m);
    }
    m.spend(24);
    gunner_track(m, t);
    rider_fall_common(m, t)
}

/// Falls to his resting Y and lands. Original: `Carrier_Rider_Fall_07f3a8`.
pub fn rider_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    probe(m, t);
    rider_fall_common(m, t)
}

fn rider_fall_common(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(48);
    anim::step(m, t);
    let base = m.read_u16(t + L::RIDER_BASE_Y);
    let landed = base.wrapping_sub(L::RIDER_LAND_DY) as i16 >= m.read_u16(t + L::Y) as i16;
    if taken(m, landed, 48) {
        m.write_u16(t + L::Y, base);
        set_handler(m, t, H::RIDER_LAND);
    }
    quit_if_seen_off(m, t, None);
    Flow::Return
}

/// Lands (no hit box). Original: `Carrier_Rider_Land_07f3e8`.
pub fn rider_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(200);
    anim::alloc_entry(m, t, L::HATCH_FALL_GFX);
    death_attr(m, t, L::DEATH_ATTR, L::DEATH_ATTR_BITS);
    manual_icons::stop_motion(m, t);
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, right, 12) {
        let v = m.read_u16(t + L::VEL_X);
        m.write_u16(t + L::VEL_X, v.wrapping_neg());
    }
    anim::start(m, t, L::RIDER_LAND_SCRIPT);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    set_handler(m, t, H::RIDER_LAND_LOOP);
    rider_probe_loop(m, H::RIDER_FLEE, None)
}

fn rider_probe_loop(m: &mut impl Machine, next: u32, margins: Option<u32>) -> Flow {
    let t = m.task_register();
    m.spend(32);
    probe(m, t);
    let go = anim::step(m, t);
    when(m, t, go, next);
    quit_if_seen_off(m, t, margins);
    Flow::Return
}

/// Original: `Carrier_Rider_Land_07f3e8+$4E`.
pub fn rider_land_loop(m: &mut impl Machine) -> Flow {
    rider_probe_loop(m, H::RIDER_FLEE, None)
}

/// Huye. Original: `Carrier_Rider_Flee_07f464`.
pub fn rider_flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_X, L::RIDER_FLEE_VX);
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, right, 12) {
        m.write_u16(t + L::VEL_X, L::RIDER_FLEE_VX.wrapping_neg());
    }
    anim::start(m, t, L::FALL_SCRIPT);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    set_handler(m, t, H::RIDER_FLEE_LOOP);
    rider_flee_loop(m)
}

/// Original: `Carrier_Rider_Flee_07f464+$34`.
pub fn rider_flee_loop(m: &mut impl Machine) -> Flow {
    rider_probe_loop(m, H::RIDER_DIVE, None)
}

/// Dives. Original: `Carrier_Rider_Dive_07f4c6`.
pub fn rider_dive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    anim::alloc_entry(m, t, L::RIDER_GFX);
    add16(m, t + L::Y, L::RIDER_DIVE_DY.wrapping_neg());
    death_attr(m, t, L::RIDER_DIVE_ATTR.0, L::RIDER_DIVE_ATTR.1);
    start_state(m, t, L::RIDER_DIVE_SCRIPTS[0], H::RIDER_DIVE_LOOP);
    rider_dive_loop(m)
}

/// Original: `Carrier_Rider_Dive_07f4c6+$38`.
pub fn rider_dive_loop(m: &mut impl Machine) -> Flow {
    rider_probe_loop(m, H::RIDER_SWING, Some(L::RIDER_DIVE_MARGINS))
}

/// Airborne: past a certain distance rises a little; lands if hit. Original:
/// `Carrier_Rider_DiveRun_07f532`.
pub fn rider_swing(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::start(m, t, L::RIDER_DIVE_SCRIPTS[1]);
    m.write_u16(t + L::RIDER_SWING, 0);
    set_handler(m, t, H::RIDER_SWING_LOOP);
    rider_swing_loop(m)
}

/// Original: `Carrier_Rider_DiveRun_07f532+$18`.
pub fn rider_swing_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    probe(m, t);
    let s = m.read_u16(t + L::VEL_X).wrapping_add(m.read_u16(t + L::RIDER_SWING));
    m.write_u16(t + L::RIDER_SWING, s);
    taken(m, (s as i16) < 0, 4);
    if taken(m, (s as i16).wrapping_abs() >= L::RIDER_SWING_MAX, 12) {
        m.write_u16(t + L::VEL_Y, L::RIDER_SWING_VY);
    }
    anim::step(m, t);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, H::RIDER_DIVE_LAND);
    quit_if_seen_off(m, t, Some(L::RIDER_DIVE_MARGINS));
    Flow::Return
}

/// Lands from the dive. Original: `Carrier_Rider_DiveLand_07f5a4`.
pub fn rider_dive_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    start_state(m, t, L::RIDER_DIVE_SCRIPTS[2], H::RIDER_DIVE_LAND_LOOP);
    rider_dive_land_loop(m)
}

/// Original: `Carrier_Rider_DiveLand_07f5a4+$12`.
pub fn rider_dive_land_loop(m: &mut impl Machine) -> Flow {
    rider_probe_loop(m, H::RIDER_FLEE_B, Some(L::RIDER_DIVE_MARGINS))
}

/// Leaves with the scene. Original: `Carrier_Rider_FleeB_07f5ea`.
pub fn rider_flee_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    add16(m, t + L::Y, L::RIDER_DIVE_DY);
    manual_icons::stop_motion(m, t);
    start_state(m, t, L::FALL_SCRIPT, H::RIDER_FLEE_B_LOOP);
    rider_flee_b_loop(m)
}

/// Original: `Carrier_Rider_FleeB_07f5ea+$1E`.
pub fn rider_flee_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::KILL);
    quit_if_seen_off(m, t, Some(L::RIDER_DIVE_MARGINS));
    Flow::Return
}

// --- Cockpit gunner ----------------------------------------------------------

/// Gunner manager: his pose and first reload; then reloads, fires and jumps
/// from time to time while the carrier is still wrecked. Original:
/// `Carrier_Gunner_Init_07f674`.
pub fn gunner_mgr(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(212);
    spawn_child(m, t, H::GUNNER_POSE);
    spawn_child(m, t, H::GUNNER_RELOAD);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::GUNNER_BUSY, 1);
    m.write_u16(t + L::GUNNER_POSE, 0);
    let (r, j, f) = L::GUNNER_PERIODS;
    m.write_u16(t + L::GUNNER_RELOAD_TIMER, r);
    m.write_u16(t + L::GUNNER_JUMP_TIMER, j);
    m.write_u16(t + L::GUNNER_FIRE_TIMER, f);
    m.write_u8(t + L::GUNNER_HOLD, 0);
    set_handler(m, t, H::GUNNER_MGR_LOOP);
    gunner_mgr_loop(m)
}

/// Original: `Carrier_Gunner_Init_07f674+$4C`.
pub fn gunner_mgr_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    let (r, _, f) = L::GUNNER_PERIODS;
    let free = m.read_u8(t + L::GUNNER_BUSY) & 1 == 0;
    if taken(m, free, 12) && {
        let over = dec16(m, t + L::GUNNER_RELOAD_TIMER) == 0;
        taken(m, over, 60)
    } {
        m.write_u16(t + L::GUNNER_RELOAD_TIMER, r);
        spawn_child(m, t, H::GUNNER_RELOAD);
    }
    let free = m.read_u8(t + L::GUNNER_BUSY) & 2 == 0;
    if taken(m, free, 12) && {
        let over = dec16(m, t + L::GUNNER_FIRE_TIMER) == 0;
        taken(m, over, 60)
    } {
        m.write_u16(t + L::GUNNER_FIRE_TIMER, f);
        spawn_child(m, t, H::GUNNER_FIRE);
    }
    let jump = dec16(m, t + L::GUNNER_JUMP_TIMER) == 0;
    if taken(m, jump, 100) {
        let (mask, half) = L::GUNNER_JUMP_SPREAD;
        let v = random(m, mask).wrapping_sub(half).wrapping_add(L::GUNNER_JUMP_BASE);
        m.write_u16(t + L::GUNNER_JUMP_TIMER, v);
        spawn_child(m, t, H::GUNNER_JUMP);
    }
    let p = owner(m, t);
    let done = m.read_u8(p + L::STATE) != L::STATE_WRECKED;
    if taken(m, done, 40) {
        m.write_u8(t + L::STATE, L::DEAD);
        set_handler(m, t, H::KILL);
    }
    quit_if_leader_dead(m, t, H::MARK_DEAD);
    Flow::Return
}

fn gunner_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    deferred_release(m, t);
    quit_if_leader_dead(m, t, H::KILL);
    Flow::Return
}

/// Reloads (comes out of the cockpit). Original:
/// `Carrier_Gunner_Reload_07f768`.
pub fn gunner_reload(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(196);
    anim::alloc_entry(m, t, L::GUNNER_GFX);
    add16(m, t + L::ATTR, L::GUNNER_ATTRS.0);
    let p = owner(m, t);
    m.write_u8(p + L::GUNNER_HOLD, 1);
    set8(m, p + L::GUNNER_BUSY, 1);
    m.write_u8(t + L::GUNNER_BUSY, L::DEAD);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::GUNNER_STEP, 0);
    m.write_u16(t + L::GUNNER_KIND, 0);
    start_state(m, t, L::TROOPER_SCRIPTS.out, H::GUNNER_RELOAD_LOOP);
    gunner_reload_loop(m)
}

/// Original: `Carrier_Gunner_Reload_07f768+$4A`.
pub fn gunner_reload_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    cockpit_pos(m, t, L::GUNNER_DX);
    let go = anim::step(m, t);
    when(m, t, go, H::GUNNER_HOLD);
    gunner_tail(m, t)
}

/// Holds the pose and passes it to the manager. Original:
/// `Carrier_Gunner_Hold_07f7f0`.
pub fn gunner_hold(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    let p = owner(m, t);
    m.write_u8(p + L::GUNNER_HOLD, 0);
    start_state(m, t, L::GUNNER_HOLD_SCRIPT, H::GUNNER_HOLD_LOOP);
    gunner_hold_loop(m)
}

/// Original: `Carrier_Gunner_Hold_07f7f0+$1C`.
pub fn gunner_hold_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    cockpit_pos(m, t, L::GUNNER_DX);
    anim::step(m, t);
    let p = owner(m, t);
    let pose = m.read_u16(t + L::GUNNER_POSE);
    m.write_u16(p + L::GUNNER_POSE, pose);
    gunner_tail(m, t)
}

/// Gunner's pose in the cockpit. Original: `Carrier_Gunner_Pose_07f84a`.
pub fn gunner_pose(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    anim::alloc_entry(m, t, L::GUNNER_POSE_GFX);
    add16(m, t + L::ATTR, L::GUNNER_ATTRS.1);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::PHASE, 0);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::GUNNER_POSE_SCRIPT);
    set_handler(m, t, H::GUNNER_POSE_LOOP);
    Flow::Return
}

/// Follows the pose given by the manager (except while reloading); removed when
/// the manager ends. Original: `Carrier_Gunner_PoseRun_07f87c`.
pub fn gunner_pose_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    cockpit_pos(m, t, L::GUNNER_DX);
    let p = owner(m, t);
    let shown = m.read_u8(p + L::GUNNER_HOLD) != 1;
    if taken(m, shown, 16) {
        let gone = m.read_u8(p + L::STATE) == L::DEAD;
        if branch(m, gone) {
            m.spend(8);
            return tasks::finish(m);
        }
        m.spend(74);
        let k = u32::from(m.read_u16(p + L::GUNNER_POSE).wrapping_mul(4));
        let s = m.read_u32(L::GUNNER_POSES + k);
        anim::start(m, t, s);
    }
    m.spend(16);
    anim::step(m, t);
    quit_if_leader_dead(m, t, H::KILL);
    Flow::Return
}

/// Manager's shot: takes its bit. Original: `Carrier_Gunner_Fire_07f8dc`.
pub fn gunner_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(94);
    let p = owner(m, t);
    set8(m, p + L::GUNNER_BUSY, 2);
    m.write_u8(t + L::GUNNER_BUSY, L::DEAD);
    m.write_u16(t + L::GUNNER_STEP, 0xFFFF);
    m.write_u16(t + L::GUNNER_KIND, 1);
    add16(m, t + L::ATTR, L::GUNNER_ATTRS.2);
    gunner_out(m, t)
}

/// Gunner's jump out of the cockpit. Original:
/// `Carrier_Gunner_Fire_07f8dc+$26`.
pub fn gunner_jump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u8(t + L::GUNNER_BUSY, 0);
    m.write_u16(t + L::GUNNER_STEP, 0);
    m.write_u16(t + L::GUNNER_KIND, 2);
    add16(m, t + L::ATTR, L::GUNNER_ATTRS.3);
    gunner_out(m, t)
}

fn gunner_out(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(100);
    anim::alloc_entry(m, t, L::GUNNER_GFX);
    manual_icons::stop_motion(m, t);
    start_state(m, t, L::TROOPER_SCRIPTS.out, H::GUNNER_OUT_LOOP);
    gunner_out_loop(m)
}

/// Comes out of the cockpit and picks a random side. Original:
/// `Carrier_Gunner_Fire_07f8dc+$5E`.
pub fn gunner_out_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    cockpit_pos(m, t, L::GUNNER_DX);
    let ended = anim::step(m, t);
    if taken(m, ended, 68) {
        let s = random(m, 1) * 2;
        m.write_u16(t + L::SLOT, s);
        set_handler(m, t, H::GUNNER_LAND);
    }
    gunner_tail(m, t)
}

fn gunner_step(m: &mut impl Machine, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(32);
    gunner_track(m, t);
    let go = anim::step(m, t);
    when(m, t, go, next);
    gunner_tail(m, t)
}

/// Jumps onto the cockpit. Original: `Carrier_Gunner_Land_07f988`.
pub fn gunner_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    // The original checks `GUNNER_STEP` and branches to the next instruction.
    let step = m.read_u16(t + L::GUNNER_STEP);
    branch(m, step != 0);
    m.write_u16(t + L::ARC, 0);
    start_state(m, t, L::TROOPER_SCRIPTS.jump, H::GUNNER_LAND_LOOP);
    gunner_land_loop(m)
}

/// Original: `Carrier_Gunner_Land_07f988+$20`.
pub fn gunner_land_loop(m: &mut impl Machine) -> Flow {
    gunner_step(m, H::GUNNER_STAND)
}

/// Standing; the firing one sometimes walks at once. Original:
/// `Carrier_Gunner_Stand_07f9d0`.
pub fn gunner_stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let jumper = m.read_u16(t + L::GUNNER_STEP) == 0;
    if taken(m, jumper, 24) && {
        let now = rng::next(m).0 & 1 != 0;
        branch(m, now)
    } {
        return gunner_walk_common(m, t);
    }
    m.spend(64);
    start_state(m, t, L::TROOPER_SCRIPTS.land, H::GUNNER_STAND_LOOP);
    gunner_stand_loop(m)
}

/// Original: `Carrier_Gunner_Stand_07f9d0+$28`.
pub fn gunner_stand_loop(m: &mut impl Machine) -> Flow {
    gunner_step(m, H::GUNNER_WALK)
}

/// Walks facing right. Original: `Carrier_Gunner_Walk_07fa20`.
pub fn gunner_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    m.write_u8(t + L::FACING, 1);
    gunner_walk_common(m, t)
}

fn gunner_walk_common(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(120);
    manual_icons::stop_motion(m, t);
    walk_speed(m, t);
    m.write_u16(t + L::ARC, 0);
    start_state(m, t, L::TROOPER_SCRIPTS.run, H::GUNNER_WALK_LOOP);
    gunner_walk_loop(m)
}

/// Original: `Carrier_Gunner_Walk_07fa20+$36`.
pub fn gunner_walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    gunner_track(m, t);
    anim::step(m, t);
    let a = m.read_u16(t + L::ARC) as i16;
    taken(m, a < 0, 4);
    if taken(m, a.wrapping_abs() >= L::GUNNER_WALK_MAX, 44) {
        manual_icons::stop_motion(m, t);
        set_handler(m, t, H::GUNNER_STOP);
    }
    gunner_tail(m, t)
}

/// Stops. Original: `Carrier_Gunner_Stop_07fa92`.
pub fn gunner_stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    start_state(m, t, L::TROOPER_SCRIPTS.stand, H::GUNNER_STOP_LOOP);
    gunner_stop_loop(m)
}

/// Original: `Carrier_Gunner_Stop_07fa92+$12`.
pub fn gunner_stop_loop(m: &mut impl Machine) -> Flow {
    gunner_step(m, H::GUNNER_RIDE)
}

/// The firing one waits; the jumping one mounts and jumps out. Original:
/// `Carrier_Gunner_Ride_07facc`.
pub fn gunner_ride(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let shooter = m.read_u16(t + L::GUNNER_STEP) != 0;
    if branch(m, shooter) {
        return gunner_idle(m);
    }
    m.spend(84);
    anim::alloc_entry(m, t, L::RIDER_GFX);
    start_state(m, t, L::RIDER_RIDE_SCRIPT, H::GUNNER_RIDE_LOOP);
    gunner_ride_loop(m)
}

/// Original: `Carrier_Gunner_Ride_07facc+$24`.
pub fn gunner_ride_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    gunner_track(m, t);
    let ended = anim::step(m, t);
    if taken(m, ended, 76) {
        let p = owner(m, t);
        let y = m.read_u16(p + L::Y).wrapping_sub(L::RIDER_DY);
        m.write_u16(t + L::RIDER_BASE_Y, y);
        set_handler(m, t, H::RIDER_JUMP_B);
    }
    gunner_tail(m, t)
}

/// Original: `Carrier_Gunner_Idle_07fb28`.
pub fn gunner_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    trooper_wait_b(m, t);
    start_state(m, t, L::TROOPER_SCRIPTS.idle, H::GUNNER_IDLE_LOOP);
    gunner_idle_loop(m)
}

/// Original: `Carrier_Gunner_Idle_07fb28+$16`.
pub fn gunner_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    gunner_track(m, t);
    anim::step(m, t);
    let go = m.read_u16(t + L::WAIT) == 0;
    when(m, t, go, H::GUNNER_DECIDE);
    dec16(m, t + L::WAIT);
    gunner_tail(m, t)
}

/// Fires if facing the player; otherwise aims first. Original:
/// `Carrier_Gunner_Decide_07fb6e`.
pub fn gunner_decide(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let p = pickup::nearest_player_x(m, t).unwrap_or(PLAYER_ENTITY[1]);
    let right = m.read_u16(p + L::X) as i16 > m.read_u16(t + L::X) as i16;
    let mirrored = m.read_u8(t + L::FACING) & 1 != 0;
    branch(m, !right);
    if branch(m, right == mirrored) {
        return gunner_shoot(m);
    }
    m.spend(if right { 74 } else { 64 });
    start_state(m, t, L::TROOPER_SCRIPTS.aim, H::GUNNER_AIM_LOOP);
    gunner_aim_loop(m)
}

/// Original: `Carrier_Gunner_Decide_07fb6e+$3C`.
pub fn gunner_aim_loop(m: &mut impl Machine) -> Flow {
    gunner_step(m, H::GUNNER_SHOOT)
}

/// Fires (random flash variant). Original: `Squad_EscortInit_07fbd2`.
pub fn gunner_shoot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    let v = random(m, 3) as u8;
    m.write_u8(t + L::SCRIPT_VAR, v);
    start_state(m, t, L::TROOPER_SCRIPTS.fire, H::GUNNER_SHOOT_LOOP);
    gunner_shoot_loop(m)
}

/// Original: `Squad_EscortInit_07fbd2+$20`.
pub fn gunner_shoot_loop(m: &mut impl Machine) -> Flow {
    gunner_step(m, H::GUNNER_IDLE)
}

// --- Soldiers leaning out of the hatch ---------------------------------------

/// Leaning soldier: one of two variants at random; takes his slot. Original:
/// `Crew_Hatch_079b6e` (and `Crew_HatchB_079d9a`).
pub fn crew(m: &mut impl Machine) -> Flow {
    m.spend(24);
    let b = rng::next(m).0 & 1 != 0;
    if taken(m, b, 8) {
        return crew_init(m, 1);
    }
    crew_init(m, 0)
}

/// Variant B. Original: `Crew_HatchB_079d9a`.
pub fn crew_b(m: &mut impl Machine) -> Flow {
    crew_init(m, 1)
}

fn crew_init(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(196);
    let b = bit_of(m, t, L::SLOT);
    let p = owner(m, t);
    set8(m, p + L::SLOTS, b);
    anim::alloc_entry(m, t, L::CREW_GFX);
    add16(m, t + L::ATTR, 3);
    let a = m.read_u16(t + L::ATTR);
    anim::set_attr(m, t, a);
    m.write_u16(t + L::HP, 1);
    manual_icons::stop_motion(m, t);
    start_state(m, t, L::CREW_SCRIPTS[k].0, H::CREW_LOOP[k]);
    crew_loop(m, k)
}

/// Leaning out: explodes with the carrier; dies when hit. Original:
/// `Crew_Hatch_079b6e+$56` / `Crew_HatchB_079d9a+$42`.
pub fn crew_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(80);
    track_arc(m, t);
    anim::step(m, t);
    let p = owner(m, t);
    let down = m.read_u8(p + L::PHASE) == 3;
    if branch(m, down) || {
        m.spend(16);
        let dead = m.read_u8(p + L::STATE) == L::DEAD;
        !branch(m, !dead)
    } {
        m.spend(32);
        set_handler(m, t, H::EXPLOSION_STD);
    }
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, H::CREW_HIT[k]);
    quit_if_leader_dead(m, t, H::CREW_GONE[k]);
    Flow::Return
}

/// Hit: variant B bleeds (if enabled). Original: `Crew_Hatch_079b6e+$A4` /
/// `Crew_HatchB_Land_079e2a`.
pub fn crew_hit(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 1 { 80 } else { 64 });
    let bloodless = k == 1 && m.read_u8(L::BLOOD) == 0;
    if k == 1 && taken(m, bloodless, 20) {
        anim::alloc_entry(m, t, L::CREW_DEATH_GFX);
    }
    start_state(m, t, L::CREW_SCRIPTS[k].1, H::CREW_HIT_LOOP[k]);
    crew_hit_loop(m, k)
}

/// Original: `Crew_Hatch_079b6e+$B6` / `Crew_HatchB_Land_079e2a+$26`.
pub fn crew_hit_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(32);
    track_arc(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::CREW_FADE[k]);
    m.spend(16);
    Flow::Return
}

/// Waits for his timer, frees the slot and leaves. Original:
/// `Crew_Hatch_079b6e+$CE` / `Crew_HatchB_Flee_079e68`.
pub fn crew_fade(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::TIMER_C, L::CREW_FADE);
    set_handler(m, t, H::CREW_FADE_LOOP[k]);
    crew_fade_loop(m)
}

/// Original: `Crew_Hatch_079b6e+$DA` / `Crew_HatchB_Flee_079e68+$0C`.
pub fn crew_fade_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    track_arc(m, t);
    anim::step(m, t);
    let waiting = m.read_u8(t + L::TIMER_C) != 0;
    if branch(m, waiting) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(44 + 8);
    let b = bit_of(m, t, L::SLOT);
    let p = owner(m, t);
    clear8(m, p + L::SLOTS, b);
    tasks::finish(m)
}
