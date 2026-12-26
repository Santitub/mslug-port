//! Icons that follow an entity: the "POW" above the Slug, the bubble and the
//! "1UP"/"2UP" indicator of the appearing soldier. Placed each frame above
//! their owner, at a fixed height.
//!
//! Original: `PlayerIcon_Pow_031fca`, `PlayerIcon_Bubble_03207c`,
//! `$032112`/`$032142`/`$032180` and their end `$0321BC`
//! (`asm/player/tables_fx_030696.s`).

use super::{anim, items, slug, tasks};
use crate::layout::{icons as L, task as T};
use crate::cycles::{branch, BRA, JSR, RTS};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn start(m: &mut impl Machine, gfx: u16, script: u32, height: u16, run: u32) -> u32 {
    let t = m.task_register();
    m.spend(4 + JSR + 16 + JSR + 12 + 12 + 16 + 16 + 12);
    anim::alloc_entry(m, t, gfx);
    anim::start(m, t, script);
    m.write_u16(t + L::HEIGHT, height);
    m.write_u16(t + L::ATTR, L::HIDDEN);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | L::FLAGS_12_SET);
    m.write_u32(t + T::HANDLER, run);
    t
}

/// Removed on the next frame if `gone`.
fn leave_if(m: &mut impl Memory, t: u32, gone: bool) {
    if !branch(m, !gone) {
        m.spend(16 + 12);
        m.write_u32(t + T::HANDLER, L::GONE);
    }
}

/// Removed if its owner has ended.
fn leave_with_owner(m: &mut impl Memory, t: u32) {
    m.spend(16 + 16);
    let o = m.read_u32(t + T::OWNER);
    let gone = m.read_u8(o + L::OWNER_FLAGS_13) & L::OWNER_DONE != 0;
    leave_if(m, t, gone);
}

/// Placed above the owner, at its height.
fn place(m: &mut impl Machine, t: u32) {
    m.spend(JSR + 4 * 12);
    let (attr, x, y) = slug::owner_pos(m, t);
    m.write_u16(t + L::X, x);
    let h = m.read_u16(t + L::HEIGHT);
    m.write_u16(t + L::Y, y.wrapping_add(h));
    m.write_u16(t + L::ATTR, attr);
}

/// POW setup. Original: `PlayerIcon_Pow_031fca`.
pub fn pow_start(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let alt = m.read_u8(L::SCENE) == L::POW_ALT_SCENE;
    if !branch(m, !alt) {
        m.spend(BRA);
    }
    let script = if alt { L::POW_ALT_SCRIPT } else { L::POW_SCRIPT };
    start(m, L::POW_GFX, script, L::POW_HEIGHT, L::POW_RUN);
    pow_run(m)
}

/// POW: follows the owner; animates if the owner shows it and is in view; when
/// the owner ends, removed on the next frame. Original: `$032010`.
pub fn pow_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    place(m, t);
    let o = m.read_u32(t + T::OWNER);
    m.spend(16 + 20);
    let loaded = m.read_u8(L::SCENE_LOADED) != 0;
    if !branch(m, !loaded) {
        m.spend(16);
        let shown = m.read_u8(o + L::OWNER_FLAGS) & L::OWNER_SHOW != 0;
        if !branch(m, !shown) {
            m.spend(4 + 16 + JSR);
            let out = items::out_of_view_seen(m, t, Some(L::POW_MARGINS));
            if !branch(m, out) {
                m.spend(JSR);
                anim::step(m, t);
            }
        }
    }
    leave_with_owner(m, t);
    m.spend(RTS);
    Flow::Return
}

/// Bubble setup. Original: `PlayerIcon_Bubble_03207c`.
pub fn bubble_start(m: &mut impl Machine) -> Flow {
    m.spend(BRA);
    start(m, L::BUBBLE_GFX, L::BUBBLE_SCRIPT, L::BUBBLE_HEIGHT, L::BUBBLE_RUN);
    bubble_run(m)
}

/// Bubble: follows the owner until its script ends. Original: `$0320AC`.
pub fn bubble_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    place(m, t);
    m.spend(JSR);
    let done = anim::step(m, t);
    leave_if(m, t, done);
    m.spend(RTS);
    Flow::Return
}

/// Removal of the icon. Original: `$0321BC`.
pub fn gone(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// "1UP" / "2UP" indicator: only if the owner is that player's entity.
/// Original: `$032112` (1P) y `$032142` (2P).
pub fn player_start(m: &mut impl Machine, p: usize) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let own = m.read_u32(t + T::OWNER) == L::PLAYER_OWNER[p];
    if !branch(m, own) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(if p == 0 { BRA } else { 0 });
    let (gfx, script, height) = L::PLAYER[p];
    start(m, gfx, script, height, L::PLAYER_RUN);
    player_run(m)
}

/// Follows the soldier until its script ends or the soldier does. Original:
/// `$032180`.
pub fn player_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    place(m, t);
    m.spend(JSR);
    let done = anim::step(m, t);
    leave_if(m, t, done);
    leave_with_owner(m, t);
    m.spend(RTS);
    Flow::Return
}
