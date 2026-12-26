//! Mission 1 barrier (the one that blocks the way before the gatehouse):
//! scenery painted on the scroll layer with parts that break separately. Each
//! part is a child task that, on each round of hits, paints the next piece of
//! wreckage in its list; when done (or when the whole barrier breaks) it tells
//! its parent with its bit. With all four parts broken, or the barrier out of
//! health, it becomes damaged and then a wreck, which opens the way to the
//! gatehouse. The post and the light follow the barrier and disappear with its
//! wreck.
//!
//! After the barrier comes the gatehouse: another piece of scenery with parts
//! (eight, in two rows), its roof, its door and a blocker that closes the way
//! until it is a wreck; on breaking it drops a bouncing piece of rubble and
//! gives way to the fortress.
//!
//! The fortress takes three rounds of hits (each with its script) or until its
//! five parts break; its turret falls when it breaks and explodes on reaching
//! the ground, and the side follows the fortress's phase.
//!
//! Original: `Prop_Barrier_04e512`
//! (`asm/enemies/vehicles/turret_car_props_04cbd4.s`),
//! `Prop_BarrierActive_04e580`, `Prop_BarrierDamaged_04e68a`,
//! `Prop_BarrierWreck_04e74c`, `Prop_BarrierPost_04ed90`,
//! `Prop_BarrierLight_04ee0a`, `Prop_BarrierLightWreck_04eeca` and
//! `Prop_BlitSequence_04f1f4`, the gatehouse `Prop_Gatehouse_04e7fe` …
//! `Prop_GatehouseDoor_04efe6`, the blockers `Prop_GatehouseBlocker_04eae8` and
//! `Prop_FortressBlocker_04edda` and the rubble `Debris_Bouncer_04f5be` …
//! `Debris_BouncerRoll_04f692` (`asm/props/fortress_04e580.s`), `$044022`,
//! `Gatehouse_BlitDamaged_0501d8`, `Barrier_SpawnPiece01_04fb8a` …
//! `Barrier_SpawnPieceRight_04fd2c` and `Gatehouse_SpawnPiece01_04fd8a` …
//! `Gatehouse_SpawnPiece80_04ffd6` (`asm/enemies/bosses/allen_oneil_04fa58.s`);
//! the fortress `Prop_Fortress_04eb18` … `Prop_FortressWreck_04ed00`, its
//! turret `Prop_FortressTurretMount_04f030`,
//! `Prop_FortressTurretMountFall_04f0b0`, the side `Prop_FortressSide_04f138`
//! and its parts `Fortress_SpawnPiece01_05002a` …
//! `Fortress_SpawnPiece10_05017a`.

use super::{anim, collision, contact, events, fort, hits, items, layer, manual_icons, motion, platforms, player_ground, rng, score, scroll, slug, soldier, sound, spawner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken, BRA, JMP_ABS, JSR};
use crate::layout::{fortress as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, v: u16) {
    let x = m.read_u16(a).wrapping_add(v);
    m.write_u16(a, x);
}

fn clear8(m: &mut impl Memory, a: u32, bits: u8) {
    let x = m.read_u8(a) & !bits;
    m.write_u8(a, x);
}

fn set8(m: &mut impl Memory, a: u32, bits: u8) {
    let x = m.read_u8(a) | bits;
    m.write_u8(a, x);
}

/// Signal set by `t`'s parent (`+$20`).
fn owner_signal(m: &mut impl Memory, t: u32) -> u8 {
    let o = m.read_u32(t + L::OWNER);
    m.read_u8(o + L::SIGNAL)
}

/// Child `handler` placed at the task, with an offset (`dx`, `dy`).
fn child(m: &mut impl Memory, t: u32, handler: u32, dx: u16, dy: u16) -> u32 {
    let c = tasks::spawn(m, handler, t);
    fort::place_child(m, t, c);
    add16(m, c + L::X, dx);
    add16(m, c + L::Y, dy);
    c
}

/// If hit this frame, the hit sound (and removes the flash).
fn hit_flash(m: &mut impl Memory, t: u32) {
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear8(m, t + L::FLAGS_13, L::HIT_FLASH);
    }
}

/// One frame of the barrier while it can be hit: stops the edge test, follows
/// the scene, pushes the players, advances the script and takes hits. Returns
/// whether it is dead.
fn barrier_frame(m: &mut impl Machine, t: u32) -> bool {
    m.spend(80 + 16);
    m.write_u8(L::EDGE_ENABLE, 0);
    platforms::move_with_scene(m, t);
    contact::touch_players(m, t);
    anim::step(m, t);
    hit_flash(m, t);
    fort::dead(m, t)
}

/// The barrier's three piece launchers.
fn barrier_debris(m: &mut impl Memory, t: u32) {
    for d in L::BARRIER_DEBRIS {
        spawner::install(m, t, d);
    }
}

/// Out on the left: removed.
fn off_left(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let off = fort::off_left(m, t);
    leave_if(m, off)
}

