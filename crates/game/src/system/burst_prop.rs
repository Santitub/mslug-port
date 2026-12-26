//! Scene objects that burst when hit (templates 168–170): with a hit box and a
//! shadow, they repeat a script while following the scene and, when hit from
//! either side, turn into an explosion that is removed at the end. Variants 169
//! and 170 fall to the ground first.
//!
//! Original: `Proj_Tmpl168_08b9a2` … `Proj_Tmpl_InitHitbox_08bb5e` in
//! `asm/enemies/bosses/scene5_airship_088a64.s` and
//! `asm/mission/cutscene_anim_08ba0c.s` (the decompilation's `Proj_*` names are
//! misleading: they are not projectiles).

use super::{anim, collision, fort, platforms, rng, tasks};
use crate::cycles::branch;
use crate::layout::{burst_prop as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Graphic, hit box and shadow (`ground_fx`) at its position. Original:
/// `Proj_Tmpl_InitHitbox_08bb5e`.
fn init(m: &mut impl Machine, t: u32) {
    m.spend(120);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u32(t + L::HITBOX, L::HITBOX_DATA);
}

fn shadow(m: &mut impl Machine, t: u32) {
    let s = tasks::spawn(m, L::SHADOW, t);
    anim::copy_sprite_pos(m, t, s);
}

/// Like [`init`], but falls to the ground before setting the shadow. Original:
/// `Proj_Tmpl_InitHitboxProbe_08bb34` (with `$08BB2A`).
fn init_probe(m: &mut impl Machine, t: u32) {
    // `init` counts 120; here there is one more `jsr` and the wait to touch
    // ground.
    m.spend(16 + 16);
    init(m, t);
    loop {
        m.spend(16);
        let down = collision::fall(m, t);
        if !branch(m, !down) {
            break;
        }
    }
    shadow(m, t);
}

/// Template 168. Original: `Proj_Tmpl168_08b9a2`.
pub fn t168(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(26);
    init(m, t);
    shadow(m, t);
    idle(m)
}

/// Template 169. Original: `Proj_Tmpl169_08b9aa`.
pub fn t169(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(26);
    init_probe(m, t);
    bounce(m)
}

/// Template 170. Original: `Proj_Tmpl170_08b9b2`.
pub fn t170(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(26);
    init_probe(m, t);
    turned(m)
}

/// End of the loops: follows the scene, goes back to `again` when the script
/// ends and, if hit, goes to the explosion of that side.
fn run(m: &mut impl Machine, again: u32) -> Flow {
    let t = m.task_register();
    m.spend(32 + 68);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        set_handler(m, t, again);
    }
    let side = fort::hit_side(m, t).unwrap_or(0);
    tasks::goto_by_table(m, t, L::HIT_TABLE, side, None);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(side * 4);
    r.a[0] = L::HIT_TABLE;
    r.a[1] = m.read_u32(L::HIT_TABLE + u32::from(side) * 4);
    m.set_regs(r);
    Flow::Return
}

/// Double script (the original starts two in a row; the second one counts).
/// Original: `Proj_Bounce_08b9ba`.
pub fn bounce(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    m.write_u16(t + L::VEL_X, 0);
    anim::start(m, t, L::A_BOUNCE[0]);
    anim::start(m, t, L::A_BOUNCE[1]);
    set_handler(m, t, L::BOUNCE_LOOP);
    bounce_loop(m)
}

/// Original: `Proj_Bounce_08b9ba+$24`.
pub fn bounce_loop(m: &mut impl Machine) -> Flow {
    run(m, L::BOUNCE)
}

/// Original: `Proj_Bounce_V1_08ba0c`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::VEL_X, 0);
    anim::start(m, t, L::A_IDLE);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `Proj_Bounce_V1_08ba0c+$18`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    run(m, L::IDLE)
}

/// Facing left; when the script ends goes on like 168. Original:
/// `Proj_Bounce_V2_08ba52`.
pub fn turned(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f | 1);
    m.write_u16(t + L::VEL_X, 0);
    anim::start(m, t, L::A_TURNED);
    set_handler(m, t, L::TURNED_LOOP);
    turned_loop(m)
}

/// Original: `Proj_Bounce_V2_08ba52+$1E`.
pub fn turned_loop(m: &mut impl Machine) -> Flow {
    run(m, L::IDLE)
}

/// Hit: picks a random entry of `table` (all lead to the explosion), sets it as
/// the state and jumps to it. Original: `Proj_Burst_RandDispatch_08babe` /
/// `Proj_Burst_RandDispatch2_08bada`.
pub fn struck(m: &mut impl Machine, table: u32) -> Flow {
    let t = m.task_register();
    m.spend(68);
    let (r, _) = rng::next(m);
    let k = r & 3;
    tasks::goto_by_table(m, t, table, k, None);
    let h = m.read_u32(table + u32::from(k) * 4);
    let mut regs = m.regs();
    regs.d[0] = (regs.d[0] & 0xFFFF_0000) | u32::from(k * 4);
    regs.a[0] = table;
    regs.a[1] = h;
    m.set_regs(regs);
    Flow::Goto(h)
}

/// Explosion: one script, then removed. Original: `Proj_Burst_08baf6`.
pub fn burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::BURST_GFX);
    anim::start(m, t, L::A_BURST);
    set_handler(m, t, L::BURST_LOOP);
    burst_loop(m)
}

/// Original: `Proj_Burst_08baf6+$1C`.
pub fn burst_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        set_handler(m, t, L::GONE);
    }
    Flow::Return
}
