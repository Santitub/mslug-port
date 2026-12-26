//! Scene sign: animates its script following the scenery and, at the end,
//! leaves its child task (with the placement data in `+$98`…`+$9F`) and
//! disappears. If it goes out of view earlier, it is removed.
//!
//! Original: `Sign_Tmpl28_060420` (five variants `$20` bytes apart),
//! `Sign_Idle_06052a` and `Offworld_Box2C2314_06053e`
//! (`asm/props/late_props_turrets_05e000.s`).

use super::{anim, items, manual_icons, platforms, tasks};
use crate::cycles::{branch, taken};
use crate::layout::{sign as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Setup of variant `k` (one of `L::KINDS`: script and child's routine).
/// Original: `Sign_Tmpl28_060420` + `k`·`$20`.
pub fn start(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f | 1);
    start_facing(m, k)
}

/// Like [`start`] without forcing the mirroring (the `+6` entries of each
/// variant, after the `ori.b #1,$3A`). Original: `Sign_Tmpl28_060420` +
/// `k`·`$20` + 6.
pub fn start_facing(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 4 { 72 } else { 82 } + 100);
    let (script, child) = L::KINDS[k];
    anim::start(m, t, script);
    m.write_u32(t + L::CHILD, child);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u8(t + L::SCALE[0], 0xFF);
    m.write_u8(t + L::SCALE[1], 0xFF);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, L::RUN);
    run(m)
}

/// Out of view (with the sign's margins)? Original: `Offworld_Box2C2314_06053e`
/// (C = yes).
pub fn off_view(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36 + 36);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    branch(m, !out);
    out
}

/// Loop: when the animation ends creates the child in its place and goes to
/// [`idle`]. Original: `Sign_Tmpl28_060420+$C4`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 142 + 16) {
        let child = m.read_u32(t + L::CHILD);
        let c = tasks::spawn_marked(m, child);
        anim::copy_sprite_pos(m, t, c);
        for f in L::PLACEMENT {
            let v = m.read_u32(t + f);
            m.write_u32(c + f, v);
        }
        let mut r = m.regs();
        r.a[0] = c;
        m.set_regs(r);
        set_handler(m, t, L::IDLE);
        return Flow::Return;
    }
    m.spend(16);
    let out = off_view(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// One more frame of animation, and removed. Original: `Sign_Idle_06052a`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    tasks::finish(m)
}
