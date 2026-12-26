//! Scenery: signs of the fort scene that stamp their silhouette on the
//! collision map and fixed scenery placed by its spawn record.
//!
//! Original: `asm/props/fortress_04e580.s` (`Prop_SignA_04f70e`,
//! `Prop_SignB_04f76c`, `Prop_Sensor_04f46a`, `FixTile_Set11C2_04fa40`),
//! `FixTile_Set11C1_04fa58` and `Prop_Static_04d6ec`
//! (`asm/enemies/vehicles/turret_car_props_04cbd4.s`), and the decorative
//! objects `ItemProp_Tmpl114_06063a` … `ItemProp_Wait_0606fe` and the obstacle
//! `Obstacle095_*` (`asm/props/late_props_turrets_05e000.s`).

use super::{anim, explosion, fort, items, manual_icons, motion, pickup, platforms, scroll, sound, tasks, turret, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{props as L, task as T};
use crate::mem::{Flow, Machine};

/// Sign `k` (0 = A, 1 = B): sprite, stamped collision and loop. Original:
/// `Prop_SignA_04f70e` / `Prop_SignB_04f76c`.
pub fn sign(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(148);
    anim::alloc_entry(m, t, L::SIGN_GFX[k]);
    anim::start(m, t, L::S_SIGN[k]);
    m.write_u16(t + L::ATTR, 0);
    platforms::move_with_scene(m, t);
    scroll::blit_cells(m, t, L::SIGN_CELLS[k]);
    m.write_u32(t + T::HANDLER, L::SIGN_LOOP[k]);
    sign_loop(m)
}

/// Moves with the scene, animates and is removed out of view. Original:
/// `Prop_SignA_04f70e+$34` / `Prop_SignB_04f76c+$34`.
pub fn sign_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Fixed scenery: placed by its spawn record (`+$3C`), default attributes,
/// still, and one step with collision to settle it. Original:
/// `Prop_Static_04d6ec`.
pub fn fixed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    let rec = m.read_u32(t + L::SPAWN_RECORD);
    fort::place_from_record(m, t, rec);
    m.write_u16(t + L::ATTR, L::FIXED_ATTR);
    manual_icons::stop_motion(m, t);
    // `$027CEE`: the result is ignored.
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    fixed_start(m, t)
}

/// Like [`fixed`] but only placed (keeps its attributes and its movement).
/// Original: `Prop_Static_04d6ec+$20`.
pub fn fixed_placed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let rec = m.read_u32(t + L::SPAWN_RECORD);
    fort::place_from_record(m, t, rec);
    fixed_start(m, t)
}

fn fixed_start(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(64);
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    m.write_u8(t + L::FLIP, 0);
    m.write_u32(t + T::HANDLER, L::FIXED_LOOP);
    fixed_loop(m)
}

/// Moves with the scene, animates and is removed on leaving by the left.
/// Original: `Prop_Static_04d6ec+$42`.
pub fn fixed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let out = fort::off_left(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Sensor: placed by its spawn record, with its margin, and watches. Original:
/// `Prop_Sensor_04f46a`.
pub fn sensor(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    let rec = m.read_u32(t + L::SPAWN_RECORD);
    fort::place_from_record(m, t, rec);
    m.write_u16(t + L::MARGIN, L::SENSOR_MARGIN);
    sensor_watch(m)
}

/// Watches again. Original: `Prop_Sensor_04f46a+$10`.
pub fn sensor_watch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    m.write_u32(t + T::HANDLER, L::SENSOR_LOOP);
    sensor_loop(m)
}

/// With the scene; if the nearest player inside its box has bit 2 of `+$8C`, it
/// triggers. Removed on leaving by the left. Original:
/// `Prop_Sensor_04f46a+$16`.
pub fn sensor_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    platforms::move_with_scene(m, t);
    let p = pickup::player_in_box(m, t, L::SENSOR_BOX);
    branch(m, p.is_none());
    if let Some(p) = p {
        // `$031FC2`.
        m.spend(16 + 32);
        let go = m.read_u8(p + L::PLAYER_STATUS) & L::SENSOR_TRIGGER != 0;
        when(m, t, go, L::SENSOR_TRIP);
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Triggers: its animation, then watches again. Original:
/// `Prop_Sensor_04f46a+$4C`.
pub fn sensor_trip(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_SENSOR_TRIP);
    m.write_u32(t + T::HANDLER, L::SENSOR_TRIP_LOOP);
    sensor_trip_loop(m)
}

/// Original: `Prop_Sensor_04f46a+$5E`.
pub fn sensor_trip_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::SENSOR_WATCH);
    m.spend(16);
    let out = fort::off_left(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Changes the graphic of the fixed high entry `FIX_TILE_ENTRY` to step `k` (0
/// = `$C2`, 1 = `$C1`), without animating. Original: `FixTile_Set11C2_04fa40` /
/// `FixTile_Set11C1_04fa58` (routines called by the sprite scripts).
pub fn fix_tile(m: &mut impl Machine, k: usize) -> Flow {
    m.spend(48);
    video::start_high_entry_anim(m, L::FIX_TILE_ENTRY, L::FIX_TILE_GFX[k], L::FIX_TILE_LEN, L::FIX_TILE_MODE);
    Flow::Return
}

/// Decorative object `k` (templates 114–118): stamps its cells, takes the
/// graphic and sets its sprite. Original: `ItemProp_Tmpl114_06063a` …
/// `ItemProp_Tmpl118_0606c2`.
pub fn item_prop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(126);
    scroll::blit_cells(m, t, L::ITEM_PROP_CELLS[k]);
    anim::alloc_entry(m, t, L::ITEM_PROP_GFX);
    m.write_u32(t + L::SPRITE, L::ITEM_PROP_SPRITES[k]);
    m.write_u32(t + T::HANDLER, L::ITEM_PROP_LOOP);
    Flow::Return
}

/// Follows the scene, draws itself and is removed out of view. Original:
/// `ItemProp_Idle_0606ee`.
pub fn item_prop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    platforms::move_with_scene(m, t);
    turret::draw(m, t);
    item_prop_cull(m)
}

