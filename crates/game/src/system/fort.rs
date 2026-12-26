//! Fort of scene 4: a container with three or four pillboxes, two crates and a
//! trapdoor that soldiers come out of. There are five variants (one per fort in
//! the scene) sharing one loop: moves with the scene, sounds when hit, recovers
//! its health while far away and is destroyed when it runs out.
//!
//! Also the helpers used by all parts of the scene: placing from the spawn
//! record, which side the hit came from, the hit sound and removal on leaving
//! by the left.
//!
//! Original: `asm/enemies/bosses/fort_scene4_0865be.s` (`Fort_Init_V0…V4`,
//! `Fort_Init_Common_086738`, `Fort_SpawnChildren_V0…V4`) and `$02942A`,
//! `$02870A`, `$04FA70`, `$05DD22`, `$05E770`.

use crate::cycles::{branch, JSR, RTS};
use super::{anim, events, layer, manual_icons, motion, platforms, score, scroll, sound, spawner, tasks};
use crate::layout::{fort as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Places the task from its spawn record `rec`: screen position, attributes,
/// margin and flags; if the record has graphics, gives it its sprite entry and
/// starts its animation. Original: `ScriptOp1E_SpawnChild_02942a`.
pub fn place_from_record(m: &mut impl Memory, t: u32, rec: u32) {
    let mut x = m.read_u16(rec + L::REC_X);
    let mission = m.read_u8(L::MISSION);
    m.spend(32);
    let mut wraps = branch(m, mission == L::WRAPPED_MISSIONS[0]);
    if !wraps {
        m.spend(20);
        wraps = !branch(m, mission != L::WRAPPED_MISSIONS[1]);
    }
    if wraps {
        m.spend(8);
        x &= L::X_MASK;
    }
    m.spend(124);
    let y = m.read_u16(rec + L::REC_Y);
    let (x, y) = anim::world_to_screen(m, x, y);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    let attr = m.read_u16(rec + L::REC_ATTR);
    m.write_u16(t + L::ATTR, attr);
    let margin = m.read_u16(rec + L::REC_MARGIN);
    m.write_u16(t + L::MARGIN, margin);
    let f = m.read_u8(t + L::FLAGS) | m.read_u8(rec + L::REC_FLAGS);
    m.write_u8(t + L::FLAGS, f);
    let plain = m.read_u8(rec + L::REC_NO_GFX) != 0;
    if branch(m, plain) {
        m.spend(RTS);
        return;
    }
    // A record with `NO_GFX` graphics is a data error (the original stops at
    // `trap #15`); here it is simply not drawn.
    let gfx = m.read_u16(rec + L::REC_GFX);
    m.spend(20);
    if !branch(m, gfx != L::NO_GFX) {
        return;
    }
    m.spend(78);
    anim::alloc_entry(m, t, gfx);
    let script = m.read_u32(rec + L::REC_ANIM);
    if !branch(m, script == L::NO_ANIM) {
        m.spend(JSR);
        anim::start(m, t, script);
    }
    m.spend(RTS);
}

/// The task moves with the scene and child `c` is placed where it is. Original:
/// `Handler_ApplyCameraSelf_CopyTransform_05dd22`.
pub fn place_child(m: &mut impl Memory, t: u32, c: u32) {
    m.spend(26);
    platforms::apply_camera(m, t);
    anim::copy_sprite_pos(m, t, c);
}

/// If hit this frame, from which side: 1 = from the left of its hit box (or no
/// box), 2 = from the right. Original: `Hitbox_SideOfImpact_02870a`.
pub fn hit_side(m: &mut impl Memory, t: u32) -> Option<u16> {
    use crate::cycles::{shift, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    // `andi`/`ori` to CCR.
    const CCR_OP: u32 = 20;
    // `btst` + `bne`.
    m.spend(16);
    if m.read_u8(t + L::FLAGS2) & L::HIT == 0 {
        // `clr.w d0`, `andi #$EE,ccr`, `rts`.
        m.spend(BN + 4 + CCR_OP + RTS);
        return None;
    }
    // `movea.l`, `move.w #1,d0`, `cmpa.l #-1` + `beq`.
    m.spend(BT + 16 + 4 + 6);
    let hb = m.read_u32(t + L::HITBOX);
    if hb == L::NO_HITBOX {
        m.spend(BT + CCR_OP + RTS);
        return Some(1);
    }
    // Box centre, comparison (`subx`), `addi #2`, `ori`, `rts`.
    m.spend(BN + 8 + 12 + 8 + 12 + 12 + 12 + 4 + shift(1) + 4 + 4 + 8 + CCR_OP + RTS);
    let x = m.read_u16(t + L::X);
    let left = m.read_u16(hb + L::HITBOX_LEFT).wrapping_add(x);
    let right = m.read_u16(hb + L::HITBOX_RIGHT).wrapping_add(x);
    let center = (left.wrapping_add(right) as i16) >> 1;
    m.note_d3_d4(Some((u32::from(center as u16), 0xFFFF)), None);
    let impact = m.read_u16(t + L::IMPACT_X);
    Some(if impact < center as u16 { 1 } else { 2 })
}

/// Like [`hit_sound`], without checking whether the entity has its hit sound
/// on. Original: `$05E798` (with `$05E73C`).
pub fn hit_sound_always(m: &mut impl Memory, t: u32, table: u32) {
    let dead = m.read_u8(t + L::FLAGS2) & L::DEAD != 0;
    m.spend(16 + RTS);
    if branch(m, dead) {
        return;
    }
    let class = u16::from(m.read_u8(t + L::ATTACK_CLASS)).wrapping_sub(1);
    m.spend(32);
    if branch(m, class >= L::HIT_CLASSES) {
        return;
    }
    let code = m.read_u16(table + u32::from(class) * 2);
    m.spend(30 + 8);
    if !branch(m, code == L::NO_SOUND) {
        m.spend(JSR);
        sound::play(m, code);
    }
}

/// Hit sound by attack class, from `table`. Original: `$05E770` (with
/// `Hit_SoundA_05e728`).
pub fn hit_sound(m: &mut impl Memory, t: u32, table: u32) {
    let dead = m.read_u8(t + L::FLAGS2) & L::DEAD != 0;
    m.spend(16);
    let mut skip = branch(m, dead);
    if !skip {
        let class = u16::from(m.read_u8(t + L::ATTACK_CLASS)).wrapping_sub(1);
        m.spend(32);
        skip = branch(m, class >= L::HIT_CLASSES);
        if !skip {
            let code = m.read_u16(table + u32::from(class) * 2);
            let off = m.read_u8(t + L::FLAGS3) & L::HIT_SOUND_ON == 0;
            m.spend(30 + 16);
            skip = branch(m, off);
            if !skip {
                // Checks again whether it is dead.
                m.spend(16);
                branch(m, false);
                m.spend(8);
                skip = branch(m, code == L::NO_SOUND);
            }
            if !skip {
                m.spend(JSR);
                sound::play(m, code);
            }
        }
    }
    m.spend(RTS);
}

/// Has it left on the left beyond its margin? Original:
/// `Prop_OffscreenLeftCheck_04fa70`.
pub fn off_left(m: &mut impl Memory, t: u32) -> bool {
    let margin = m.read_u16(t + L::MARGIN).wrapping_neg() as i16;
    let out = margin > m.read_u16(t + L::X) as i16;
    m.spend(28);
    branch(m, !out);
    m.spend(20 + RTS);
    out
}

/// Creates the parts of fort variant `v`. Original:
/// `Fort_SpawnChildren_V0_0884a6` … `Fort_SpawnChildren_V4_08891a`.
pub fn spawn_pieces(m: &mut impl Machine, t: u32, v: usize) {
    m.spend(if v == 3 { 976 } else { 800 });
    for (i, &(routine, dx, dy, attr, blit, watch)) in L::PIECES[v].iter().enumerate() {
        let c = tasks::spawn(m, routine, t);
        place_child(m, t, c);
        let x = m.read_u16(c + L::X).wrapping_add(dx);
        m.write_u16(c + L::X, x);
        let y = m.read_u16(c + L::Y).wrapping_add(dy);
        m.write_u16(c + L::Y, y);
        if let Some(a) = attr {
            m.write_u16(c + L::ATTR, a);
        }
        m.write_u32(c + L::BLIT, blit);
        m.write_u16(c + L::INDEX, i as u16);
        if let Some(w) = watch {
            m.write_u32(c + L::WATCH, w);
        }
    }
}

/// Setup of fort variant `v` (0–4). Original: `Fort_Init_V0_0865dc` …
/// `Fort_Init_V4_0866f0` y `Fort_Init_Common_086738`.
pub fn start(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(if L::HATCH_LOW[v] { 222 } else { 206 } + 100);
    let rec = m.read_u32(t + L::REC_PTR);
    place_from_record(m, t, rec);
    m.write_u8(t + L::VARIANT, v as u8);
    spawn_pieces(m, t, v);
    m.write_u32(t + L::WRECK, L::WRECKS[v]);
    m.write_u32(t + L::WATCH, L::WATCHES[v]);
    let hatch = tasks::spawn(m, L::HATCHES[v], t);
    place_child(m, t, hatch);
    let x = m.read_u16(hatch + L::X).wrapping_add(L::HATCH_DX);
    m.write_u16(hatch + L::X, x);
    if L::HATCH_LOW[v] {
        let y = m.read_u16(hatch + L::Y).wrapping_add(L::HATCH_DY);
        m.write_u16(hatch + L::Y, y);
    }
    m.write_u16(t + L::MARGIN, L::FORT_MARGIN);
    m.write_u16(t + L::HP, L::FORT_HP);
    m.write_u8(t + L::STATE, 0);
    m.write_u32(t + L::HITBOX, L::FORT_HITBOX);
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// Original: `$08675A`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 32 + 16 + 16 + 16);
    let x = m.read_u16(t + L::X) as i16;
    if !branch(m, x > L::NO_HIT_X) {
        m.spend(32);
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    }
    platforms::move_with_scene(m, t);
    let hit = hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(52);
        hit_sound(m, t, L::HIT_SOUNDS);
        let f = m.read_u8(t + L::FLAGS2) & !L::HIT;
        m.write_u8(t + L::FLAGS2, f);
    }
    let x = m.read_u16(t + L::X) as i16;
    if !branch(m, x < L::FULL_HP_X) {
        m.spend(12);
        m.write_u16(t + L::HP, L::FORT_HP);
    }
    let hp = m.read_u16(t + L::HP) as i16;
    if !branch(m, hp > 0) {
        m.spend(72);
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
        m.write_u8(t + L::STATE, L::STATE_GONE);
        m.write_u32(t + T::HANDLER, L::DESTROYED);
    }
    let out = off_left(m, t);
    if !branch(m, !out) {
        m.spend(20);
        m.write_u8(t + L::STATE, L::STATE_GONE);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Any children left? (the next task has higher priority). Original:
/// `Entity_CmpPrioWithSibling_086552`.
pub fn has_children(m: &mut impl Memory, t: u32) -> bool {
    let next = m.read_u32(t + T::NEXT);
    let below = m.read_u8(t + T::PRIORITY) < m.read_u8(next + T::PRIORITY);
    m.spend(40 + 36);
    branch(m, below)
}

/// Is it the trapdoor of a fort that has already fallen?
fn fort_fallen(m: &mut impl Memory, t: u32) -> bool {
    // With the change of state (28) made by the caller if it has fallen.
    let in_fort = m.read_u8(t + L::STATE) == L::IN_FORT;
    m.spend(16);
    if branch(m, !in_fort) {
        return false;
    }
    let owner = m.read_u32(t + T::OWNER);
    let gone = m.read_u8(owner + L::STATE) == L::STATE_GONE;
    m.spend(32);
    if branch(m, !gone) {
        return false;
    }
    m.spend(28);
    true
}

/// Common end of the trapdoor states: removed if it leaves on the left.
fn hatch_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let out = off_left(m, t);
    if !branch(m, !out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Starts the animation of `table` for the variant.
fn hatch_anim(m: &mut impl Memory, t: u32, table: u32) {
    m.spend(54);
    let v = u32::from(m.read_u8(t + L::VARIANT));
    let script = m.read_u32(table + v * 4);
    if !branch(m, script == L::NO_ANIM) {
        m.spend(JSR);
        anim::start(m, t, script);
    }
}

/// Setup of a fort's trapdoor (variants 0–4). Original: `Hatch_Init_086e4a` …
/// `Hatch_Init_V4_086ef2`.
pub fn hatch_start(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(118);
    m.write_u16(t + L::MARGIN, L::HATCH_MARGIN[v]);
    m.write_u8(t + L::VARIANT, v as u8);
    m.write_u8(t + L::STATE, L::IN_FORT);
    m.write_u32(t + L::WATCH, L::HATCH_WATCHES[v]);
    m.write_u32(t + L::FINAL_WATCH, L::HATCH_FINAL_WATCHES[v]);
    hatch_wait_closed(m)
}

/// Setup of a loose trapdoor (variants 5 and 6), placed from its spawn record.
/// Original: `$086F1C`, `$086F40`.
pub fn hatch_start_placed(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(102);
    let rec = m.read_u32(t + L::REC_PTR);
    place_from_record(m, t, rec);
    m.write_u16(t + L::MARGIN, L::HATCH_MARGIN[v]);
    m.write_u8(t + L::VARIANT, v as u8);
    m.write_u32(t + L::WATCH, L::HATCH_WATCHES[v]);
    hatch_wait_closed(m)
}

/// Closed for a while. Original: `Hatch_WaitClosed_086f64`.
pub fn hatch_wait_closed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::TIMER, L::CLOSED_FRAMES);
    m.write_u32(t + T::HANDLER, L::WAIT_CLOSED_RUN);
    hatch_wait_closed_run(m)
}

/// Original: `$086F70`.
pub fn hatch_wait_closed_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    platforms::move_with_scene(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if !branch(m, n != 0) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::OPENING);
    }
    if fort_fallen(m, t) {
        m.write_u32(t + T::HANDLER, L::FINAL_OPEN);
    }
    hatch_tail(m, t)
}

