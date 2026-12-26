//! Piece launcher: a child task that, every so many frames, releases one or
//! several tasks (fixed or picked at random from a table) with a random offset,
//! following the layer and copying its owner's scale. Used by the deaths of
//! bosses, vehicles and soldiers.
//!
//! Also the four splinters of the Slug's explosion: they leave in random
//! directions (one per quadrant) dropping explosions while there is room in the
//! video queue.
//!
//! Original: `Entity_InstallHandlerAndCopyXf` (`$077C7E`),
//! `Spawner_Handler_077c98` (loop `$077CAE`), `Spawner_OffsetByParent_077da6`
//! (`asm/props/fx_explosions_platforms_crew_076000.s`), `$08189C`, `$0818AA`,
//! `Template_08121C` … `Template_081284` (loop `$0812BE`)
//! (`asm/enemies/squad/death_handlers_080736.s`) and `$05E804`.

use super::{anim, explosion, platforms, rng, tasks, trig};
use crate::cycles::branch;
use crate::layout::{spawner as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

/// Creates `t`'s child launcher with description `desc`. Returns the task.
/// Original: `$077C7E`.
pub fn install(m: &mut impl Memory, t: u32, desc: u32) -> u32 {
    m.spend(106);
    let (c, _) = tasks::spawn_last(m, L::INIT, t);
    anim::copy_sprite_pos(m, t, c);
    m.write_u32(c + L::DESC, desc);
    c
}

fn desc(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + L::DESC)
}

/// Original: `Spawner_Handler_077c98`.
pub fn init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    let d = desc(m, t);
    let period = m.read_u8(d + L::D_PERIOD);
    m.write_u8(t + L::TIMER, period);
    let count = m.read_u16(d + L::D_COUNT);
    m.write_u16(t + L::COUNT, count);
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

fn neg_if(v: u16, cond: bool) -> u16 {
    if cond { v.wrapping_neg() } else { v }
}

/// Placed relative to its owner with the description's offset. Original:
/// `Spawner_OffsetByParent_077da6`.
pub fn offset_by_parent(m: &mut impl Memory, t: u32) {
    let d = desc(m, t);
    let o = m.read_u32(t + T::OWNER);
    let left = m.read_u8(o + L::FLIP) & 1 != 0;
    m.spend(72 + 56 + 32);
    for _ in 0..2 {
        if !branch(m, !left) {
            m.spend(4);
        }
    }
    let dx = neg_if(m.read_u16(d + L::D_DX), left);
    let x = m.read_u16(o + L::X).wrapping_add(dx);
    m.write_u16(t + L::X, x);
    let dy = neg_if(m.read_u16(d + L::D_DY), left);
    let y = m.read_u16(o + L::Y).wrapping_add(dy);
    m.write_u16(t + L::Y, y);
}

/// Original: `$077CAE`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    explosion::follow_layer(m, t);
    let o = m.read_u32(t + T::OWNER);
    for f in L::SCALE {
        let v = m.read_u8(o + f);
        m.write_u8(t + f, v);
    }
    let d = desc(m, t);
    let burst = m.read_u8(t + L::TIMER) == L::BURST;
    if !branch(m, burst) {
        m.spend(12);
        let n = m.read_u8(t + L::TIMER).wrapping_sub(1);
        m.write_u8(t + L::TIMER, n);
        if branch(m, n != 0) {
            return count_down(m, t);
        }
        m.spend(36);
        let p = m.read_u8(d + L::D_PERIOD);
        m.write_u8(t + L::TIMER, p);
    }
    let follow = m.read_u8(d + L::D_FOLLOW) != 0;
    m.spend(28);
    if !branch(m, !follow) {
        m.spend(16);
        offset_by_parent(m, t);
    }
    loop {
        let mut handler = m.read_u32(d + L::D_HANDLER);
        let random = m.read_u8(d + L::D_RANDOM) != 0;
        m.spend(48);
        if !branch(m, !random) {
            m.spend(56);
            let (k, _) = rng::below(m, L::TABLE_LEN);
            handler = m.read_u32(handler + u32::from(k.wrapping_mul(4)));
        }
        m.spend(232);
        let (c, _) = tasks::spawn_last(m, handler, t);
        anim::copy_sprite_pos(m, t, c);
        let flip = m.read_u8(t + L::FLIP);
        // `$077DE4` and `$077DF2`: the sign by the flip.
        for bit in [1, 2] {
            m.spend(16 + 16);
            if !branch(m, flip & bit == 0) {
                m.spend(4);
            }
        }
        let n = m.read_u16(d + L::D_RAND_X);
        let (r, _) = rng::below(m, n);
        let x = m.read_u16(c + L::X).wrapping_add(neg_if(r, flip & 1 != 0));
        m.write_u16(c + L::X, x);
        let n = m.read_u16(d + L::D_RAND_Y);
        let (r, _) = rng::below(m, n);
        let y = m.read_u16(c + L::Y).wrapping_add(neg_if(r, flip & 2 != 0));
        m.write_u16(c + L::Y, y);
        let b = m.read_u8(t + L::FLAGS_12) & L::FLAGS_12_KEEP;
        let cb = m.read_u8(c + L::FLAGS_12);
        m.write_u8(c + L::FLAGS_12, cb | b);
        for f in L::SCALE {
            let v = m.read_u8(t + f);
            m.write_u8(c + f, v);
        }
        let timed = m.read_u8(t + L::TIMER) != L::BURST;
        if branch(m, timed) {
            return count_down(m, t);
        }
        let n = m.read_u16(t + L::COUNT).wrapping_sub(1);
        m.write_u16(t + L::COUNT, n);
        m.spend(12);
        if !branch(m, n != 0) {
            m.spend(10 + 8);
            return tasks::finish(m);
        }
    }
}

