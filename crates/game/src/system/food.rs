//! Food (points items dropped by prisoners and crates): 20 variants that differ
//! only in animation script, graphic and prize type. Falls, stays for a while,
//! blinks and disappears; gives points when a player touches it.
//!
//! Original: `Item_Tmpl294_Food_09aec4` (all 20 entries),
//! `Item_Food_Wait_09b0a8`, `Item_Food_Blink_09b0d8`,
//! `Item_Food_BlinkLoop_09b0de`, `Item_LifetimeFromParam_09bb3c`,
//! `Item_Free_09b474`, the variants that ripen
//! (`Item_Food_BlinkLoop_09b0de+$40`) and rot (`+$EC`) and
//! `Item_Food_Rot_09b24e`.

use super::{anim, platforms, tasks};
use super::tasks::when;
use crate::cycles::taken;
use crate::layout::{food as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Life of an item: parameter `+$99` in units of 16 frames (0 = nearly
/// endless). Original: `Item_LifetimeFromParam_09bb3c`.
pub fn lifetime(m: &mut impl Memory, t: u32) -> u16 {
    let n = u16::from(m.read_u8(t + L::LIFE_PARAM)) << 4;
    m.spend(50 + 16);
    if taken(m, n == 0, 4) { L::FOREVER } else { n }
}

/// Setup of variant `k`. Original: entry `k` of `Item_Tmpl294_Food_09aec4`.
pub fn start(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(58 + 16 + 136);
    let (kind, script, gfx) = L::VARIANTS[k];
    m.write_u8(t + L::KIND, kind);
    anim::start(m, t, script);
    m.spend(if gfx == L::ROTTING_GFX { 4 } else { 14 });
    flip(m, t);
    anim::alloc_entry(m, t, gfx);
    m.write_u8(t + T::TIMER_B, L::START_DELAY);
    show(m, t);
    let life = lifetime(m, t);
    m.write_u16(t + L::TIMER, life);
    m.write_u32(t + T::HANDLER, L::WAIT);
    wait(m)
}

/// Food drawing attributes (without bits 2–4 of `+$38`).
fn show(m: &mut impl Memory, t: u32) {
    anim::set_attr(m, t, L::ATTR);
    let a = m.read_u16(t + L::ATTR_WORD);
    m.write_u16(t + L::ATTR_WORD, a & L::ATTR_MASK);
}

/// Removed if a player picks it up; then the common end of the items. Original:
/// `Item_Food_PickupCheck_09b0c6`.
fn pickup_or_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = super::pickup::food(m, t);
    when(m, t, go, L::FREE);
    m.spend(10);
    super::items::ground_tail(m)
}

/// While it lasts: physics and animation; then blinks. Original:
/// `Item_Food_Wait_09b0a8`.
pub fn wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    platforms::item_physics(m, t);
    anim::step(m, t);
    let left = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, left);
    let go = left as i16 <= 0;
    when(m, t, go, L::BLINK);
    pickup_or_tail(m)
}

/// Original: `Item_Food_Blink_09b0d8`.
pub fn blink(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    m.write_u8(t + L::TIMER, L::BLINK_FRAMES);
    blink_start(m)
}

/// Original: `Item_Food_BlinkLoop_09b0de`.
pub fn blink_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    show(m, t);
    m.write_u32(t + T::HANDLER, L::BLINK_RUN);
    blink_run(m)
}

/// Animates only on odd frames (blinking) and disappears at the end. Original:
/// `$09B0FA`.
pub fn blink_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::item_physics(m, t);
    let n = m.read_u8(t + L::TIMER);
    if taken(m, n & 1 != 0, 16) {
        anim::step(m, t);
    }
    m.write_u8(t + L::TIMER, n.wrapping_sub(1));
    let go = n == 0;
    when(m, t, go, L::FREE);
    m.spend(10);
    pickup_or_tail(m)
}

/// Prize of type 0, mirrored like the other variants.
fn variant_init(m: &mut impl Memory, t: u32) {
    m.spend(28);
    m.write_u8(t + L::KIND, 0);
    flip(m, t);
}