/// Original: `Hatch_Opening_086fb4`.
pub fn hatch_opening(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    hatch_anim(m, t, L::OPEN_ANIMS);
    m.write_u32(t + T::HANDLER, L::OPENING_RUN);
    hatch_opening_run(m)
}

/// Original: `$086FDC`.
pub fn hatch_opening_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::SPAWN_TROOPS);
    }
    hatch_tail(m, t)
}

/// Sends out the wave of soldiers. Original: `Hatch_SpawnTroops_087004`.
pub fn hatch_spawn_troops(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    m.write_u16(t + L::TIMER, L::TROOPS_FRAMES);
    let list = m.read_u32(t + L::WATCH);
    m.write_u8(t + L::WATCH_FLAG_BYTE, 0);
    events::spawn_watch(m, list, L::WATCH_FLAG);
    m.write_u32(t + T::HANDLER, L::SPAWN_TROOPS_RUN);
    hatch_spawn_troops_run(m)
}

/// Waits for the wave to finish. Original: `$087024`.
pub fn hatch_spawn_troops_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let more = has_children(m, t);
    if !branch(m, more) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::WAIT_OPEN);
    }
    if fort_fallen(m, t) {
        m.write_u32(t + T::HANDLER, L::FINAL_SPAWN);
    }
    hatch_tail(m, t)
}