/// `jmp $518` if `go` (including the branch that avoids it); otherwise `rts`.
fn leave_if(m: &mut impl Machine, go: bool) -> Flow {
    if taken(m, go, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Part that breaks in rounds: a child with its flag bit, its list of wreckage
/// pieces (ended by `NO_BLIT`), its place and its script. Returns the part.
/// Original: `Barrier_SpawnPiece*`, `Gatehouse_SpawnPiece*`.
pub fn blit_piece(m: &mut impl Memory, t: u32, p: &L::Piece) -> u32 {
    m.spend(p.cycles);
    let c = tasks::spawn(m, L::BLIT_SEQUENCE, t);
    fort::place_child(m, t, c);
    m.write_u8(c + L::STATE, p.bit);
    let mut at = c + L::BLITS;
    for &b in p.blits {
        m.write_u32(at, b);
        at += 4;
    }
    m.write_u32(at, L::NO_BLIT);
    add16(m, c + L::X, p.at.0);
    add16(m, c + L::Y, p.at.1);
    anim::start(m, c, p.script);
    c
}

/// Barrier: its place, graphic, script, collision box and the post. Original:
/// `Prop_Barrier_04e512`.
pub fn barrier(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(212);
    let rec = m.read_u32(t + L::RECORD);
    fort::place_from_record(m, t, rec);
    anim::alloc_entry(m, t, L::BARRIER_GFX);
    anim::start(m, t, L::BARRIER_SCRIPT);
    set8(m, t + L::FLAGS, L::FLAGS_SOLID);
    m.write_u32(t + L::CONTACT_BOX, L::BARRIER_BOX);
    let (h, dx, dy) = L::POST;
    child(m, t, h, dx, dy);
    set_handler(m, t, L::BARRIER_WAIT);
    barrier_wait(m)
}

/// Still (only pushes) until the camera reaches the barrier. Original:
/// `Prop_Barrier_04e512+$4A`.
pub fn barrier_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let near = m.read_u16(L::CAMERA_X) as i16 > L::BARRIER_WAKE_X;
    if branch(m, near) {
        return barrier_active(m);
    }
    m.spend(48);
    contact::touch_players(m, t);
    anim::step(m, t);
    Flow::Return
}

/// Can now be hit: hit box, health, its parts, the light and its event list.
/// Original: `Prop_BarrierActive_04e580`.
pub fn barrier_active(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(340);
    m.write_u32(t + L::HITBOX, L::BARRIER_HITBOX);
    m.write_u16(t + L::MARGIN, L::BARRIER_MARGIN);
    m.write_u16(t + L::HP, L::BARRIER_HP);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::SIGNAL, 0);
    for p in &L::BARRIER_PIECES {
        blit_piece(m, t, p);
    }
    let (h, dx, dy) = L::LIGHT;
    child(m, t, h, dx, dy);
    m.write_u8(t + u32::from(L::WATCH_FLAG), 0);
    events::spawn_watch(m, L::BARRIER_WATCH, L::WATCH_FLAG);
    set_handler(m, t, L::BARRIER_LOOP);
    barrier_loop(m)
}

/// Takes hits; out of health, or with all four parts broken, tells the parts,
/// drops pieces and becomes damaged. Original: `Prop_BarrierActive_04e580+$72`.
pub fn barrier_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dead = barrier_frame(m, t);
    let broken = if taken(m, dead, 38) {
        m.write_u8(t + L::SIGNAL, L::SIGNAL_BROKEN);
        clear8(m, t + L::FLAGS_13, L::DEAD);
        true
    } else {
        m.spend(16);
        m.read_u8(t + L::STATE) == L::ALL_PIECES
    };
    if !dead {
        branch(m, !broken);
    }
    if broken {
        m.spend(148);
        barrier_debris(m, t);
        m.write_u8(t + L::SIGNAL, L::SIGNAL_BROKEN);
        set_handler(m, t, L::BARRIER_DAMAGED);
    }
    off_left(m, t)
}

/// Damaged: sound, new health and the first collapse painted. Original:
/// `Prop_BarrierDamaged_04e68a`.
pub fn barrier_damaged(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    sound::play(m, L::SND_PILLAR);
    m.write_u16(t + L::HP, L::BARRIER_HP);
    m.spend(12 + 16);
    clear8(m, t + L::FLAGS_13, L::DEAD);
    for b in L::BARRIER_DAMAGED_BLITS {
        m.spend(20 + JSR);
        layer::blit(m, b);
    }
    m.spend(16 + 12);
    set_handler(m, t, L::BARRIER_DAMAGED_LOOP);
    barrier_damaged_loop(m)
}

/// Second round: when it breaks drops pieces, paints its wreck, tells the post
/// and the light and stops player control while it falls. Original:
/// `Prop_BarrierDamaged_04e68a+$30`.
pub fn barrier_damaged_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dead = barrier_frame(m, t);
    if taken(m, dead, 200) {
        barrier_debris(m, t);
        scroll::blit_cells(m, t, L::BARRIER_FALL_CELLS);
        m.write_u8(t + L::SIGNAL, L::SIGNAL_WRECKED);
        m.write_u8(L::SCRIPTED_PAD, 1);
        set_handler(m, t, L::BARRIER_WRECK);
    }
    off_left(m, t)
}