/// Mirrors the item, unless it forbids it (`+$9A` = $FF).
fn flip(m: &mut impl Memory, t: u32) {
    let go = m.read_u8(t + L::NO_FLIP) != 0xFF;
    if taken(m, go, 16) {
        let f = m.read_u8(t + L::FLIP);
        m.write_u8(t + L::FLIP, f ^ 1);
    }
}

/// Food that ripens: lasts for parameter `+$99` in units of 2 frames (0 =
/// nearly endless). Original: `Item_Food_BlinkLoop_09b0de+$40`.
pub fn growing(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    variant_init(m, t);
    let n = u16::from(m.read_u8(t + L::LIFE_PARAM)) << 1;
    m.spend(32 + 160);
    let life = if taken(m, n == 0, 4) { L::FOREVER } else { n };
    m.write_u16(t + L::TIMER, life);
    m.write_u16(t + L::COUNTER, 0);
    anim::alloc_entry(m, t, L::GROWING_GFX);
    show(m, t);
    anim::start(m, t, L::S_GROWING);
    m.write_u32(t + T::HANDLER, L::GROWING_LOOP);
    growing_loop(m)
}

/// When the script ends it is ripe and starts blinking (blink counter in the
/// high byte of `TIMER`, which the same frame counts down as a word, like the
/// original). Once its life runs out, resting script and a nearly endless life.
/// Original: `Item_Food_BlinkLoop_09b0de+$A2`.
pub fn growing_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    platforms::item_physics(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 76) {
        anim::start(m, t, L::S_GROWN);
        m.write_u8(t + L::TIMER, L::GROWN_BLINK);
        m.write_u32(t + T::HANDLER, L::BLINK_START);
    }
    let left = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, left);
    if taken(m, left as i16 <= 0, 48) {
        anim::start(m, t, L::S_GROWING_IDLE);
        m.write_u16(t + L::TIMER, L::FOREVER);
    }
    m.spend(10);
    pickup_or_tail(m)
}

/// Food that rots: lasts its life minus `ROT_MARGIN` (minimum 0). Original:
/// `Item_Food_BlinkLoop_09b0de+$EC`.
pub fn rotting(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    variant_init(m, t);
    let life = lifetime(m, t) as i16;
    m.spend(24 + 168);
    taken(m, life <= L::ROT_MARGIN as i16, 4);
    let life = life.max(L::ROT_MARGIN as i16) as u16;
    m.write_u16(t + L::TIMER, life - L::ROT_MARGIN);
    m.write_u16(t + L::COUNTER, 0);
    anim::alloc_entry(m, t, L::ROTTING_GFX);
    show(m, t);
    anim::start(m, t, L::S_ROTTING);
    m.write_u32(t + T::HANDLER, L::ROTTING_LOOP);
    rotting_loop(m)
}

/// Original: `Item_Food_BlinkLoop_09b0de+$14E`.
pub fn rotting_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    platforms::item_physics(m, t);
    anim::step(m, t);
    let left = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, left);
    let go = left as i16 <= 0;
    when(m, t, go, L::ROT);
    m.spend(10);
    pickup_or_tail(m)
}

/// Rotten: its script and, at the end, disappears. Original:
/// `Item_Food_Rot_09b24e`.
pub fn rot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    anim::start(m, t, L::S_ROT);
    show(m, t);
    m.write_u32(t + T::HANDLER, L::ROT_LOOP);
    rot_loop(m)
}

/// Original: `Item_Food_Rot_09b24e+$28`.
pub fn rot_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::item_physics(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FREE);
    m.spend(10);
    pickup_or_tail(m)
}

/// Original: `Item_Free_09b474`.
pub fn free(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn lifetime_zero_is_forever() {
        let mut m = TestMachine::default();
        assert_eq!(lifetime(&mut m, 0x10_0A80), L::FOREVER);
        m.write_u8(0x10_0A80 + L::LIFE_PARAM, 3);
        assert_eq!(lifetime(&mut m, 0x10_0A80), 0x30);
    }
}