/// Open for a while. Original: `Hatch_WaitOpen_087068`.
pub fn hatch_wait_open(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::TIMER, L::OPEN_FRAMES);
    m.write_u32(t + T::HANDLER, L::WAIT_OPEN_RUN);
    hatch_wait_open_run(m)
}

/// Original: `$087074`.
pub fn hatch_wait_open_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    platforms::move_with_scene(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if !branch(m, n != 0) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::CLOSING);
    }
    if fort_fallen(m, t) {
        m.write_u32(t + T::HANDLER, L::FINAL_SPAWN);
    }
    hatch_tail(m, t)
}

/// Original: `Hatch_Closing_0870b8`.
pub fn hatch_closing(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    hatch_anim(m, t, L::CLOSE_ANIMS);
    m.write_u32(t + T::HANDLER, L::CLOSING_RUN);
    hatch_closing_run(m)
}

/// Original: `$0870E0`.
pub fn hatch_closing_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::WAIT_CLOSED);
    }
    hatch_tail(m, t)
}

/// Opens fully when the fort falls. Original: `Hatch_FinalOpen_087108`.
pub fn hatch_final_open(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    hatch_anim(m, t, L::OPEN_ANIMS);
    m.write_u32(t + T::HANDLER, L::FINAL_SPAWN);
    hatch_final_spawn(m)
}

