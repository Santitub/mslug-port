//! Tower in phases that hangs from another entity: takes hits, breaks in two
//! phases (drawing its broken version on the background) and goes when its
//! parent disappears. Also the task that activates the scripted pad for one
//! frame, the column of smoke that rises and bursts in sparks, and the loose
//! sparks. Original: `Wreck_FlagSet_08ae0c` … `Wreck_Spark_08b1f2`
//! (`$08AE0C`–`$08B256`).

use super::{anim, explosion, fort, hits, items, layer, manual_icons, motion, platforms, score};
use super::{slug, sound, spawner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{task as T, tower_port as L};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn at_regs(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

fn move_probe(m: &mut impl Machine, t: u32) {
    let at = at_regs(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

/// Activates the scripted pad and releases it on the next frame. Original:
/// `Wreck_FlagSet_08ae0c`.
pub fn flag_set(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(144);
    m.write_u32(t + L::ATTACKS_B, L::FLAG_ATTACKS);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    m.write_u8(L::SCRIPTED_PAD, 1);
    set_handler(m, t, L::FLAG_CLEAR);
    Flow::Return
}

/// Original: `Wreck_FlagClear_08ae38`.
pub fn flag_clear(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    m.write_u8(L::SCRIPTED_PAD, 0);
    m.write_u32(t + L::ATTACKS_B, L::NONE);
    slug::clear_flags13(m, t);
    tasks::finish(m)
}

/// Waits to come on screen. Original: `TowerPort_Init_08ae56`.
pub fn wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let near = (m.read_u16(t + L::X) as i16) < L::ACTIVE_X;
    if branch(m, near) {
        return active(m);
    }
    m.spend(32);
    platforms::move_with_scene(m, t);
    Flow::Return
}

/// First phase. Original: `TowerPort_Active_08ae68`.
pub fn active(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    m.write_u16(t + L::ARMOR, L::ARMOR_V);
    m.write_u32(t + L::ATTACKS, L::ATTACK_LIST);
    anim::start(m, t, L::ANIM_ACTIVE);
    let side = m.read_u8(t + L::SIDE) != 0;
    if taken(m, side, 120) {
        for g in L::GFX_SIDE {
            anim::alloc_entry(m, t, g);
        }
        anim::start(m, t, L::ANIM_SIDE);
        m.write_u16(t + L::ATTR, L::ATTR_SIDE);
        manual_icons::stop_motion(m, t);
        move_probe(m, t);
    }
    m.spend(28);
    set_handler(m, t, L::ACTIVE_LOOP);
    active_loop(m)
}

/// Palette by the parent (`+$87` = `$FF` changes that of the side face).
/// Returns whether the parent is gone.
fn follow_parent(m: &mut impl Memory, t: u32, side_only: bool) -> bool {
    let p = owner(m, t);
    m.spend(32);
    let gone = m.read_u8(p + L::PARENT_STATE) == L::GONE;
    if branch(m, gone) {
        m.spend(8);
        return true;
    }
    let v = m.read_u16(t + L::PALETTES.1);
    m.write_u16(t + L::PALETTE, v);
    m.spend(36);
    if side_only {
        let front = m.read_u8(t + L::SIDE) == 0;
        if branch(m, front) {
            return false;
        }
        m.spend(16);
    }
    let hurt = m.read_u8(p + L::PARENT_FLAG) == L::GONE;
    if taken(m, hurt, 20) {
        let v = m.read_u16(t + L::PALETTES.0);
        m.write_u16(t + L::PALETTE, v);
    }
    false
}

fn hits_and_dead(m: &mut impl Machine, t: u32) -> bool {
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        let f = m.read_u8(t + L::FLAGS_13);
        m.write_u8(t + L::FLAGS_13, f & !L::HIT);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    branch(m, !dead);
    m.spend(if dead { 0 } else { 16 });
    dead
}

/// Original: `TowerPort_Active_08ae68` (`$08AEC6`).
pub fn active_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if follow_parent(m, t, true) {
        return tasks::finish(m);
    }
    if !hits_and_dead(m, t) {
        return Flow::Return;
    }
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !1);
    sound::play(m, L::SND_BREAK);
    let c = m.read_u32(t + L::BLIT[0]);
    m.spend(68);
    layer::blit(m, c);
    m.spend(56);
    spawner::install(m, t, L::BREAK_DESC);
    let last = m.read_u32(t + L::BLIT[1]) == L::NONE;
    if taken(m, last, 8) {
        return tasks::finish(m);
    }
    m.spend(28 + 16);
    set_handler(m, t, L::STAGE2);
    Flow::Return
}

/// Second phase. Original: `TowerPort_Stage2_08af68`.
pub fn stage2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    m.write_u16(t + L::ARMOR, L::ARMOR_V);
    let side = m.read_u8(t + L::SIDE) != 0;
    if taken(m, side, 36) {
        anim::start(m, t, L::ANIM_STAGE2);
    }
    m.spend(28);
    set_handler(m, t, L::STAGE2_LOOP);
    stage2_loop(m)
}

