//! Enemy boat: drifts with the scene; its deck is a platform (except in variant
//! 1) and pushes the players. Blinks when hit and, out of health, explodes: a
//! blast that damages for a few frames, debris and, now and then, a piece that
//! is thrown off dropping explosions. Original: `asm/props/fortress_04e580.s`
//! (`Prop_Boat_04f7ca`, `Prop_BoatBlast_04f954`, `Prop_BoatDebris_04f992`).

use super::{anim, collision, contact, fort, hits, items, manual_icons, motion, platforms, rng, slug, soldier, sound, spawner, tasks};
use crate::cycles::{branch, taken};
use crate::layout::{boat as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn spawn_here(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    let c = tasks::spawn(m, h, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Original: `Prop_Boat_04f7ca`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(160 + 108);
    for g in L::GFX {
        anim::alloc_entry(m, t, g);
    }
    let hp = soldier::by_difficulty(m, t, L::HP_TABLE);
    m.write_u16(t + L::HP, hp);
    anim::start(m, t, L::SCRIPT);
    let shape = if m.read_u8(t + L::VARIANT) == 1 { L::SHAPE_B } else { L::SHAPE_A };
    let cost = if branch(m, shape == L::SHAPE_A) { 36 } else { 46 };
    m.spend(cost);
    m.write_u32(t + L::SHAPE, shape);
    manual_icons::stop_motion(m, t);
    collision::snap_to_ground(m, t);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    m.write_u32(t + L::HITBOX, L::HITBOX_BODY);
    let p = m.read_u16(t + L::PAL_NORMAL);
    m.write_u16(t + L::PAL, p);
    set_handler(m, t, L::RUN);
    run(m)
}

/// Moves with the scene; past `FAR_X` sets `+$45`. Except for variant 1, pushes
/// the players and publishes the deck as a platform. Palette alternates every 8
/// frames (the hit one when hit, with sound). Out of health, explodes; out of
/// view, removed. Original: `Prop_Boat_04f7ca+$82`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = (m.read_u16(t + L::X).wrapping_sub(L::FAR_X) as i16) >= 0;
    if taken(m, go, 12) {
        m.write_u8(t + L::FAR, L::FAR_MARK);
    }
    m.spend(20);
    let go = m.read_u8(t + L::VARIANT) != 1;
    if taken(m, go, 76) {
        contact::touch_players(m, t);
        let x = m.read_u16(t + L::X).wrapping_sub(L::DECK_DX);
        let y = m.read_u16(t + L::Y).wrapping_add(L::DECK_DY);
        platforms::record(m, t, x, y, L::DECK_W);
    }
    anim::step(m, t);
    let pal = if m.read_u8(L::FRAME_COUNTER) & L::BLINK_BIT != 0 { L::PAL_BLINK } else { L::PAL_NORMAL };
    m.spend(48 + 28);
    taken(m, pal == L::PAL_BLINK, 12);
    let p = m.read_u16(t + pal);
    m.write_u16(t + L::PAL, p);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 56) {
        let p = m.read_u16(t + L::PAL_HIT);
        m.write_u16(t + L::PAL, p);
        let f = m.read_u8(t + L::FLAGS2);
        m.write_u8(t + L::FLAGS2, f & !L::HIT);
        sound::play(m, L::SND_HIT);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    if taken(m, go, 200) {
        sound::play(m, L::SND_BLOW);
        spawn_here(m, t, L::BLAST);
        for d in L::DEBRIS {
            spawner::install(m, t, d);
        }
        let (v, _) = rng::next(m);
        if taken(m, v as u8 & L::WRECK_CHANCE == 0, 58) {
            spawn_here(m, t, L::WRECK);
        }
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(40);
    let out = items::out_of_view(m, t, Some(L::VIEW_BOX));
    if !branch(m, !out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Blast of the explosion: damages with its list for `BLAST_FRAMES` frames.
/// Original: `Prop_BoatBlast_04f954`.
pub fn blast(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::TIMER, L::BLAST_FRAMES);
    set_handler(m, t, L::BLAST_LOOP);
    blast_loop(m)
}

/// Original: `Prop_BoatBlast_04f954+$0C`.
pub fn blast_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    platforms::move_with_scene(m, t);
    m.write_u32(t + L::ATTACKS, L::BLAST_ATTACKS);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    let d1 = m.regs().d[1] as u8;
    hits::run_attack_list_d1(m, t, d1);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if !branch(m, (n as i16) >= 0) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Thrown piece: random X speed (sign from its bit 0) and random gravity; one
/// level in front. Original: `Prop_BoatDebris_04f992` (computes and discards a
/// speed `& $7FF + $1000`).
pub fn wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140 + 88);
    anim::alloc_entry(m, t, L::WRECK_GFX);
    anim::start(m, t, L::S_WRECK);
    m.write_u8(t + L::FACING, 0);
    manual_icons::stop_motion(m, t);
    let (r, _) = rng::next(m);
    let v = r & 0xFF;
    taken(m, v & 1 == 0, 4);
    m.write_u16(t + L::VEL_X, if v & 1 != 0 { v } else { v.wrapping_neg() });
    m.write_u16(t + L::GRAVITY, (r & 0x7F) + 0x7F);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a.wrapping_sub(L::WRECK_PLANE));
    set_handler(m, t, L::WRECK_LOOP);
    wreck_loop(m)
}

/// Flies (with the probe left by `d3`/`d4`); every 8 frames drops an explosion
/// and moves one level up. Original: `Prop_BoatDebris_04f992+$60`.
pub fn wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
    let go = m.read_u8(L::FRAME_COUNTER) & 7 == 0;
    if taken(m, go, 64) {
        spawn_here(m, t, L::EXPLOSION);
        let a = m.read_u16(t + L::ATTR);
        m.write_u16(t + L::ATTR, a.wrapping_sub(1));
    }
    m.spend(40);
    let out = items::out_of_view(m, t, Some(L::VIEW_BOX));
    if !branch(m, !out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}