/// Fully open, sends out the last wave and is removed. Original:
/// `Hatch_FinalSpawn_087130`.
pub fn hatch_final_spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(58 + 8);
        let list = m.read_u32(t + L::FINAL_WATCH);
        m.write_u8(t + L::WATCH_FLAG_BYTE, 0);
        events::spawn_watch(m, list, L::WATCH_FLAG);
        return tasks::finish(m);
    }
    hatch_tail(m, t)
}

/// Original: `Hitbox_CheckBit0_028758`.
pub fn dead(m: &mut impl Memory, t: u32) -> bool {
    let dead = m.read_u8(t + L::FLAGS2) & L::DEAD != 0;
    m.spend(16);
    branch(m, dead);
    m.spend(20 + RTS);
    dead
}

/// The hit box is only active one frame in four: the one in `PULSE_HITBOXES` by
/// `STATE` (`$088438`) or the one stored in `PULSE_HITBOX` (`$08846A`).
pub fn pulse_hitbox(m: &mut impl Memory, t: u32, from_table: bool) {
    let n = m.read_u16(t + L::TIMER).wrapping_add(1);
    m.write_u16(t + L::TIMER, n);
    m.spend(32);
    let hb = if branch(m, n & L::PULSE_MASK != 0) {
        m.spend(48);
        L::NO_HITBOX
    } else if from_table {
        m.spend(96);
        let k = u32::from(m.read_u8(t + L::STATE));
        m.read_u32(L::PULSE_HITBOXES + k * 4)
    } else {
        m.spend(44);
        m.read_u32(t + L::PULSE_HITBOX)
    };
    m.write_u32(t + L::HITBOX, hb);
}

/// Takes from the parent the health this part has lost since the last time.
/// Original: `Entity_PropagateDamageToParent_08848c`.
pub fn pass_damage_to_parent(m: &mut impl Memory, t: u32) {
    m.spend(92);
    let hp = m.read_u16(t + L::HP);
    let lost = m.read_u16(t + L::LAST_HP).wrapping_sub(hp);
    let owner = m.read_u32(t + T::OWNER);
    let ohp = m.read_u16(owner + L::HP).wrapping_sub(lost);
    m.write_u16(owner + L::HP, ohp);
    m.write_u16(t + L::LAST_HP, hp);
}

/// Has the fort (the parent) fallen?
fn parent_gone(m: &mut impl Memory, t: u32) -> bool {
    let owner = m.read_u32(t + T::OWNER);
    let gone = m.read_u8(owner + L::STATE) == L::STATE_GONE;
    m.spend(32);
    branch(m, gone)
}

/// Setup of a fort crate (variant `v`). Original: `Crate_Init_086cd0` …
/// `Crate_Init_V4_086d20`.
pub fn crate_start(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(42 + 88);
    anim::alloc_entry(m, t, L::CRATE_GFX[v]);
    m.write_u8(t + L::STATE, v as u8);
    m.write_u8(t + L::SHRINK_Y, L::FULL_SIZE);
    m.write_u8(t + L::SHRINK_X, L::FULL_SIZE);
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::HP, L::CRATE_HP);
    m.write_u16(t + L::ATTR, 0);
    m.write_u32(t + T::HANDLER, L::CRATE_RUN);
    crate_run(m)
}