/// Original: `ItemProp_Wait_0606fe__L060706`.
pub fn item_prop_cull(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let mut r = m.regs();
    r.a[0] = L::ITEM_PROP_MARGINS;
    m.set_regs(r);
    let out = items::out_of_view(m, t, Some(L::ITEM_PROP_MARGINS));
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Obstacle of template 95 (`alt` = variant, `+$70`): graphic by the parameter,
/// script, stamped cells, health and attributes. Original:
/// `Obstacle095_SoundTable_060b74` (+$6 and +$10, the graphics table comes
/// before the code).
pub fn obstacle95(m: &mut impl Machine, alt: bool) -> Flow {
    let t = m.task_register();
    m.spend(if alt { 22 } else { 12 } + 24);
    m.write_u8(t + L::OBST95_ALT, u8::from(alt));
    let k = usize::from(m.read_u8(t + L::OBST95_PARAM));
    let known = branch(m, k < 3);
    m.spend(if known { 0 } else { 4 } + 98);
    let gfx = L::OBST95_GFX.get(k).copied().unwrap_or(L::OBST95_GFX[0]);
    anim::alloc_entry(m, t, gfx);
    anim::start(m, t, L::OBST95_SCRIPT);
    let alt = m.read_u8(t + L::OBST95_ALT) != 0;
    let c = if branch(m, !alt) { 20 } else { 30 };
    m.spend(c + 124);
    scroll::blit_cells(m, t, L::OBST95_CELLS[usize::from(alt)]);
    m.write_u16(t + L::HP, L::OBST95_HP);
    anim::set_attr(m, t, L::OBST95_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::OBST95_PRIORITY);
    m.write_u32(t + T::HANDLER, L::OBST95_IDLE);
    Flow::Return
}

/// Follows the scene; on dying (or with an attack that breaks it at once)
/// starts breaking and, if only hit, animates the hit. Original:
/// `Obstacle095_Idle_060bf6`.
pub fn obstacle95_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let dead = fort::dead(m, t);
    if taken(m, dead, 28) {
        obstacle95_wreck(m, t);
    } else {
        m.spend(16);
        // `$02870A` leaves in `d0` the side of the impact.
        let side = fort::hit_side(m, t);
        let mut r = m.regs();
        r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(side.unwrap_or(0));
        m.set_regs(r);
        if taken(m, side.is_some(), 16) {
            let breaks = m.read_u8(t + L::ATTACK_KIND) == L::OBST95_BREAKER;
            if taken(m, breaks, 28) {
                obstacle95_wreck(m, t);
            } else {
                m.spend(36);
                anim::start(m, t, L::OBST95_S_HIT);
            }
        }
    }
    m.spend(26);
    anim::step(m, t);
    item_prop_cull(m)
}

/// Breaking script by the side of the impact. Original:
/// `Obstacle095_Wreck_060c6a`.
fn obstacle95_wreck(m: &mut impl Machine, t: u32) {
    let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(t + L::IMPACT_X));
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(d);
    m.set_regs(r);
    m.spend(24);
    let c = if branch(m, (d as i16) < 0) { 36 } else { 46 };
    m.spend(c + 44);
    anim::start(m, t, L::OBST95_S_WRECK[usize::from((d as i16) < 0)]);
    m.write_u32(t + T::HANDLER, L::OBST95_WRECK_LOOP);
}

/// When the script ends releases its sprites, sounds and becomes an explosion.
/// Original: `Obstacle_FlushMusicJmp77FD6_060c40`.
pub fn obstacle95_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 44) {
        video::release_task_entries(m, t);
        sound::play(m, L::OBST95_SND_WRECK);
        return explosion::start(m, 8);
    }
    m.spend(10);
    item_prop_cull(m)
}

/// On registering the scenery stamps its other cells. Original:
/// `Obstacle095_Register_060c9a`.
pub fn obstacle95_register(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let alt = m.read_u8(t + L::OBST95_ALT) != 0;
    let c = if branch(m, !alt) { 20 } else { 30 };
    m.spend(c + 8);
    scroll::blit_cells(m, t, L::OBST95_REG_CELLS[usize::from(alt)]);
    Flow::Return
}

/// Palettes of the neon sign: animates the two fixed high entries and the
/// task's with variant `k` (0 = off A, 1 = on A, 2 = dark, 3 = on B). Original:
/// `NeonSign_TilesOffA_055148`, `NeonSign_TilesOnA_05518c`,
/// `NeonSign_TilesDark_0551d0`, `NeonSign_TilesOnB_055214`.
pub fn neon_tiles(m: &mut impl crate::mem::Memory, t: u32, k: usize) {
    m.spend(120);
    use crate::layout::neon_tiles as N;
    let (first, len, mode) = N::STEPS[k];
    for (e, f) in N::HIGH_ENTRIES.into_iter().zip(first) {
        video::start_high_entry_anim(m, e, f, len, mode);
    }
    let e = m.read_u16(t + N::ENTRY);
    video::start_entry_anim(m, e, first[2], len, mode);
}