fn count_down(m: &mut impl Machine, t: u32) -> Flow {
    let n = m.read_u16(t + L::COUNT).wrapping_sub(1);
    m.write_u16(t + L::COUNT, n);
    m.spend(12);
    if !branch(m, n != 0) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Pieces of the Slug's explosion. Original: `$08189C`.
pub fn slug_debris(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(52);
    install(m, t, L::SLUG_DEBRIS)
}

/// The four splinters, children of `t`. Original: `$0818AA`.
pub fn shards(m: &mut impl Memory, t: u32) {
    m.spend(208);
    for h in L::SHARDS {
        let c = tasks::spawn(m, h, t);
        anim::copy_sprite_pos(m, t, c);
    }
}

/// Splinter of quadrant `k`: random direction within it. Original:
/// `Template_08121C` + `k`·`$20`.
pub fn shard(m: &mut impl Machine, k: u16) -> Flow {
    let t = m.task_register();
    m.spend(80 + [78, 86, 86, 76][usize::from(k)]);
    let (r, _) = rng::next(m);
    let angle = (r & L::QUADRANT_MASK).wrapping_add(k * L::QUADRANT);
    let (vx, vy) = trig::polar(m, angle, L::SHARD_SPEED);
    m.write_u16(t + L::VEL_X, vx as u16);
    m.write_u16(t + L::VEL_Y, vy as u16);
    m.write_u16(t + L::STEP_TIMER, L::SHARD_STEP);
    m.write_u16(t + L::STEP_PERIOD, L::SHARD_STEP);
    m.write_u16(t + L::BLASTS, L::SHARD_BLASTS);
    m.write_u32(t + T::HANDLER, L::SHARD_RUN);
    Flow::Return
}

/// Adds to a coordinate a speed in 1/256 with its fraction.
fn advance(m: &mut impl Memory, t: u32, pos: u32, sub: u32, v: u16) {
    let whole = ((v as i16) >> 8) as u16;
    let (s, carry) = m.read_u8(t + sub).overflowing_add(v as u8);
    m.write_u8(t + sub, s);
    let p = m.read_u16(t + pos).wrapping_add(whole).wrapping_add(u16::from(carry));
    m.write_u16(t + pos, p);
}

/// Is there little room left in the video queue? Original: `$05E804` (C).
pub fn video_busy(m: &mut impl Memory) -> bool {
    m.spend(82);
    let used = m.read_u16(L::QUEUE_USED);
    let room = m.read_u16(L::QUEUE_SPAN[0]).wrapping_sub(m.read_u16(L::QUEUE_SPAN[1])) >> 2;
    used < room
}

/// Flight of the splinter: every few frames advances and drops an explosion.
/// Original: `$0812BE`.
pub fn shard_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    platforms::move_with_scene(m, t);
    let n = m.read_u16(t + L::STEP_TIMER).wrapping_sub(1);
    m.write_u16(t + L::STEP_TIMER, n);
    if branch(m, n != 0) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(176);
    let p = m.read_u16(t + L::STEP_PERIOD);
    m.write_u16(t + L::STEP_TIMER, p);
    let vx = m.read_u16(t + L::VEL_X);
    advance(m, t, L::X, L::SUB[0], vx);
    let vy = m.read_u16(t + L::VEL_Y);
    advance(m, t, L::Y, L::SUB[1], vy);
    let busy = video_busy(m);
    if branch(m, busy) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(104);
    let c = tasks::spawn(m, L::BLAST, t);
    anim::copy_sprite_pos(m, t, c);
    for f in L::SCALE {
        let v = m.read_u8(t + f);
        m.write_u8(c + f, v);
    }
    let n = m.read_u16(t + L::BLASTS).wrapping_sub(1);
    m.write_u16(t + L::BLASTS, n);
    if !branch(m, n != 0) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// `v` negated if `t` faces left. Original:
/// `Entity_MirrorDeltaByFacing_065D32`.
pub fn mirror_by_facing(m: &mut impl Memory, t: u32, v: u16) -> (u16, bool) {
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    m.spend(16);
    if !branch(m, !left) {
        m.spend(40);
        return (v.wrapping_neg(), true);
    }
    m.spend(36);
    (v, false)
}

/// Creates one child per row of the list (up to `$FFFFFFFF`): the row's state,
/// X offset (mirrored by facing) and Y, orientation bits and addition to the
/// attribute. Returns the last child and the end of the list. Original:
/// `EntityGroup_SpawnLinkedFromTemplateList_065C94`.
pub fn spawn_linked(m: &mut impl Memory, t: u32, list: u32) -> (Option<u32>, u32) {
    let mut a = list;
    let mut last = None;
    loop {
        let state = m.read_u32(a);
        m.spend(20);
        if branch(m, state == L::LIST_END) {
            m.spend(16);
            return (last, a);
        }
        m.spend(230);
        let c = tasks::spawn(m, L::LINKED_CHILD, t);
        anim::copy_sprite_pos(m, t, c);
        m.write_u32(c, state);
        let dx = m.read_u16(a + 4);
        let dx = mirror_by_facing(m, t, dx).0;
        let x = m.read_u16(c + L::X).wrapping_add(dx);
        m.write_u16(c + L::X, x);
        let y = m.read_u16(c + L::Y).wrapping_add(m.read_u16(a + 6));
        m.write_u16(c + L::Y, y);
        let f = m.read_u8(c + L::FACING) ^ m.read_u8(a + 9);
        m.write_u8(c + L::FACING, f);
        let at = m.read_u16(c + L::ATTR).wrapping_add(m.read_u16(a + 0xA));
        m.write_u16(c + L::ATTR, at);
        last = Some(c);
        a += L::LINKED_ROW;
    }
}