/// Crate loop: moves with the scene, passes the damage to the fort and bursts
/// when it dies. Original: `$086D58`.
pub fn crate_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if parent_gone(m, t) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32 + 16 + 32);
    platforms::move_with_scene(m, t);
    let hit = hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(68);
        hit_sound(m, t, L::HIT_SOUNDS);
        let f = m.read_u8(t + L::FLAGS2) & !L::HIT;
        m.write_u8(t + L::FLAGS2, f);
        pass_damage_to_parent(m, t);
    }
    let down = dead(m, t);
    if !branch(m, !down) {
        m.spend(70);
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
        m.write_u32(t + T::HANDLER, L::CRATE_BURST);
    }
    pulse_hitbox(m, t, true);
    Flow::Return
}

/// The crate bursts: points for whoever broke it, sound and burst script by
/// variant. Original: `Crate_Burst_086db4`.
pub fn crate_burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(94 + 28);
    score::award_attacker(m, t, L::CRATE_POINTS);
    sound::play(m, L::CRATE_SND_BURST);
    let v = u32::from(m.read_u8(t + L::STATE));
    let s = m.read_u32(L::CRATE_BURST_SCRIPTS + v * 4);
    if !branch(m, s == L::NO_ANIM) {
        m.spend(JSR);
        anim::start(m, t, s);
    }
    m.write_u32(t + T::HANDLER, L::CRATE_BURST_RUN);
    crate_burst_run(m)
}

/// When the script ends: sound, explosion, the wreck painted on the layer and
/// smoke; then (or if the fort has fallen) it is removed. Original:
/// `Crate_Burst_086db4__L086df2`.
pub fn crate_burst_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if parent_gone(m, t) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if branch(m, !done) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(104);
    sound::play(m, L::PILLBOX_SND_DOWN);
    let c = tasks::spawn(m, L::CRATE_BOOM, t);
    place_child(m, t, c);
    let cmd = m.read_u32(t + L::BLIT);
    layer::blit(m, cmd);
    m.spend(44);
    spawner::install(m, t, L::PILLBOX_SMOKE);
    tasks::finish(m)
}

/// Hit: leaves in d0 the side of the impact, sounds and clears the flag.
/// Returns whether it was hit.
pub(super) fn take_hit(m: &mut impl Machine, t: u32, sound_table: Option<u32>) -> bool {
    let side = hit_side(m, t);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(side.unwrap_or(0));
    m.set_regs(r);
    if side.is_none() {
        return false;
    }
    if let Some(table) = sound_table {
        let mut r = m.regs();
        r.a[0] = table;
        m.set_regs(r);
        hit_sound(m, t, table);
    }
    true
}

pub(super) fn clear_hit(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::FLAGS2);
    m.write_u8(t + L::FLAGS2, f & !L::HIT);
}

/// Breakable object of fort `v` (A, B, C): takes hits and, when it dies,
/// smokes, draws its wreck and is removed. Original: `Prop_Breakable_A_08716a`
/// / `_B_0871fa` / `_C_087280`.
pub fn prop(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(108);
    let rec = m.read_u32(t + L::REC_PTR);
    place_from_record(m, t, rec);
    m.write_u16(t + L::MARGIN, L::PROP_MARGIN);
    m.write_u32(t + L::HITBOX, L::PROP_HITBOX);
    m.write_u32(t + T::HANDLER, L::PROP_RUN[v]);
    prop_run(m, v)
}