/// Wreck: points, gives control back, a last hit on whatever is on top, the
/// painted wreck and the gatehouse that appears behind. Original:
/// `Prop_BarrierWreck_04e74c`.
pub fn barrier_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    score::award_attacker(m, t, L::POINTS);
    m.write_u8(L::SCRIPTED_PAD, 0);
    m.spend(16 + 20 + 16 + 3 * JSR);
    m.write_u32(t + L::ATTACKS, L::BARRIER_WRECK_ATTACKS);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    m.spend(JSR);
    platforms::move_with_scene(m, t);
    m.spend(20 + JSR);
    scroll::blit_cells(m, t, L::BARRIER_WRECK_CELLS);
    m.spend(4 + JSR);
    sound::play(m, L::SND_BREAK);
    for b in L::BARRIER_WRECK_BLITS {
        m.spend(20 + JSR);
        layer::blit(m, b);
    }
    let (h, dx, dy) = L::GATEHOUSE;
    m.spend(16 + JSR + JSR + 16);
    child(m, t, h, dx, dy);
    m.spend(20 + JSR);
    anim::start(m, t, L::BARRIER_WRECK_SCRIPT);
    m.write_u8(t + u32::from(L::WATCH_FLAG), L::WATCH_DONE);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    m.spend(12 + 16 + 16 + 16 + 12);
    set_handler(m, t, L::BARRIER_WRECK_LOOP);
    barrier_wreck_loop(m)
}

/// Original: `Prop_BarrierWreck_04e74c+$96`.
pub fn barrier_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    off_left(m, t)
}

/// Barrier post. Original: `Prop_BarrierPost_04ed90`.
pub fn post(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    anim::alloc_entry(m, t, L::POST_GFX);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::FIELD_38, 0);
    anim::start(m, t, L::POST_SCRIPT);
    set_handler(m, t, L::POST_LOOP);
    post_loop(m)
}

/// Disappears with the barrier's wreck. Original:
/// `Prop_BarrierPost_04ed90+$28`.
pub fn post_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let gone = owner_signal(m, t) == L::SIGNAL_WRECKED;
    leave_if(m, gone)
}

/// Barrier light: margin, health and script. Original:
/// `Prop_BarrierLight_04ee0a`.
pub fn light(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    m.write_u16(t + L::MARGIN, L::LIGHT_MARGIN);
    m.write_u16(t + L::HP, L::LIGHT_HP);
    anim::start(m, t, L::LIGHT_SCRIPT);
    set8(m, t + L::FLAGS, L::FLAGS_SOLID);
    set_handler(m, t, L::LIGHT_LOOP);
    light_loop(m)
}

/// With the barrier wrecked, erases its gap and goes.
fn light_gone(m: &mut impl Machine) -> Flow {
    layer::blit(m, L::LIGHT_GONE_BLIT);
    m.spend(BRA + JMP_ABS);
    tasks::finish(m)
}

/// Breaks by hits (or at once with an attack of type `HIT_KIND_SMASH`) and
/// paints its wreck. Original: `Prop_BarrierLight_04ee0a+$24`.
pub fn light_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let gone = owner_signal(m, t) == L::SIGNAL_WRECKED;
    if taken(m, gone, 20 + JSR) {
        return light_gone(m);
    }
    m.spend(16);
    let smash = m.read_u8(t + L::HIT_KIND) == L::HIT_KIND_SMASH;
    let broken = branch(m, smash) || {
        m.spend(16 + 16);
        hit_flash(m, t);
        let dead = fort::dead(m, t);
        !branch(m, !dead)
    };
    if broken {
        m.spend(16);
        clear8(m, t + L::FLAGS_13, L::HIT_FLASH);
        for b in L::LIGHT_WRECK_BLITS {
            m.spend(20 + JSR);
            layer::blit(m, b);
        }
        m.spend(16 + 12);
        set_handler(m, t, L::LIGHT_WRECK);
    }
    off_left(m, t)
}

/// Broken light: no hit box. Original: `Prop_BarrierLightWreck_04eeca`.
pub fn light_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    set_handler(m, t, L::LIGHT_WRECK_LOOP);
    light_wreck_loop(m)
}

/// Original: `Prop_BarrierLightWreck_04eeca+$E`.
pub fn light_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let gone = owner_signal(m, t) == L::SIGNAL_WRECKED;
    if taken(m, gone, 20 + JSR) {
        return light_gone(m);
    }
    off_left(m, t)
}

/// Part: starts at its first piece with health. Original:
/// `Prop_BlitSequence_04f1f4`.
pub fn sequence(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u8(t + L::SIGNAL, 0);
    m.write_u16(t + L::HP, L::PIECE_HP);
    set_handler(m, t, L::SEQUENCE_LOOP);
    sequence_loop(m)
}

/// Each round of hits paints the next piece; when the list ends, or if the
/// whole parent has broken, gives it its bit and goes. Original:
/// `Prop_BlitSequence_04f1f4+$12`.
pub fn sequence_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let stop = owner_signal(m, t) == L::SIGNAL_BROKEN;
    let done = branch(m, stop) || {
        m.spend(48 + 16);
        platforms::move_with_scene(m, t);
        anim::step(m, t);
        hit_flash(m, t);
        let dead = fort::dead(m, t);
        taken(m, dead, 92) && {
            m.write_u16(t + L::HP, L::PIECE_HP);
            clear8(m, t + L::FLAGS_13, L::DEAD);
            let k = m.read_u8(t + L::SIGNAL);
            let b = m.read_u32(t + L::BLITS + u32::from(k) * 4);
            layer::blit(m, b);
            m.spend(12 + 12 + 8 + 10 + 18 + 8);
            let k = k.wrapping_add(1);
            m.write_u8(t + L::SIGNAL, k);
            let more = m.read_u32(t + L::BLITS + u32::from(k) * 4) != L::NO_BLIT;
            !branch(m, more)
        }
    };
    if done {
        m.spend(50 + 8);
        let bit = m.read_u8(t + L::STATE);
        let o = m.read_u32(t + L::OWNER);
        set8(m, o + L::STATE, bit);
        return tasks::finish(m);
    }
    off_left(m, t)
}

