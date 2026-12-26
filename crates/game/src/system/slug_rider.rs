//! Figure that comes out of the Slug (template 318) and marker guided with the
//! stick (template 319).
//!
//! The figure only exists if the Slug is active and with `+$8C` bit 3: it
//! falls, jumps in an arc (or sinks if it lands on ground of type `$40` in
//! scene 0) and, on touching the Slug's box, sets its `+$8C` bit 4 and
//! disappears.
//!
//! Original: `Miniboss2_Attach_045DE4`, `Miniboss2_Ride_045E42`,
//! `Miniboss2_Dead_045E8E`, `Miniboss2_Hop_045EA4`,
//! `Task_KillFlag10060C_045F2C` (`asm/enemies/vehicles/turret_boss2_04580c.s`)
//! and `HomingMarker_0605B6` (with its table `HomingMarker_Targets_060576`).

use super::{anim, collision, heavy_shot, hits, items, motion, platforms, player_death, slug, tasks, turret};
use crate::cycles::{branch, BRA, JMP_ABS, JSR, RTS};
use crate::layout::{slug_rider as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Template 318. Original: `Miniboss2_Attach_045DE4`.
pub fn attach(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let mut r = m.regs();
    r.a[0] = L::SLUG;
    m.set_regs(r);
    let active = m.read_u32(L::SLUG) != L::SLUG_INACTIVE;
    m.spend(36);
    if !branch(m, active) {
        m.spend(JMP_ABS);
        return tasks::finish(m);
    }
    let carries = m.read_u8(L::SLUG + L::SLUG_FLAGS) & L::SLUG_CARRIES != 0;
    m.spend(16);
    if !branch(m, carries) {
        m.spend(JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(152);
    // The graphics search (`$0029A8`) keeps the whole `d1` in `d5`, and its
    // high word is what the fall looks at below the map.
    let mut r = m.regs();
    r.d[5] = r.d[1];
    m.set_regs(r);
    anim::alloc_entry(m, t, L::GFX);
    let f = m.read_u8(t + L::FLAGS_5B);
    m.write_u8(t + L::FLAGS_5B, f | L::FLAG_5B);
    anim::set_attr(m, t, L::ATTR);
    let a = m.read_u16(t + L::ATTR_FIELD);
    m.write_u16(t + L::ATTR_FIELD, (a & L::ATTR_KEEP) | L::PRIORITY);
    anim::start(m, t, L::A_FALL);
    set_handler(m, t, L::RIDE);
    ride(m)
}

/// Falls; on touching ground jumps, except on `$40` ground in scene 0, where it
/// sinks. Original: `Miniboss2_Ride_045E42`.
pub fn ride(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    let landed = collision::fall(m, t);
    if !branch(m, !landed) {
        m.spend(48);
        set_handler(m, t, L::HOP);
        // `d7` = cell of the last tile looked at in the fall; but if it landed
        // while moving, the high nibble of `+$6C` (`motion::set_platform`),
        // which is almost never `$40`.
        let d7 = m.regs().d[7] as u8;
        let other = m.read_u8(L::SCENE) != 0;
        if !branch(m, other) {
            m.spend(16);
            slug::go_if(m, t, d7 & L::CELL_CLASS == L::CELL_SINK, L::SINK);
        }
    }
    m.spend(36);
    anim::step(m, t);
    let gone = items::out_of_view(m, t, None);
    if !branch(m, !gone) {
        m.spend(JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(RTS);
    Flow::Return
}

/// Sinks with its script. Original: `Miniboss2_Dead_045E8E`.
pub fn sink(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    anim::start(m, t, L::A_SINK);
    set_handler(m, t, L::IDLE);
    idle(m)
}

/// Jump in an arc in its facing. Original: `Miniboss2_Hop_045EA4`.
pub fn hop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    anim::start(m, t, L::A_HOP);
    let vx = player_death::set_vx_facing(m, t, L::HOP_VX);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(vx);
    m.set_regs(r);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, L::HOP_VY);
    m.write_u16(t + L::ACC_Y, L::HOP_AY);
    m.write_u16(t + L::ACC_X, 0);
    set_handler(m, t, L::HOP_LOOP);
    hop_loop(m)
}

/// Original: `Miniboss2_Hop_045EA4+$32`.
pub fn hop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let mut r = m.regs();
    r.a[5] = crate::layout::collision::SCRATCH_BASE;
    m.set_regs(r);
    let row = m.regs().d[4] as u16;
    m.spend(JSR + BRA);
    let landed = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    slug::go_if(m, t, landed, L::IDLE);
    tail(m, t)
}

/// On the ground, with the scene. Original: `Miniboss2_Hop_045EA4+$46`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    platforms::move_with_scene(m, t);
    tail(m, t)
}

/// Animates, is removed out of view and checks whether it touches the Slug.
/// Original: `Miniboss2_Hop_045EA4+$4C`.
fn tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(36);
    anim::step(m, t);
    let gone = items::out_of_view(m, t, None);
    if !branch(m, !gone) {
        m.spend(JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(68);
    // Quirk: it sets `a2`/`a0` with the boxes, but `$028C20` reads the point
    // from `a4` and the box from `a3`, which are leftovers of `$028D70`: the
    // start of the sprite queue's key list and the current offset in the record
    // list, which falls in the ROM vectors (or, with nothing drawn, the routine
    // of the last animation command). If that "box" comes out empty, the
    // original hangs in `trap #15` and the port does not.
    let mut r = m.regs();
    r.a[1] = L::SLUG;
    r.a[2] = L::BOXES;
    r.a[0] = L::BOXES + 8;
    m.set_regs(r);
    let touch = hits::overlap_point_quiet(m, t, r.a[4], L::SLUG, r.a[3]);
    slug::go_if(m, t, touch, L::BOARD);
    m.spend(RTS);
    Flow::Return
}

/// Marks the Slug and is removed. Original: `Task_KillFlag10060C_045F2C`.
pub fn board(m: &mut impl Machine) -> Flow {
    m.spend(20 + JMP_ABS);
    let f = m.read_u8(L::SLUG + L::SLUG_FLAGS);
    m.write_u8(L::SLUG + L::SLUG_FLAGS, f | L::SLUG_BOARDED);
    tasks::finish(m)
}

/// Template 319: marker whose speed approaches that of player 1's stick
/// direction. Original: `HomingMarker_0605B6`.
pub fn marker(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::alloc_entry(m, t, L::MARKER_GFX);
    m.write_u32(t + L::MARKER_ANIM_PTR, L::MARKER_ANIM);
    set_handler(m, t, L::MARKER_LOOP);
    marker_loop(m)
}

/// Original: `HomingMarker_0605B6+$18`.
pub fn marker_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88 + 12 + 96);
    let dir = u32::from(m.read_u8(L::STICK) & 0xF) * 4;
    for (k, f) in [L::VEL_X, L::VEL_Y].into_iter().enumerate() {
        let goal = m.read_u16(L::MARKER_TARGETS + dir + k as u32 * 2);
        let d = goal.wrapping_sub(m.read_u16(t + f));
        if !branch(m, d == 0) {
            m.spend(14 + 12);
            // Quirk: with small negative differences the `asr` gives -1, but
            // with positive ones it gives 0 and +1 is forced.
            let mut s = (d as i16 >> 4) as u16;
            if !branch(m, s != 0) {
                m.spend(4);
                s = 1;
            }
            let v = m.read_u16(t + f).wrapping_add(s);
            m.write_u16(t + f, v);
        }
    }
    platforms::move_with_scene(m, t);
    heavy_shot::integrate_frac(m, t);
    let x = m.read_u16(t + L::X).wrapping_add(L::TRAIL_DX);
    let y = m.read_u16(t + L::Y).wrapping_add(L::TRAIL_DY);
    platforms::record(m, t, x, y, L::TRAIL_W);
    turret::draw(m, t);
    Flow::Return
}