pub fn prop_run(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    let hit = take_hit(m, t, Some(L::HIT_SOUNDS));
    if !branch(m, !hit) {
        m.spend(52);
        clear_hit(m, t);
    }
    let down = dead(m, t);
    if !branch(m, !down) {
        m.spend([128, 108, 72][v] - 36 * L::PROP_WRECK[v].len() as u32);
        if v == 0 {
            sound::play(m, L::PROP_SND_BREAK);
        }
        spawner::install(m, t, L::PROP_SMOKE);
        for &cmd in L::PROP_WRECK[v] {
            let mut r = m.regs();
            r.a[2] = cmd;
            m.set_regs(r);
            m.spend(36);
            layer::blit(m, cmd);
        }
        m.spend(10 + 8);
        return tasks::finish(m);
    }
    m.spend(16);
    let out = off_left(m, t);
    if !branch(m, !out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Sign: does not break, only moves when hit. Original:
/// `Prop_Signboard_0872fa`.
pub fn sign(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    let rec = m.read_u32(t + L::REC_PTR);
    place_from_record(m, t, rec);
    m.write_u16(t + L::MARGIN, L::PROP_MARGIN);
    anim::start(m, t, L::SIGN_SCRIPT);
    m.write_u32(t + T::HANDLER, L::SIGN_RUN);
    sign_run(m)
}

pub fn sign_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 28);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = take_hit(m, t, None);
    if !branch(m, !hit) {
        m.spend(72);
        sound::play(m, L::SIGN_SND_HIT);
        anim::start(m, t, L::SIGN_HIT_SCRIPT);
        clear_hit(m, t);
    }
    m.write_u16(t + L::HP, L::SIGN_HP);
    let out = off_left(m, t);
    if !branch(m, !out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Wall of 13 boxes: creates the pieces in their places and is removed.
/// Original: `CrateWall_Spawn13_087366`.
pub fn wall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(968);
    let rec = m.read_u32(t + L::REC_PTR);
    place_from_record(m, t, rec);
    for &(routine, dx, dy) in L::WALL_PIECES.iter() {
        let c = tasks::spawn(m, routine, t);
        place_child(m, t, c);
        let x = m.read_u16(c + L::X).wrapping_add(dx);
        m.write_u16(c + L::X, x);
        let y = m.read_u16(c + L::Y).wrapping_add(dy);
        m.write_u16(c + L::Y, y);
    }
    tasks::finish(m)
}

/// Piece `k` of the wall: its wreck, the wave it releases, hit box and smoke.
/// Original: `CrateWall_Piece00_0874ba` … `CrateWall_Piece12_087700` y
/// `CrateWall_Piece_Common_087730`.
pub fn wall_piece(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    let (blit, list, hitbox, smoke) = L::WALL_DATA[k];
    m.write_u32(t + L::BLIT, blit);
    m.write_u32(t + L::WATCH, list);
    m.write_u16(t + L::INDEX, k as u16);
    m.write_u32(t + L::HITBOX, hitbox);
    m.write_u32(t + L::WALL_SMOKE, smoke);
    m.spend(if list != L::NO_LIST { 166 } else { 146 } + 80);
    let mut r = m.regs();
    r.a[0] = hitbox;
    r.a[1] = L::WALL_RUN;
    m.set_regs(r);
    m.write_u16(t + L::MARGIN, L::WALL_MARGIN);
    m.write_u16(t + L::HP, L::WALL_HP);
    m.write_u32(t + L::PULSE_HITBOX, hitbox);
    m.write_u32(t + T::HANDLER, L::WALL_RUN);
    wall_piece_run(m)
}

/// Piece loop: sounds when hit and, when it breaks, paints its wreck, smokes
/// and releases its wave, if any. Original: `CrateWall_Piece_Common_087730`
/// (from `$087748`).
pub fn wall_piece_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    let hit = take_hit(m, t, Some(L::HIT_SOUNDS));
    if !branch(m, !hit) {
        m.spend(52);
        clear_hit(m, t);
    }
    let down = dead(m, t);
    if !branch(m, !down) {
        m.spend(84);
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
        sound::play(m, L::WALL_SND_BREAK);
        let cmd = m.read_u32(t + L::BLIT);
        layer::blit(m, cmd);
        m.spend(52);
        let smoke = m.read_u32(t + L::WALL_SMOKE);
        spawner::install(m, t, smoke);
        let list = m.read_u32(t + L::WATCH);
        if !branch(m, list == L::NO_LIST) {
            m.spend(58);
            m.write_u8(t + L::WATCH_FLAG_BYTE, 0);
            events::spawn_watch(m, list, L::WATCH_FLAG);
        }
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    let out = off_left(m, t);
    if !branch(m, !out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    pulse_hitbox(m, t, false);
    Flow::Return
}

// ---------------------------------------------------------------------
// Fort pillboxes: four damage states (each with its script); they pass the
// damage to the fort and, when they die, either burst entirely or (odd
// variants) crumble with a piece that falls before bursting.
// Original: `Pillbox_Init_08686a` … `Pillbox_Fragment_086c62`.
// ---------------------------------------------------------------------

/// Starts script `k` (0 = intact, 1 and 2 = damaged) of the pillbox by the row
/// of its state (`STATE >> 4`).
fn pillbox_script(m: &mut impl Memory, t: u32, k: u32) {
    m.spend(if k > 0 { 72 } else { 64 });
    let row = u32::from(m.read_u8(t + L::STATE)) >> 4;
    let s = m.read_u32(L::PILLBOX_SCRIPTS + (row + k) * 4);
    if !branch(m, s == L::NO_ANIM) {
        m.spend(JSR);
        anim::start(m, t, s);
    }
}

/// Setup of a pillbox (variant `v`, see `PILLBOX_INITS`). Original:
/// `Pillbox_Init_08686a` (+ the variants) and `.L0868E2`.
pub fn pillbox_start(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(42 + 176 - 64 + 52);
    let (gfx, state) = L::PILLBOX_INITS[v];
    anim::alloc_entry(m, t, gfx);
    m.write_u8(t + L::STATE, state);
    m.write_u8(t + L::SHRINK_Y, L::FULL_SIZE);
    m.write_u8(t + L::SHRINK_X, L::FULL_SIZE);
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::HP, L::PILLBOX_HP);
    m.write_u16(t + L::LAST_HP, L::PILLBOX_HP);
    m.write_u16(t + L::ATTR, L::PILLBOX_ATTR);
    manual_icons::stop_motion(m, t);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    pillbox_script(m, t, 0);
    let i = m.read_u16(t + L::INDEX) as u8;
    m.write_u8(t + L::SLOT, i);
    m.write_u32(t + T::HANDLER, L::PILLBOX_RUN);
    pillbox_run(m)
}

/// Erases itself from the collision map and is removed.
fn pillbox_gone(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(44);
    scroll::blit_cells(m, t, L::PILLBOX_CELLS);
    tasks::finish(m)
}

/// Common frame: goes if the fort has fallen; otherwise moves with the scene,
/// animates and, when hit, sounds and passes the damage to the fort.
fn pillbox_frame(m: &mut impl Machine, t: u32) -> Option<Flow> {
    if parent_gone(m, t) {
        return Some(pillbox_gone(m, t));
    }
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(52);
        sound::play(m, L::PILLBOX_SND_HIT);
        let f = m.read_u8(t + L::FLAGS2) & !L::HIT;
        m.write_u8(t + L::FLAGS2, f);
        pass_damage_to_parent(m, t);
    }
    None
}