/// Scene, script and hit sound. Returns whether it is dead.
fn take_hits(m: &mut impl Machine, t: u32) -> bool {
    m.spend(48 + 16);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hit_flash(m, t);
    fort::dead(m, t)
}

/// From screen coordinates (`x`, `y` downwards) to world ones. Original:
/// `$044022`.
pub fn from_screen(m: &mut impl Memory, x: u16, y: u16) -> (u16, u16) {
    m.spend(60);
    let wx = x.wrapping_sub(m.read_u16(L::SCREEN_ORIGIN.0));
    let wy = L::SCREEN_HEIGHT.wrapping_add(m.read_u16(L::SCREEN_ORIGIN.1)).wrapping_sub(y);
    (wx, wy)
}

/// From world to screen coordinates (inverse of [`from_screen`]). Original:
/// `Coord_LocalToScreen_04400E`.
pub fn to_screen(m: &mut impl Memory, x: u16, y: u16) -> (u16, u16) {
    m.spend(60);
    let sx = x.wrapping_add(m.read_u16(L::SCREEN_ORIGIN.0));
    let sy = y.wrapping_neg().wrapping_add(L::SCREEN_HEIGHT).wrapping_add(m.read_u16(L::SCREEN_ORIGIN.1));
    (sx, sy)
}

/// Blocker: box the players bump into until its parent gives the `until`
/// signal. Original: `Prop_GatehouseBlocker_04eae8`,
/// `Prop_FortressBlocker_04edda`.
pub fn blocker(m: &mut impl Machine, b: &L::Blocker) -> Flow {
    let t = m.task_register();
    m.spend(44);
    m.write_u32(t + L::CONTACT_BOX, b.contact_box);
    set_handler(m, t, b.run);
    blocker_run(m, b)
}

/// Original: `Prop_GatehouseBlocker_04eae8+$E`, `Prop_FortressBlocker_04edda+$E`.
pub fn blocker_run(m: &mut impl Machine, b: &L::Blocker) -> Flow {
    let t = m.task_register();
    m.spend(64);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let gone = owner_signal(m, t) == b.until;
    leave_if(m, gone)
}

/// Gatehouse: the blocker; waits for the camera. Original:
/// `Prop_Gatehouse_04e7fe`.
pub fn gatehouse(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    platforms::move_with_scene(m, t);
    let (h, dx, dy) = L::GATEHOUSE_BLOCKER;
    child(m, t, h, dx, dy);
    set_handler(m, t, L::GATEHOUSE_WAIT);
    gatehouse_wait(m)
}

/// When the camera arrives it is placed at its fixed position and sets
/// everything up: rubble, graphic, health, its eight parts, roof, door, script,
/// event list and its painted piece. Original: `Prop_Gatehouse_04e7fe+$22`.
pub fn gatehouse_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let near = m.read_u16(L::CAMERA_X) as i16 > L::GATEHOUSE_WAKE_X;
    if !branch(m, near) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(616);
    let (x, y) = from_screen(m, L::GATEHOUSE_AT.0, L::GATEHOUSE_AT.1);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::SIGNAL, 0);
    let (h, dx, dy) = L::BOUNCER;
    child(m, t, h, dx, dy);
    anim::alloc_entry(m, t, L::BARRIER_GFX);
    m.write_u16(t + L::MARGIN, L::GATEHOUSE_MARGIN);
    m.write_u16(t + L::HP, L::GATEHOUSE_HP);
    set8(m, t + L::FLAGS, L::FLAGS_SOLID);
    m.write_u16(t + L::FIELD_38, L::GATEHOUSE_FIELD_38);
    for p in &L::GATEHOUSE_PIECES {
        blit_piece(m, t, p);
    }
    for h in [L::GATEHOUSE_ROOF, L::GATEHOUSE_DOOR] {
        child(m, t, h, 0, 0);
    }
    anim::start(m, t, L::GATEHOUSE_SCRIPT);
    m.write_u8(t + u32::from(L::WATCH_FLAG), 0);
    events::spawn_watch(m, L::GATEHOUSE_WATCH, L::WATCH_FLAG);
    platforms::move_with_scene(m, t);
    scroll::blit_cells(m, t, L::GATEHOUSE_CELLS);
    set_handler(m, t, L::GATEHOUSE_LOOP);
    gatehouse_loop(m)
}

