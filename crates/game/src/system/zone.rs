//! Areas where soldiers do not surrender: a task sets a rectangle in world
//! coordinates (Y upwards) and, while its right edge is not left of the camera,
//! publishes it every frame in the ring of areas (looked up by
//! `soldier::in_zone`). Original: `asm/enemies/critters_rings_08e4e6.s`
//! (`Zone_Tmpl152_08f18c`, `ZoneRing_Push_08f1ec`,
//! `ZoneRing_PushOffset_08f234`).

use super::score;
use crate::cycles::{branch, taken};
use crate::layout::{task as T, zone as L};
use crate::mem::{Flow, Machine, Memory};

/// Adds rectangle {x0, y0, x1, y1} at the ring's write position; only advances
/// if there are fewer than `MAX` (otherwise, the next one overwrites it).
/// Original: common end of `ZoneRing_Push_08f1ec` /
/// `ZoneRing_PushOffset_08f234`.
pub fn push(m: &mut impl Memory, rect: [u16; 4]) {
    let w = m.read_u16(L::RING + L::WRITE);
    let e = L::RING + L::ENTRIES + u32::from(w);
    for (k, v) in rect.into_iter().enumerate() {
        m.write_u16(e + 2 * k as u32, v);
    }
    let n = m.read_u16(L::RING + L::COUNT);
    if taken(m, n < L::MAX, 24) {
        let w = w + L::ENTRY_LEN;
        taken(m, w >= L::SIZE, 4);
        m.spend(24);
        m.write_u16(L::RING + L::WRITE, if w < L::SIZE { w } else { 0 });
        m.write_u16(L::RING + L::COUNT, n + 1);
    }
    m.spend(16);
}

/// Position of `t` in the world (camera added, Y inverted from `WORLD_Y`).
fn world_pos(m: &mut impl Memory, t: u32) -> (u16, u16) {
    let x = m.read_u16(t + L::X).wrapping_add(m.read_u16(L::CAMERA_X));
    let y = L::WORLD_Y.wrapping_sub(m.read_u16(t + L::Y)).wrapping_add(m.read_u16(L::CAMERA_Y));
    (x, y)
}

/// Publishes area {pos + rect.x0, pos + rect.y0, pos + rect.x1, pos + rect.y1}
/// relative to `t` (`rect` = {x0, x1, y0, y1}). Original:
/// `ZoneRing_PushOffset_08f234` (rectangle in `a0`).
pub fn push_offset(m: &mut impl Memory, t: u32, rect: u32) {
    m.spend(232);
    let (x, y) = world_pos(m, t);
    let r = |m: &mut dyn FnMut(u32) -> u16, k: u32| m(rect + 2 * k);
    let mut rd = |a: u32| m.read_u16(a);
    let (x0, x1, y0, y1) = (r(&mut rd, 0), r(&mut rd, 1), r(&mut rd, 2), r(&mut rd, 3));
    push(m, [x.wrapping_add(x0), y.wrapping_add(y0), x.wrapping_add(x1), y.wrapping_add(y1)]);
}

/// Converts its position to the world and sets the rectangle of `W`×16 by
/// `H`×16 (parameters `+$98` / `+$99`). Original: `Zone_Tmpl152_08f18c`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(212);
    let (x, y) = world_pos(m, t);
    m.write_u16(t + L::X, x);
    let w = u16::from(m.read_u8(t + L::W)) << 4;
    m.write_u16(t + L::X1, x.wrapping_add(w));
    m.write_u16(t + L::Y, y);
    let h = u16::from(m.read_u8(t + L::H)) << 4;
    m.write_u16(t + L::Y1, y.wrapping_add(h));
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// Publishes the area while its right edge is not left of the camera; then
/// removed. Original: `Zone_Tmpl152_08f18c+$44`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let x1 = m.read_u16(t + L::X1);
    let gone = x1 < m.read_u16(L::CAMERA_X);
    if !branch(m, !gone) {
        return score::free(m);
    }
    m.spend(144);
    let rect = [m.read_u16(t + L::X), m.read_u16(t + L::Y), x1, m.read_u16(t + L::Y1)];
    push(m, rect);
    Flow::Return
}