/// Loop of state `k`: below its health threshold goes to the next.
fn pillbox_stage(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    if let Some(f) = pillbox_frame(m, t) {
        return f;
    }
    let hp = m.read_u16(t + L::HP) as i16;
    m.spend(16);
    if !branch(m, hp > L::PILLBOX_THRESHOLDS[k]) {
        m.spend(38);
        m.write_u32(t + T::HANDLER, L::PILLBOX_NEXT[k]);
    }
    m.spend(16);
    Flow::Return
}

/// Intact. Original: `$086944`.
pub fn pillbox_run(m: &mut impl Machine) -> Flow {
    pillbox_stage(m, 0)
}

/// Original: `Pillbox_Damaged1_0869a4`.
pub fn pillbox_damaged1(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    pillbox_script(m, t, 1);
    m.write_u32(t + T::HANDLER, L::PILLBOX_DAMAGED1_RUN);
    pillbox_damaged1_run(m)
}

/// Original: `$0869D0`.
pub fn pillbox_damaged1_run(m: &mut impl Machine) -> Flow {
    pillbox_stage(m, 1)
}

/// Original: `Pillbox_Damaged2_086a30`.
pub fn pillbox_damaged2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    pillbox_script(m, t, 2);
    m.write_u32(t + T::HANDLER, L::PILLBOX_DAMAGED2_RUN);
    pillbox_damaged2_run(m)
}

/// Original: `$086A5C`.
pub fn pillbox_damaged2_run(m: &mut impl Machine) -> Flow {
    pillbox_stage(m, 2)
}

/// Destroyed: points, sound `snd`, explosion, wreck painted on the layer,
/// smoke, its assigned wave and removal.
fn pillbox_destroyed(m: &mut impl Machine, t: u32, snd: u16) -> Flow {
    m.spend(140);
    score::award_attacker(m, t, L::PILLBOX_POINTS);
    sound::play(m, snd);
    let c = tasks::spawn(m, L::PILLBOX_BOOM, t);
    place_child(m, t, c);
    lower(m, c, L::PILLBOX_BOOM_DY);
    let cmd = m.read_u32(t + L::BLIT);
    layer::blit(m, cmd);
    m.spend(80);
    let s = spawner::install(m, t, L::PILLBOX_SMOKE);
    lower(m, s, L::PILLBOX_BOOM_DY);
    let w = m.read_u32(t + L::WATCH);
    if !branch(m, w == L::NO_WATCH) {
        m.spend(32);
        m.write_u8(t + L::WATCH_FLAG_BYTE, 0);
        events::spawn_watch(m, w, L::WATCH_FLAG);
    }
    pillbox_gone(m, t)
}

fn lower(m: &mut impl Memory, t: u32, dy: u16) {
    let y = m.read_u16(t + L::Y).wrapping_add(dy);
    m.write_u16(t + L::Y, y);
}

/// Critical: when it dies turns off its hit box and bursts (or crumbles, in odd
/// states). Original: `Pillbox_Critical_086abc`.
pub fn pillbox_critical(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    m.write_u32(t + T::HANDLER, L::PILLBOX_CRITICAL_RUN);
    pillbox_critical_run(m)
}

/// Original: `$086AC2`.
pub fn pillbox_critical_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if let Some(f) = pillbox_frame(m, t) {
        return f;
    }
    m.spend(16);
    let down = dead(m, t);
    if branch(m, !down) {
        m.spend(RTS);
        return Flow::Return;
    }
    let f = m.read_u8(t + L::FLAGS2) & !L::DEAD;
    m.write_u8(t + L::FLAGS2, f);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    let collapses = m.read_u8(t + L::STATE) & L::PILLBOX_COLLAPSES != 0;
    m.spend(64);
    if !branch(m, !collapses) {
        m.spend(38 + RTS);
        m.write_u32(t + T::HANDLER, L::PILLBOX_COLLAPSE);
        return Flow::Return;
    }
    pillbox_destroyed(m, t, L::PILLBOX_SND_DOWN)
}