/// Takes hits; out of health, or with all eight parts broken, tells its
/// children, drops pieces and becomes damaged. Original:
/// `Prop_Gatehouse_04e7fe+$114`.
pub fn gatehouse_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dead = take_hits(m, t);
    let broken = if taken(m, dead, 26) {
        clear8(m, t + L::FLAGS_13, L::DEAD);
        true
    } else {
        m.spend(16);
        m.read_u8(t + L::STATE) == L::GATEHOUSE_ALL
    };
    if !dead {
        branch(m, !broken);
    }
    if broken {
        m.spend(148);
        m.write_u8(t + L::SIGNAL, L::SIGNAL_BROKEN);
        barrier_debris(m, t);
        set_handler(m, t, L::GATEHOUSE_DAMAGED);
    }
    off_left(m, t)
}

/// The eight pieces of the damaged gatehouse. Original:
/// `Gatehouse_BlitDamaged_0501d8`.
pub fn gatehouse_blit_damaged(m: &mut impl Memory) {
    for b in L::GATEHOUSE_DAMAGED_BLITS {
        m.spend(20 + 16);
        layer::blit(m, b);
    }
    m.spend(16);
}

/// Damaged: sound, new health, its pieces and its script. Original:
/// `Prop_GatehouseDamaged_04e998`.
pub fn gatehouse_damaged(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    sound::play(m, L::SND_PILLAR);
    m.write_u16(t + L::HP, L::GATEHOUSE_HP);
    clear8(m, t + L::FLAGS_13, L::DEAD);
    m.spend(12 + 16 + JSR);
    gatehouse_blit_damaged(m);
    m.spend(20 + JSR);
    anim::start(m, t, L::GATEHOUSE_DAMAGED_SCRIPT);
    m.spend(16 + 12);
    set_handler(m, t, L::GATEHOUSE_DAMAGED_LOOP);
    gatehouse_damaged_loop(m)
}

/// Second round: when it breaks drops pieces, tells its children and stops
/// player control. Original: `Prop_GatehouseDamaged_04e998+$2C`.
pub fn gatehouse_damaged_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dead = take_hits(m, t);
    if taken(m, dead, 164) {
        barrier_debris(m, t);
        m.write_u8(t + L::SIGNAL, L::SIGNAL_WRECKED);
        m.write_u8(L::SCRIPTED_PAD, 1);
        set_handler(m, t, L::GATEHOUSE_WRECK);
    }
    off_left(m, t)
}

/// Wreck: points, gives control back, its painted pieces and the fortress that
/// appears behind. Original: `Prop_GatehouseWreck_04ea3e`.
pub fn gatehouse_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    score::award_attacker(m, t, L::GATEHOUSE_POINTS);
    m.write_u8(L::EDGE_ENABLE, L::EDGE_AFTER_GATEHOUSE);
    m.write_u8(L::SCRIPTED_PAD, 0);
    m.spend(16 + 16 + JSR);
    platforms::move_with_scene(m, t);
    m.spend(20 + JSR);
    scroll::blit_cells(m, t, L::GATEHOUSE_WRECK_CELLS[0]);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    m.spend(16 + 16 + 4 + JSR);
    sound::play(m, L::SND_BREAK);
    m.spend(20 + JSR);
    scroll::blit_cells(m, t, L::GATEHOUSE_WRECK_CELLS[1]);
    for b in L::GATEHOUSE_WRECK_BLITS {
        m.spend(20 + JSR);
        layer::blit(m, b);
    }
    let (h, dx, dy) = L::FORTRESS;
    m.spend(16 + JSR + JSR + 16);
    child(m, t, h, dx, dy);
    m.spend(20 + JSR);
    anim::start(m, t, L::GATEHOUSE_WRECK_SCRIPT);
    m.write_u8(t + u32::from(L::WATCH_FLAG), L::WATCH_DONE);
    m.spend(12 + 16 + 12);
    set_handler(m, t, L::GATEHOUSE_WRECK_LOOP);
    gatehouse_wreck_loop(m)
}

/// Original: `Prop_GatehouseWreck_04ea3e+$8E`.
pub fn gatehouse_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    off_left(m, t)
}

/// Gatehouse roof. Original: `Prop_GatehouseRoof_04ef0a`.
pub fn roof(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    anim::alloc_entry(m, t, L::POST_GFX);
    m.write_u16(t + L::MARGIN, L::ROOF_MARGIN);
    m.write_u16(t + L::HP, L::ROOF_HP);
    anim::start(m, t, L::ROOF_SCRIPT);
    m.write_u16(t + L::FIELD_38, L::ROOF_FIELD_38);
    set_handler(m, t, L::ROOF_LOOP);
    roof_loop(m)
}

/// Breaks by hits or when the whole gatehouse breaks. Original:
/// `Prop_GatehouseRoof_04ef0a+$2E`.
pub fn roof_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let gone = owner_signal(m, t) == L::SIGNAL_BROKEN;
    let broken = taken(m, gone, 10) || {
        m.spend(16 + 16);
        hit_flash(m, t);
        let dead = fort::dead(m, t);
        taken(m, dead, 16) && {
            clear8(m, t + L::FLAGS_13, L::DEAD);
            true
        }
    };
    if broken {
        m.spend(20 + JSR);
        layer::blit(m, L::ROOF_WRECK_BLIT);
        m.spend(16 + 12);
        set_handler(m, t, L::ROOF_WRECK);
    }
    off_left(m, t)
}

/// Broken roof. Original: `Prop_GatehouseRoofWreck_04efa2`.
pub fn roof_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    anim::start(m, t, L::ROOF_WRECK_SCRIPT);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    set_handler(m, t, L::ROOF_WRECK_LOOP);
    roof_wreck_loop(m)
}

