//! Enemy of type `$46`: appears on the ground (with an entry animation if due),
//! walks in his facing at the speed of the difficulty and, on reaching an edge,
//! stops, looks around, turns and waits a random time before walking again.
//! When hit he drops his item and dies (as a soldier or with the pair of
//! smokes); removed out of view.
//!
//! Original: `Enemy46_Boot_046140` … `Enemy46_Tail_046220`, the following
//! states `$046260`–`$04631E`, `Drop_ProbeAndNudgeY_0463c2` and `$0463BA`
//! (`asm/enemies/vehicles/deploy_045f2c.s`).

use super::{anim, collision, fort, items, platforms, player_ground, rng, soldier, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{enemy46 as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Ground probe leaving the registers like the original (`$027EBA`): `a1` =
/// record tested, `d3`/`d4` = cell. Returns whether it is airborne.
fn probe(m: &mut impl Machine, t: u32) -> bool {
    let mut r = m.regs();
    let f = collision::probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16));
    r.a[1] = f.hit.unwrap_or(f.record);
    r.d[3] = (r.d[3] & 0xFFFF_0000) | u32::from(f.at.0);
    r.d[4] = (r.d[4] & 0xFFFF_0000) | u32::from(f.at.1);
    m.set_regs(r);
    f.in_air
}

/// Alta. Original: `Enemy46_Boot_046140`.
pub fn boot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 100);
    collision::snap_to_ground(m, t);
    let alt = m.read_u8(t + L::ALT) != 0;
    let gfx = if taken(m, alt, 4) { L::GFX.1 } else { L::GFX.0 };
    anim::alloc_entry(m, t, gfx);
    let f = m.read_u8(t + L::P_FACING);
    m.write_u8(t + L::FACING, f);
    anim::set_attr(m, t, L::ATTR_INIT);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::ATTR_SET);
    let skip = m.read_u8(t + L::P_INTRO) == 0;
    if branch(m, skip) {
        return walk(m);
    }
    m.spend(64);
    anim::start(m, t, L::S_INTRO);
    set_handler(m, t, L::INTRO);
    intro(m)
}

/// Entry animation (falling if not on ground). Original:
/// `Enemy46_PhaseA_046192`.
pub fn intro(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16 + 10);
    platforms::move_with_scene(m, t);
    let air = probe(m, t);
    if taken(m, air, 16) {
        collision::fall(m, t);
    }
    let go = anim::step(m, t);
    when(m, t, go, L::WALK);
    tail(m)
}

/// Starts walking. Original: `Enemy46_Move_0461BC`.
pub fn walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 76);
    let v = soldier::by_difficulty(m, t, L::SPEED_TABLE);
    let left = m.read_u8(t + L::FACING) & 1 == 0;
    let v = if taken(m, left, 4) { v.wrapping_neg() } else { v };
    m.write_u16(t + L::VEL_X, v);
    anim::start(m, t, L::S_WALK);
    set_handler(m, t, L::WALK_RUN);
    walk_run(m)
}

/// Walking; stops at an edge. Original: `Enemy46_PhaseB_0461EA`.
pub fn walk_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    let air = probe(m, t);
    if taken(m, air, 26) {
        collision::fall(m, t);
    } else {
        m.spend(32);
        player_ground::move_ground(m, t);
        let edge = m.read_u8(t + L::FLAGS_5A) & L::AT_EDGE != 0;
        when(m, t, edge, L::STOP);
    }
    anim::step(m, t);
    tail(m)
}

/// End of every state: when hit drops his item and dies; removed out of view.
/// Original: `Enemy46_Tail_046220`.
pub fn tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 20 + 16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 28) {
        drop_item(m, t);
        let alt = m.read_u8(t + L::ALT) != 0;
        let plain = !branch(m, alt);
        m.spend(if plain { 26 } else { 32 });
        if plain {
            soldier::check_death(m, t);
        } else {
            set_handler(m, t, L::SMOKE_DEATH);
        }
    }
    let go = items::out_of_view(m, t, None);
    when(m, t, go, L::FREE);
    Flow::Return
}

/// Drops the item he carries (slightly below him). Original:
/// `Drop_ProbeAndNudgeY_0463c2`.
pub fn drop_item(m: &mut impl Memory, t: u32) {
    m.spend(32 + 16);
    let kind = m.read_u8(t + L::ALT);
    let item = items::spawn_here(m, t, kind, L::DROP_FIELD);
    taken(m, item.is_some(), 12);
    if let Some(o) = item {
        let y = m.read_u16(o + L::Y);
        m.write_u16(o + L::Y, y.wrapping_add(L::DROP_DY));
    }
}

/// Original: `$046260`.
pub fn stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_STOP);
    set_handler(m, t, L::STOP_RUN);
    stop_run(m)
}

/// Original: `$046272`.
pub fn stop_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 10);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::TURN);
    tail(m)
}

/// Turns around (and counts the turns). Original: `$04628A`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    let n = m.read_u16(t + L::TURNS);
    m.write_u16(t + L::TURNS, n.wrapping_add(1));
    anim::start(m, t, L::S_TURN);
    set_handler(m, t, L::TURN_RUN);
    turn_run(m)
}

/// Original: `$0462A0`.
pub fn turn_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 10);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 44) {
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f ^ 1);
        set_handler(m, t, L::WAIT);
    }
    tail(m)
}

/// Waits a random time in one of four random poses. Original: `$0462C0`.
pub fn wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(106 + 28);
    let (r, _) = rng::next(m);
    m.write_u16(t + L::TIMER, (r & L::WAIT_RAND).wrapping_add(L::WAIT_MIN));
    let (r, _) = rng::next(m);
    let script = m.read_u32(L::WAIT_SCRIPTS + u32::from(r & 3) * 4);
    if taken(m, script != 0xFFFF_FFFF, 16) {
        anim::start(m, t, script);
    }
    set_handler(m, t, L::WAIT_RUN);
    wait_run(m)
}

/// Original: `$0462FE`.
pub fn wait_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 10);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let go = n as i16 <= 0;
    when(m, t, go, L::WALK);
    tail(m)
}

/// Goes down. Original: `$0463BA`.
pub fn free(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}