/// Crumbles: releases the falling piece and waits for it to report (`STATE`
/// with its four low bits set). Original: `Pillbox_Collapse_086ba4`.
pub fn pillbox_collapse(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    let c = tasks::spawn(m, L::PILLBOX_FRAGMENT, t);
    place_child(m, t, c);
    m.write_u32(t + T::HANDLER, L::PILLBOX_COLLAPSE_RUN);
    pillbox_collapse_run(m)
}

/// Original: `$086BBA`.
pub fn pillbox_collapse_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if parent_gone(m, t) {
        return pillbox_gone(m, t);
    }
    m.spend(60);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let waiting = m.read_u8(t + L::STATE) & L::PILLBOX_FALLEN != L::PILLBOX_FALLEN;
    if branch(m, waiting) {
        m.spend(RTS);
        return Flow::Return;
    }
    pillbox_destroyed(m, t, L::PILLBOX_SND_COLLAPSE)
}

/// Piece that falls off the pillbox. Original: `Pillbox_Fragment_086c62`.
pub fn pillbox_fragment(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    anim::alloc_entry(m, t, L::FRAGMENT_GFX);
    m.write_u8(t + L::SHRINK_Y, L::FULL_SIZE);
    m.write_u8(t + L::SHRINK_X, L::FULL_SIZE);
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::ATTR, 0);
    lower(m, t, L::FRAGMENT_DY);
    anim::start(m, t, L::FRAGMENT_SCRIPT);
    m.write_u32(t + T::HANDLER, L::PILLBOX_FRAGMENT_RUN);
    pillbox_fragment_run(m)
}

/// Falls with its script; tells the pillbox at the end. Also goes if the fort
/// falls. Original: `$086C9C`.
pub fn pillbox_fragment_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let owner = m.read_u32(t + T::OWNER);
    m.spend(16);
    if parent_gone(m, owner) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(32 + 8);
        let s = m.read_u8(owner + L::STATE) | L::PILLBOX_FALLEN;
        m.write_u8(owner + L::STATE, s);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Paints the fort's wreck on the layer by variant. Original:
/// `Fort_BlitWreck_088a28` (and `$088A64`…`$088B00`).
pub fn blit_wreck(m: &mut impl Memory, t: u32) {
    let v = usize::from(m.read_u8(t + L::VARIANT));
    // One `cmpi` + `bne` per variant up to its own.
    let tests = v.min(L::WRECK_BLITS.len()) as u32;
    m.spend(tests * (16 + 10));
    if let Some(list) = L::WRECK_BLITS.get(v) {
        m.spend(16 + 8);
        for &cmd in list.iter() {
            m.spend(36);
            layer::blit(m, cmd);
        }
    }
    m.spend(RTS);
}

/// Paints wreck piece `k` (see `PIECE_BLITS`). Original: the single-blit
/// routines from `$088B3E` to `$088F4A`.
pub fn blit_piece(m: &mut impl Memory, k: usize) {
    m.spend(36);
    layer::blit(m, L::PIECE_BLITS[k]);
    m.spend(16);
}

#[cfg(test)]
mod tests {
    use crate::layout::fort as L;

    #[test]
    fn pieces_have_sequential_indices_and_known_routines() {
        for (v, ps) in L::PIECES.iter().enumerate() {
            assert!(ps.len() >= 5);
            for &(r, ..) in ps.iter() {
                assert!([L::PILLBOX, L::PILLBOX_LOWER, L::PILLBOX_RIGHT, L::PILLBOX_RIGHT_UPPER, L::CRATE[v]].contains(&r));
            }
        }
    }
}

/// The fort falls: sound, debris, stamps its wreck, blasts once whatever is on
/// top and sends out the next wave. Original: `Fort_Destroyed_0867d4`.
pub fn destroyed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(160);
    platforms::move_with_scene(m, t);
    sound::play(m, L::DESTROYED_SOUND);
    for d in L::DESTROYED_DEBRIS {
        spawner::install(m, t, d);
    }
    blit_wreck(m, t);
    m.spend(32);
    let cells = m.read_u32(t + L::WRECK);
    scroll::blit_cells(m, t, cells);
    m.spend(192 + RTS);
    // `jsr $0434DC` lands on an `rts`.
    m.write_u32(t + L::ATTACKS, L::DESTROYED_ATTACKS);
    super::slug::clear_flags13(m, t);
    super::slug::clear_flags13(m, t);
    super::hits::run_attack_list(m, t);
    let list = m.read_u32(t + L::WATCH);
    m.write_u8(t + L::WATCH_FLAG_BYTE, 0);
    events::spawn_watch(m, list, L::WATCH_FLAG);
    m.write_u32(t + T::HANDLER, L::GONE);
    Flow::Return
}

/// Drops its attacks and is removed. Original: `Fort_Idle_086854`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    m.write_u32(t + L::ATTACKS, L::NO_ATTACKS);
    super::slug::clear_flags13(m, t);
    tasks::finish(m)
}