/// Original: `Prop_GatehouseRoofWreck_04efa2+$1A`.
pub fn roof_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let gone = owner_signal(m, t) == L::SIGNAL_WRECKED;
    if branch(m, gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    off_left(m, t)
}

/// Gatehouse door. Original: `Prop_GatehouseDoor_04efe6`.
pub fn door(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    anim::alloc_entry(m, t, L::BARRIER_GFX);
    anim::start(m, t, L::DOOR_SCRIPT);
    set8(m, t + L::FLAGS, L::FLAGS_SOLID);
    m.write_u16(t + L::FIELD_38, L::ROOF_FIELD_38);
    set_handler(m, t, L::DOOR_LOOP);
    post_loop(m)
}

/// Ground probe leaving the registers like the original (`$027EBA`). Returns
/// whether it is airborne.
fn probe(m: &mut impl Machine, t: u32) -> bool {
    let mut r = m.regs();
    let f = collision::probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16));
    r.a[1] = f.hit.unwrap_or(f.record);
    r.d[3] = (r.d[3] & 0xFFFF_0000) | u32::from(f.at.0);
    r.d[4] = (r.d[4] & 0xFFFF_0000) | u32::from(f.at.1);
    m.set_regs(r);
    f.in_air
}

/// Out of view (with its margins): removed.
fn bouncer_cull(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(36);
    let out = items::out_of_view(m, t, Some(L::BOUNCER_MARGINS));
    leave_if(m, out)
}

/// Sometimes (when random with `mask` gives 0) changes animation.
fn bouncer_chance(m: &mut impl Memory, mask: u16) -> bool {
    rng::next(m).0 & mask == 0
}

/// Bouncing rubble: settles, graphic, full scale, still, and its script.
/// Original: `Debris_Bouncer_04f5be`.
pub fn bouncer(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    collision::snap_to_ground(m, t);
    anim::alloc_entry(m, t, L::BOUNCER_GFX);
    m.write_u8(t + L::SCALE.0, L::FULL_SCALE);
    m.write_u8(t + L::SCALE.1, L::FULL_SCALE);
    m.write_u8(t + L::FACING, 0);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::FIELD_38, 0);
    anim::start(m, t, L::BOUNCER_SCRIPT);
    set_handler(m, t, L::BOUNCER_LOOP);
    bouncer_loop(m)
}

/// Still on the ground; jumps if it loses the ground. Original:
/// `Debris_Bouncer_04f5be+$40`.
pub fn bouncer_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 24);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = probe(m, t);
    when(m, t, go, L::BOUNCER_HOP);
    let twitch = bouncer_chance(m, L::BOUNCER_IDLE_CHANCE);
    if taken(m, twitch, 36) {
        anim::start(m, t, L::BOUNCER_TWITCH_SCRIPT);
    }
    bouncer_cull(m, t)
}

/// Jump upwards. Original: `Debris_BouncerHop_04f64c`.
pub fn bouncer_hop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::VEL_Y, L::BOUNCER_HOP_VY);
    anim::start(m, t, L::BOUNCER_HOP_SCRIPT);
    set_handler(m, t, L::BOUNCER_HOP_LOOP);
    bouncer_hop_loop(m)
}

/// Falls until it touches ground, then rolls. Original:
/// `Debris_BouncerHop_04f64c+$18`.
pub fn bouncer_hop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 16);
    let go = collision::fall(m, t);
    when(m, t, go, L::BOUNCER_ROLL);
    anim::step(m, t);
    bouncer_cull(m, t)
}

/// Original: `Debris_BouncerRoll_04f692`.
pub fn bouncer_roll(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80 + 28);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_X, L::BOUNCER_ROLL_VX);
    anim::start(m, t, L::BOUNCER_SCRIPT);
    let left = m.read_u8(t + L::FACING) & 1 == 0;
    if taken(m, left, 36) {
        anim::start(m, t, L::BOUNCER_TWITCH_SCRIPT);
    }
    set_handler(m, t, L::BOUNCER_ROLL_LOOP);
    bouncer_roll_loop(m)
}

/// Without ground, or now and then, jumps again. Original:
/// `Debris_BouncerRoll_04f692+$34`.
pub fn bouncer_roll_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 24);
    let mut r = m.regs();
    r.a[5] = L::SCRATCH_BASE;
    m.set_regs(r);
    player_ground::move_ground(m, t);
    anim::step(m, t);
    let go = probe(m, t);
    when(m, t, go, L::BOUNCER_HOP);
    let go = bouncer_chance(m, L::BOUNCER_ROLL_CHANCE);
    when(m, t, go, L::BOUNCER_HOP);
    bouncer_cull(m, t)
}

/// Script of phase `phase` in `table` (if the entry is not empty).
fn phase_script(m: &mut impl Memory, t: u32, table: u32, phase: u16) {
    let s = m.read_u32(table + u32::from(phase & L::PHASE_MASK) * 4);
    if taken(m, s != L::NO_SCRIPT, 16) {
        anim::start(m, t, s);
    }
}