/// Original: `TowerPort_Stage2_08af68` (`$08AF8A`).
pub fn stage2_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if follow_parent(m, t, true) {
        return tasks::finish(m);
    }
    if !hits_and_dead(m, t) {
        return Flow::Return;
    }
    score::award_attacker(m, t, L::POINTS);
    sound::play(m, L::SND_BREAK);
    let c = m.read_u32(t + L::BLIT[1]);
    m.spend(72);
    layer::blit(m, c);
    m.spend(52);
    spawner::install(m, t, L::BREAK_DESC);
    let front = m.read_u8(t + L::SIDE) == 0;
    if branch(m, front) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(80);
    anim::start(m, t, L::ANIM_IDLE);
    set_handler(m, t, L::IDLE);
    Flow::Return
}

/// Broken: follows the parent until it goes. Original: `TowerPort_Idle_08b03c`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `TowerPort_Idle_08b03c` (`$08B042`).
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if follow_parent(m, t, false) {
        return tasks::finish(m);
    }
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    Flow::Return
}

/// Column of smoke that rises and bursts at the top. Original:
/// `Wreck_SmokeRise_08b07c`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(150);
    anim::alloc_entry(m, t, L::SMOKE_GFX);
    m.write_u8(t + L::SHRINK[0], 0xFF);
    m.write_u8(t + L::SHRINK[1], 0x50);
    m.write_u8(t + L::FACING, 0);
    m.write_u16(t + L::ATTR, 0);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::ACC_Y, L::SMOKE_ACC_Y);
    let i = u32::from(m.read_u8(t + L::SIDE)) * 4;
    let s = m.read_u32(L::SMOKE_ANIMS + i);
    if taken(m, s != L::NONE, 16) {
        anim::start(m, t, s);
    }
    m.spend(48);
    sound::play(m, L::SND_SMOKE);
    set_handler(m, t, L::SMOKE_LOOP);
    smoke_loop(m)
}

fn rise(m: &mut impl Machine, t: u32) {
    m.spend(32);
    move_probe(m, t);
    let s = m.read_u8(t + L::SHRINK[1]);
    if taken(m, s != 0xFF, 16) {
        m.write_u8(t + L::SHRINK[1], s + 1);
    }
    m.spend(32);
    anim::step(m, t);
}

/// Original: `Wreck_SmokeRise_08b07c` (`$08B0DC`).
pub fn smoke_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    rise(m, t);
    let go = (m.read_u16(t + L::Y) as i16) <= L::SMOKE_TOP_Y;
    when(m, t, go, L::BURST);
    m.spend(16);
    Flow::Return
}

/// Five staggered sparks. Original: `Wreck_SparkBurst_08b10a`.
pub fn burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(488);
    sound::play(m, L::SND_SPARKS);
    for (dx, delay) in L::SPARKS {
        let c = tasks::spawn(m, L::SPARK, t);
        fort::place_child(m, t, c);
        let x = m.read_u16(c + L::X).wrapping_add(dx);
        m.write_u16(c + L::X, x);
        m.write_u16(c + L::Y, L::SPARK_Y);
        m.write_u16(c + L::DELAY, delay);
    }
    set_handler(m, t, L::BURST_LOOP);
    burst_loop(m)
}

/// Original: `Wreck_SparkBurst_08b10a` (`$08B1C4`).
pub fn burst_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    rise(m, t);
    let out = (m.read_u16(t + L::Y) as i16) <= L::BURST_END_Y;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Spark that appears after `+$72` frames. Original: `Wreck_Spark_08b1f2`.
pub fn spark(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    let n = m.read_u16(t + L::DELAY).wrapping_sub(1);
    m.write_u16(t + L::DELAY, n);
    if !branch(m, n as i16 <= 0) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(108);
    anim::alloc_entry(m, t, L::SPARK_GFX);
    m.write_u8(t + L::SHRINK[0], 0xFF);
    m.write_u8(t + L::SHRINK[1], 0xFF);
    anim::start(m, t, L::ANIM_SPARK);
    set_handler(m, t, L::SPARK_LOOP);
    spark_loop(m)
}

/// Original: `Wreck_Spark_08b1f2` (`$08B230`).
pub fn spark_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    explosion::follow_layer(m, t);
    let end = anim::step(m, t);
    if branch(m, end) || {
        m.spend(36);
        let out = items::out_of_view_seen(m, t, Some(L::SPARK_MARGINS));
        !branch(m, !out)
    } {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}
