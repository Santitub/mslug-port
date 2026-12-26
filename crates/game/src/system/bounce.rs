//! Piece thrown towards its parent's facing: falls bouncing with a blinking
//! palette, rests on the ground and explodes (or goes out if hit). Created by
//! the mortar and the squad transport. Original:
//! `asm/enemies/projectiles_grenade_mortar_055b96.s`
//! (`Bounce_SpawnFromParent_056066` … `Bounce_Explode_056204`).

use super::{anim, collision, fort, hits, human_death, items, slug, sound, tasks, video};
use crate::cycles::branch;
use crate::layout::{bounce as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn set_attr_bits(m: &mut impl Memory, t: u32, attr: u16) {
    anim::set_attr(m, t, attr);
    let a = (m.read_u16(t + L::ATTR) & L::ATTR_MASK) | L::ATTR_SET;
    m.write_u16(t + L::ATTR, a);
}

/// Creates a piece (child of the fixed task `SPAWN_PARENT`) at `t`'s position
/// and mirroring. Returns the task. Original: `Bounce_SpawnFromParent_056066`.
pub fn spawn_from(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(154);
    let c = tasks::spawn(m, L::TASK, L::SPAWN_PARENT);
    let x = m.read_u16(t + L::X);
    m.write_u16(c + L::X, x);
    let y = m.read_u16(t + L::Y);
    m.write_u16(c + L::Y, y);
    let f = m.read_u8(t + L::FLIP);
    m.write_u8(c + L::FLIP, f);
    c
}

/// Setup: leaves in its facing and falls. Original: `Bounce_Task_05608e`.
pub fn task(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(216 + 92);
    let f = m.read_u8(t + L::FLAGS_5B) | 0x04;
    m.write_u8(t + L::FLAGS_5B, f);
    let f = m.read_u8(t + L::FLAGS_6B) | 0x10;
    m.write_u8(t + L::FLAGS_6B, f);
    set_attr_bits(m, t, L::ATTR_FLY);
    anim::start(m, t, L::SCRIPT_FLY);
    video::release_task_entries(m, t);
    for e in L::ENTRIES {
        anim::alloc_entry(m, t, e);
    }
    let y = m.read_u16(t + L::Y).wrapping_add(L::START_DY);
    m.write_u16(t + L::Y, y);
    let (mut dx, mut vx) = (L::START_DX, L::START_VX);
    let right = m.read_u8(t + L::FLIP) & 1 != 0;
    if !branch(m, right) {
        m.spend(8);
        dx = dx.wrapping_neg();
        vx = vx.wrapping_neg();
    }
    let x = m.read_u16(t + L::X).wrapping_add(dx);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::ACCEL_Y, 0);
    m.write_u16(t + L::ACCEL_X, 0);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::FLY);
    fly(m)
}

/// Falls; rests on touching ground. Original: `Bounce_Task_05608e+$7E`.
pub fn fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 16);
    let down = collision::fall(m, t);
    if !branch(m, !down) {
        m.spend(28);
        set_handler(m, t, L::REST);
    }
    anim::step(m, t);
    common(m, t)
}

/// Hit = goes out; palette blinks; ends out of view; otherwise stores its
/// position in the ring. Original: `Bounce_Task_05608e+$94`.
fn common(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16 + 32 + 36);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(28);
        set_handler(m, t, L::FIZZLE);
    }
    let b = m.read_u8(t + L::BLINK).wrapping_sub(1);
    m.write_u8(t + L::BLINK, b);
    if !branch(m, b & 3 != 0) {
        m.spend(66);
        let a = m.read_u16(t + L::PALETTE_A);
        let b = m.read_u16(t + L::PALETTE_B);
        m.write_u16(t + L::PALETTE_A, b);
        m.write_u16(t + L::PALETTE_B, a);
        m.write_u16(t + L::PALETTE, b);
    }
    let gone = items::out_of_view_seen(m, t, Some(L::VIEW));
    if !branch(m, !gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    human_death::ring_push(m, t);
    Flow::Return
}

/// Rest. Original: `Bounce_Rest_05617a`.
pub fn rest(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    anim::start(m, t, L::SCRIPT_REST);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::REST_RUN);
    rest_run(m)
}

/// Original: `Bounce_Rest_05617a+$1A`.
pub fn rest_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 10);
    collision::fall(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        set_handler(m, t, L::REST2);
    }
    common(m, t)
}

/// Second rest. Original: `Bounce_Rest2_0561ae`.
pub fn rest2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::SCRIPT_REST2);
    set_handler(m, t, L::REST2_RUN);
    rest2_run(m)
}

/// Original: `Bounce_Rest2_0561ae+$12`.
pub fn rest2_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 10);
    collision::fall(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        set_handler(m, t, L::FIZZLE);
    }
    common(m, t)
}

/// Goes out and explodes. Original: `Bounce_Fizzle_0561da`.
pub fn fizzle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::SCRIPT_FIZZLE);
    set_handler(m, t, L::FIZZLE_RUN);
    fizzle_run(m)
}

/// Original: `Bounce_Fizzle_0561da+$12`.
pub fn fizzle_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    collision::fall(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        set_handler(m, t, L::BLAST);
    }
    Flow::Return
}

/// Blast with its attack list. Original: `Bounce_Explode_056204`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(240);
    sound::play(m, L::BLAST_SOUND);
    m.write_u32(t + L::ATTACKS, L::BLAST_ATTACKS);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    video::release_task_entries(m, t);
    set_attr_bits(m, t, L::ATTR_BLAST);
    anim::alloc_entry(m, t, L::BLAST_ENTRY);
    anim::start(m, t, L::SCRIPT_BLAST);
    set_handler(m, t, L::BLAST_RUN);
    explode_run(m)
}

/// When the animation ends, finishes with its children. Original:
/// `Bounce_Explode_056204+$58`.
pub fn explode_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    collision::fall(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(24);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}