/// Fortress: its fixed place, the turret, graphic and the first phase's script;
/// waits for the camera. Original: `Prop_Fortress_04eb18`.
pub fn fortress(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(242 + 44);
    let (x, y) = from_screen(m, L::FORTRESS_AT.0, L::FORTRESS_AT.1);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::SIGNAL, 0);
    let (h, dx, dy) = L::FORTRESS_TURRET;
    child(m, t, h, dx, dy);
    anim::alloc_entry(m, t, L::FORTRESS_GFX);
    m.write_u16(t + L::PHASE, 0);
    phase_script(m, t, L::FORTRESS_PHASE_SCRIPTS, 0);
    set_handler(m, t, L::FORTRESS_WAIT);
    Flow::Return
}

/// Follows the scene until on screen; the script only advances once it is near.
/// Original: `Prop_FortressWaitScroll_04eb94`.
pub fn fortress_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let near = m.read_u16(t + L::X) as i16 <= L::FORTRESS_WAKE_X;
    if branch(m, near) {
        return fortress_active(m);
    }
    m.write_u8(L::EDGE_ENABLE, 0);
    platforms::move_with_scene(m, t);
    m.spend(48 + 16);
    let near = m.read_u16(t + L::X) as i16 <= L::FORTRESS_STEP_X;
    if taken(m, near, 16) {
        anim::step(m, t);
    }
    Flow::Return
}

/// Can now be hit: margin, health by difficulty, its five parts, its event list
/// and the blocker. Original: `Prop_FortressActive_04ebbc`.
pub fn fortress_active(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(312);
    m.write_u16(t + L::MARGIN, L::FORTRESS_MARGIN);
    let hp = soldier::by_difficulty(m, t, L::FORTRESS_HP);
    m.write_u16(t + L::HP, hp);
    set8(m, t + L::FLAGS, L::FLAGS_SOLID);
    m.write_u16(t + L::FIELD_38, L::FORTRESS_FIELD_38);
    for p in &L::FORTRESS_PIECES {
        blit_piece(m, t, p);
    }
    m.write_u8(t + u32::from(L::WATCH_FLAG), 0);
    events::spawn_watch(m, L::FORTRESS_WATCH, L::WATCH_FLAG);
    let (h, dx, dy) = L::FORTRESS_BLOCKER;
    child(m, t, h, dx, dy);
    set_handler(m, t, L::FORTRESS_LOOP);
    fortress_loop(m)
}

/// Takes hits; each time it runs out of health it changes phase (new script and
/// health). On the third, or with all five parts broken, tells its children,
/// drops pieces and becomes a wreck. Original:
/// `Prop_FortressActive_04ebbc+$68`.
pub fn fortress_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    m.write_u8(L::EDGE_ENABLE, 0);
    let mut broken = false;
    let dead = take_hits(m, t);
    if taken(m, dead, 86 + 64) {
        clear8(m, t + L::FLAGS_13, L::DEAD);
        let phase = m.read_u16(t + L::PHASE).wrapping_add(1);
        m.write_u16(t + L::PHASE, phase);
        phase_script(m, t, L::FORTRESS_PHASE_SCRIPTS, phase);
        let hp = soldier::by_difficulty(m, t, L::FORTRESS_HP);
        m.write_u16(t + L::HP, hp);
        broken = taken(m, phase as i16 >= i16::from(L::FORTRESS_PHASES), 22);
    }
    if !broken {
        m.spend(16);
        let all = m.read_u8(t + L::STATE) == L::FORTRESS_ALL;
        broken = taken(m, all, 12);
    }
    if broken {
        // With the `jsr` to `$0434DC`, which is just an `rts`.
        m.spend(152 + 16);
        m.write_u8(t + L::SIGNAL, L::SIGNAL_BROKEN);
        barrier_debris(m, t);
        set_handler(m, t, L::FORTRESS_WRECK);
    }
    off_left(m, t)
}

/// Wreck: points, the next section, its painted pieces, no hit box, the rumble
/// and the wreck script. Original: `Prop_FortressWreck_04ed00`.
pub fn fortress_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    score::award_attacker(m, t, L::FORTRESS_POINTS);
    m.spend(20 + JSR);
    tasks::spawn(m, L::FORTRESS_NEXT, t);
    m.spend(JSR);
    platforms::move_with_scene(m, t);
    for c in L::FORTRESS_WRECK_CELLS {
        m.spend(20 + JSR);
        scroll::blit_cells(m, t, c);
    }
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    m.spend(16 + 16 + 4 + JSR);
    sound::play(m, L::SND_FORTRESS);
    for b in L::FORTRESS_WRECK_BLITS {
        m.spend(20 + JSR);
        layer::blit(m, b);
    }
    m.spend(20 + JSR);
    anim::start(m, t, L::FORTRESS_WRECK_SCRIPT);
    m.write_u8(t + u32::from(L::WATCH_FLAG), L::WATCH_DONE);
    m.spend(12 + 16 + 12);
    set_handler(m, t, L::FORTRESS_WRECK_LOOP);
    fortress_wreck_loop(m)
}

/// Original: `Prop_FortressWreck_04ed00+$74`.
pub fn fortress_wreck_loop(m: &mut impl Machine) -> Flow {
    barrier_wreck_loop(m)
}

/// Turret mount. Original: `Prop_FortressTurretMount_04f030`.
pub fn mount(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    anim::alloc_entry(m, t, L::MOUNT_GFX);
    m.write_u16(t + L::MARGIN, L::MOUNT_MARGIN);
    anim::start(m, t, L::MOUNT_SCRIPT);
    m.write_u16(t + L::FIELD_38, L::MOUNT_FIELD_38);
    set_handler(m, t, L::MOUNT_LOOP);
    mount_loop(m)
}

/// Follows the scene (animates only once the camera has advanced); when the
/// fortress breaks drops pieces and falls. Original:
/// `Prop_FortressTurretMount_04f030+$28`.
pub fn mount_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 32);
    platforms::move_with_scene(m, t);
    let step = m.read_u16(L::CAMERA_X) as i16 >= L::MOUNT_STEP_CAMERA;
    if taken(m, step, 16) {
        anim::step(m, t);
    }
    let fall = owner_signal(m, t) == L::SIGNAL_BROKEN;
    if taken(m, fall, 100) {
        for d in L::MOUNT_DEBRIS {
            spawner::install(m, t, d);
        }
        set_handler(m, t, L::MOUNT_FALL);
    }
    off_left(m, t)
}

/// Original: `Prop_FortressTurretMountFall_04f0b0`.
pub fn mount_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    anim::start(m, t, L::MOUNT_FALL_SCRIPT);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y_2E, L::MOUNT_FALL_VY);
    set_handler(m, t, L::MOUNT_FALL_LOOP);
    mount_fall_loop(m)
}

/// Falls; below ground level sounds, sets off three blasts (two of them higher)
/// and is removed. Original: `Prop_FortressTurretMountFall_04f0b0+$1E`.
pub fn mount_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
    let high = m.read_u16(t + L::Y) as i16 > L::MOUNT_FLOOR_Y;
    if branch(m, high) {
        return off_left(m, t);
    }
    m.spend(186 + 8);
    sound::play(m, L::SND_BREAK);
    add16(m, t + L::Y, L::MOUNT_BLAST_DY.wrapping_neg());
    let [a, b, c] = L::BARRIER_DEBRIS;
    for d in [a, b] {
        let s = spawner::install(m, t, d);
        add16(m, s + L::Y, L::MOUNT_BLAST_DY);
    }
    spawner::install(m, t, c);
    tasks::finish(m)
}

/// Fortress side. Original: `Prop_FortressSide_04f138`.
pub fn side(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    anim::alloc_entry(m, t, L::SIDE_GFX);
    m.write_u16(t + L::MARGIN, L::SIDE_MARGIN);
    add16(m, t + L::X, L::SIDE_DX);
    m.write_u16(t + L::FIELD_38, 0);
    set_handler(m, t, L::SIDE_LOOP);
    side_loop(m)
}

/// Runs the script of the fortress's phase; when the fortress breaks paints its
/// wreck, drops pieces and is removed. Original:
/// `Prop_FortressSide_04f138+$28`.
pub fn side_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let o = m.read_u32(t + L::OWNER);
    let broken = m.read_u8(o + L::SIGNAL) == L::SIGNAL_BROKEN;
    if taken(m, broken, 170 + 8) {
        scroll::blit_cells(m, t, L::SIDE_WRECK_CELLS);
        add16(m, t + L::X, L::SIDE_WRECK_DX.wrapping_neg());
        for d in L::SIDE_DEBRIS {
            spawner::install(m, t, d);
        }
        return tasks::finish(m);
    }
    m.spend(58 + 16);
    let phase = m.read_u16(o + L::PHASE);
    phase_script(m, t, L::SIDE_PHASE_SCRIPTS, phase);
    let near = m.read_u16(t + L::X) as i16 <= L::SIDE_STEP_X;
    if taken(m, near, 16) {
        anim::step(m, t);
    }
    off_left(m, t)
}

#[cfg(test)]
mod tests {
    use crate::layout::fortress as L;

    /// The four parts with a bit cover exactly `ALL_PIECES`, without repeats,
    /// and no piece list overwrites the end mark (they fit before `+$7C`).
    #[test]
    fn barrier_pieces_cover_all_bits() {
        let mut seen = 0u8;
        for p in &L::BARRIER_PIECES {
            assert_eq!(seen & p.bit, 0);
            seen |= p.bit;
            assert!(!p.blits.is_empty() && p.blits.len() <= 2);
            assert!(p.blits.iter().all(|&b| b != L::NO_BLIT));
        }
        assert_eq!(seen, L::ALL_PIECES);
    }
}

/// Marks as ground (value 1) a row of 48 collision cells across the screen, at
/// height $F0. Original: `Blit_Loop48Iters_05026C`.
pub fn floor_row(m: &mut impl Memory) {
    m.spend(34 + 24);
    let (x, y) = from_screen(m, L::FLOOR_ROW_AT.0, L::FLOOR_ROW_AT.1);
    for i in 0..L::FLOOR_ROW_CELLS {
        let xi = x.wrapping_add(i.wrapping_mul(L::FLOOR_ROW_STEP));
        scroll::set_cell(m, xi, y, L::FLOOR_ROW_VALUE);
        m.spend(68);
        branch(m, i + 1 < L::FLOOR_ROW_CELLS);
    }
}

/// [`floor_row`] through the `jsr`/`rts` of `$052796`.
pub fn floor_row_call(m: &mut impl Memory) {
    m.spend(32);
    floor_row(m);
}
