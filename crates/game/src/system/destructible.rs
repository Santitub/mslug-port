//! Destructible scenery: placed from its spawn record, moves with the scene
//! and, on each hit or when out of health, drops rubble, gives points to the
//! attacker and goes to its next stage; removed when it leaves on the left.
//!
//! - Wall: two stages; each hit drops a piece of rubble and gives
//!   `WALL_POINTS`.
//! - Rubble: jumps at random from the impact point (the scenery's `+$54/+$56`),
//!   with gravity, and fades after a few frames.
//! - Thrown pieces: leave at twice the speed of the attack and bounce leaving a
//!   small explosion.
//!
//! - Large (with a cornice on top) and explosive (when it blows up it damages
//!   with its attack list): each hit sets off a small explosion at the impact
//!   point; out of health, debris and wreck.
//! - Fire trap: a flame with its base which sets on fire whatever it reaches
//!   (or a player): the fire follows the victim releasing smoke and, if out of
//!   health, throws them into the air.
//! - Sign: breaks in one hit (points), falls and leaves its wreck.
//! - Two-stage breakable: on a class 2 hit (or out of health) drops 1 to 4
//!   items (only in the first stage) and debris, and changes stage.
//!
//! Original: `asm/props/destructible_0527ba.s` (`Prop_Breakable2Stage_0527ba`,
//! `Prop_OneShotAnim_0528bc`, `Prop_Sign_052902`, `Prop_SignBroken_052986`,
//! `Prop_SignWreck_0529ca`, `PropDrop_Item_053768`, `Prop_Wall_052a26`,
//! `Prop_Large_052b8a`, `Prop_LargeWreck_052ca0`, `Prop_Explosive_052cea`,
//! `Prop_ExplosiveWreck_052dce`, `Prop_Indestructible_053964`,
//! `Prop_HouseVariants_052e20`, `Prop_HutVariants_0530cc`,
//! `Prop_WallStage2_052af4`, `PropDebris_ChunkAlt_05379c`,
//! `PropDebris_Chunk_0537ea`, `PropDebris_FlyingAlt_053886`,
//! `PropDebris_Flying_053894`) and `Prop_RunDebrisScriptByPhase_053e78`,
//! `Prop_PickRandomItemPtr_053e9c`, `Prop_RunDebrisScriptByPrio_053eba`,
//! `Prop_IndestructibleChild_0539f0`, `Prop_PickSpriteByVictimDir_053d80`,
//! `Prop_SyncSpriteWithParent_053dca`, `Prop_PlayBreakMusicByPhase_053e0c`
//! (`asm/props/helpers_0539f0.s`).

use crate::cycles::{branch, BRANCH_NOT_TAKEN};
use super::{anim, contact, events, fort, hits, items, layer, manual_icons, motion, platforms, rng, score, scroll, slug, sound, spawner, tasks};
use crate::layout::{destructible as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn clear_flag(m: &mut impl Memory, t: u32, bit: u8) {
    let f = m.read_u8(t + L::FLAGS2);
    m.write_u8(t + L::FLAGS2, f & !bit);
}

/// Moves with the scene and animates.
fn scene_step(m: &mut impl Machine, t: u32) {
    platforms::move_with_scene(m, t);
    anim::step(m, t);
}

/// Common end: removed if `out`, otherwise returns.
fn leave(m: &mut impl Machine, out: bool) -> Flow {
    if !branch(m, !out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Common setup: spawn record, graphics, margin, size, no orientation, health.
fn place(m: &mut impl Machine, t: u32, gfx: u16, margin: u16, hp: u16) {
    let rec = m.read_u32(t + L::REC_PTR);
    fort::place_from_record(m, t, rec);
    anim::alloc_entry(m, t, gfx);
    m.write_u16(t + L::MARGIN, margin);
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    m.write_u8(t + L::FACING, 0);
    m.write_u16(t + L::HP, hp);
}

/// Random script of the four in `ITEM_SCRIPTS`. Original:
/// `Prop_PickRandomItemPtr_053e9c`.
pub fn random_script(m: &mut impl Memory, t: u32) {
    m.spend(100);
    let (k, _) = rng::masked(m, 3);
    let s = m.read_u32(L::ITEM_SCRIPTS + u32::from(k) * 4);
    anim::start(m, t, s);
}

/// Runs paint command `cmd` (with `a2` as in the original).
fn blit(m: &mut impl Machine, cmd: u32) {
    let mut r = m.regs();
    r.a[2] = cmd;
    m.set_regs(r);
    layer::blit(m, cmd);
}

fn prio(m: &mut impl Memory, t: u32) -> u16 {
    m.read_u16(t + L::PRIO)
}

/// Debris by priority (`+$38` 0 or 6 = list A). Original:
/// `Prop_RunDebrisScriptByPrio_053eba`.
pub fn debris_by_prio(m: &mut impl Memory, t: u32) -> u32 {
    let p = prio(m, t);
    m.spend(36 + 32);
    let a = branch(m, p == 0) || {
        m.spend(16);
        branch(m, p == 6)
    };
    let list = if a {
        L::DEBRIS_A
    } else {
        m.spend(20);
        L::DEBRIS_B
    };
    spawner::install(m, t, list)
}

/// Paints the remains of the current stage (`+$21`) by priority. Original:
/// `Prop_RunDebrisScriptByPhase_053e78`.
pub fn debris_by_phase(m: &mut impl Machine, t: u32) {
    m.spend(114);
    let k = (u16::from(m.read_u8(t + L::PHASE)) << 2).wrapping_add(prio(m, t) << 4);
    let cmd = m.read_u32(L::PHASE_BLITS.wrapping_add(k as i16 as u32));
    blit(m, cmd);
    m.spend(16);
}

/// Original: `Prop_Breakable2Stage_0527ba`.
pub fn breakable(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120 + 28);
    let rec = m.read_u32(t + L::REC_PTR);
    fort::place_from_record(m, t, rec);
    m.write_u16(t + L::MARGIN, L::BREAKABLE_MARGIN);
    m.write_u16(t + L::HP, L::BREAKABLE_HP);
    m.write_u8(t + L::PHASE, 0);
    anim::start(m, t, L::S_BREAKABLE);
    let p = prio(m, t);
    let plain = branch(m, p == 0) || {
        m.spend(16);
        branch(m, p == 6)
    };
    if !plain {
        m.spend(36);
        anim::start(m, t, L::S_BREAKABLE_B);
    }
    set_handler(m, t, L::BREAKABLE_LOOP);
    breakable_loop(m)
}

/// Original: `Prop_Breakable2Stage_0527ba+$4E`.
pub fn breakable_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let mut broke = false;
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(68);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear_flag(m, t, L::HIT);
        let class = m.read_u8(t + L::ATTACK_CLASS);
        if !branch(m, class != L::BREAK_CLASS) {
            m.spend(22);
            m.write_u8(t + L::PHASE, 1);
            broke = true;
        }
    }
    if !broke {
        m.spend(16);
        let dead = fort::dead(m, t);
        broke = !branch(m, !dead);
    }
    if broke {
        m.spend(44);
        clear_flag(m, t, L::DEAD);
        m.write_u16(t + L::HP, L::BREAKABLE_HP2);
        let phase = m.read_u8(t + L::PHASE);
        if !branch(m, phase != 1) {
            m.spend(56);
            sound::play(m, L::SND_BREAKABLE);
            let (n, _) = rng::masked(m, 3);
            m.write_u16(t + L::TIMER, n + 1);
            loop {
                m.spend(60);
                let c = tasks::spawn(m, L::ITEM_DROP, t);
                fort::place_child(m, t, c);
                let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
                m.write_u16(t + L::TIMER, n);
                if !branch(m, n != 0) {
                    break;
                }
            }
        }
        m.spend(16);
        debris_by_prio(m, t);
        m.spend(16);
        debris_by_phase(m, t);
        m.spend(28);
        let ph = m.read_u8(t + L::PHASE).wrapping_add(1);
        m.write_u8(t + L::PHASE, ph);
        if branch(m, ph == 2) {
            m.spend(8);
            return tasks::finish(m);
        }
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Item dropped by the breakable: random script, at the impact point and with a
/// random base speed; goes on as an item at `$06DCE0`. Original:
/// `PropDrop_Item_053768`.
pub fn item_drop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    anim::alloc_entry(m, t, L::ITEM_GFX);
    random_script(m, t);
    at_impact(m, t);
    let (v, _) = rng::masked(m, L::ITEM_VX_MASK);
    m.write_u16(t + L::BASE_VX, v.wrapping_add(1));
    Flow::Goto(L::ITEM_RUN)
}

/// Loose animation that goes when it ends. Original: `Prop_OneShotAnim_0528bc`.
pub fn one_shot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    anim::alloc_entry(m, t, L::ONE_SHOT_GFX);
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    m.write_u8(t + L::FACING, 0);
    anim::start(m, t, L::S_ONE_SHOT);
    set_handler(m, t, L::ONE_SHOT_LOOP);
    one_shot_loop(m)
}

/// Original: `Prop_OneShotAnim_0528bc+$2E`.
pub fn one_shot_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    leave(m, done)
}

/// Original: `Prop_Sign_052902`.
pub fn sign(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    place(m, t, L::SIGN_GFX, L::SIGN_MARGIN, 1);
    anim::start(m, t, L::S_SIGN);
    set_handler(m, t, L::SIGN_LOOP);
    sign_loop(m)
}

/// One hit breaks it and gives `SIGN_POINTS`. Original: `Prop_Sign_052902+$44`.
pub fn sign_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(64);
        clear_flag(m, t, L::HIT);
        score::award_attacker(m, t, L::SIGN_POINTS);
        set_handler(m, t, L::SIGN_BROKEN);
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Original: `Prop_SignBroken_052986`.
pub fn sign_broken(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::SND_SIGN);
    anim::start(m, t, L::S_SIGN_FALL);
    set_handler(m, t, L::SIGN_BROKEN_LOOP);
    sign_broken_loop(m)
}

/// Original: `Prop_SignBroken_052986+$1C`.
pub fn sign_broken_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        set_handler(m, t, L::SIGN_WRECK);
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Wreck: each hit sounds and repeats its script. Original:
/// `Prop_SignWreck_0529ca`.
pub fn sign_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    clear_flag(m, t, L::HIT);
    anim::start(m, t, L::S_SIGN_WRECK);
    set_handler(m, t, L::SIGN_WRECK_LOOP);
    sign_wreck_loop(m)
}

/// Original: `Prop_SignWreck_0529ca+$18`.
pub fn sign_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 32);
    scene_step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(56);
        sound::play(m, L::SND_SIGN);
        anim::start(m, t, L::S_SIGN_WRECK);
    }
    clear_flag(m, t, L::HIT);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Hit on the wall: sound, rubble, points and hit script. The original checks
/// the hit bit right after clearing it, so `hit_script` always starts.
fn wall_hit(m: &mut impl Machine, t: u32, hit_script: u32) {
    m.spend(148 + BRANCH_NOT_TAKEN + 36);
    clear_flag(m, t, L::HIT);
    sound::play(m, L::SND_WALL_HIT);
    let k = m.read_u8(t + L::CHUNK_IDX).wrapping_add(1) & 3;
    m.write_u8(t + L::CHUNK_IDX, k);
    let (c, _) = tasks::spawn_last(m, L::CHUNK, t);
    anim::copy_sprite_pos(m, t, c);
    score::award_attacker(m, t, L::WALL_POINTS);
    anim::start(m, t, hit_script);
}

/// Original: `Prop_Wall_052a26`.
pub fn wall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    place(m, t, L::WALL_GFX, L::WALL_MARGIN, L::WALL_HP);
    anim::start(m, t, L::S_WALL);
    set_handler(m, t, L::WALL_LOOP);
    wall_loop(m)
}

/// Original: `Prop_Wall_052a26+$44`.
pub fn wall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        wall_hit(m, t, L::S_WALL_HIT);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if !branch(m, !dead) {
        m.spend(44);
        clear_flag(m, t, L::DEAD);
        set_handler(m, t, L::WALL_STAGE2);
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Second stage: another script and health again; it does not break any
/// further. Original: `Prop_WallStage2_052af4`.
pub fn wall_stage2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::HP, L::WALL_HP);
    anim::start(m, t, L::S_WALL2);
    set_handler(m, t, L::WALL_STAGE2_LOOP);
    wall_stage2_loop(m)
}

/// Original: `Prop_WallStage2_052af4+$18`.
pub fn wall_stage2_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let dead = m.read_u8(t + L::FLAGS2) & L::DEAD != 0;
    if !branch(m, dead) {
        m.spend(16);
        let hit = fort::hit_side(m, t).is_some();
        if !branch(m, !hit) {
            wall_hit(m, t, L::S_WALL2_HIT);
        }
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Small explosion at the impact point. Returns the task.
fn impact_blast(m: &mut impl Machine, t: u32) -> u32 {
    let e = tasks::spawn(m, L::SMALL_EXPLOSION, t);
    fort::place_child(m, t, e);
    for (f, src) in [(L::X, L::IMPACT_X), (L::Y, L::IMPACT_Y)] {
        let v = m.read_u16(t + src);
        m.write_u16(e + f, v);
    }
    e
}

/// Original: `Prop_Large_052b8a`.
pub fn large(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(280);
    place(m, t, L::LARGE_GFX, L::LARGE_MARGIN, L::LARGE_HP);
    m.write_u8(t + L::LEDGE_GONE, 0);
    let c = tasks::spawn(m, L::LEDGE, t);
    fort::place_child(m, t, c);
    let x = m.read_u16(c + L::X);
    m.write_u16(c + L::X, x.wrapping_add(L::LEDGE_DX));
    m.write_u8(c + L::LEDGE_P0, L::LEDGE_PARAMS.0);
    m.write_u8(c + L::LEDGE_P1, L::LEDGE_PARAMS.1);
    anim::start(m, t, L::S_LARGE);
    set_handler(m, t, L::LARGE_LOOP);
    large_loop(m)
}

/// Hits (explosion and, on odd frames, a thrown piece) and, out of health,
/// debris and wreck. Tells its cornice when it goes. Original:
/// `Prop_Large_052b8a+$6E`.
pub fn large_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(168);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear_flag(m, t, L::HIT);
        impact_blast(m, t);
        let odd = m.read_u8(L::FRAME_COUNTER) & 1 != 0;
        if !branch(m, !odd) {
            m.spend(48);
            let c = tasks::spawn(m, L::FLYING, t);
            fort::place_child(m, t, c);
        }
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if !branch(m, !dead) {
        m.spend(100);
        clear_flag(m, t, L::DEAD);
        sound::play(m, L::SND_LARGE);
        spawner::install(m, t, L::LARGE_DEBRIS);
        set_handler(m, t, L::LARGE_WRECK);
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    if !branch(m, !out) {
        m.spend(20);
        m.write_u8(t + L::LEDGE_GONE, 0xFF);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Wreck: points, no collision, and tells the cornice. Original:
/// `Prop_LargeWreck_052ca0`.
pub fn large_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    score::award_attacker(m, t, L::LARGE_POINTS);
    m.write_u32(t + L::COLLISION, L::NONE);
    m.write_u8(t + L::LEDGE_GONE, 0xFF);
    anim::start(m, t, L::S_LARGE_WRECK);
    set_handler(m, t, L::LARGE_WRECK_LOOP);
    wreck_loop(m)
}

/// Loop of the wrecks. Original: `Prop_LargeWreck_052ca0+$2C` y
/// `Prop_ExplosiveWreck_052dce+$34`.
pub fn wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Original: `Prop_Explosive_052cea`.
pub fn explosive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    place(m, t, L::EXPLOSIVE_GFX, L::EXPLOSIVE_MARGIN, L::EXPLOSIVE_HP);
    anim::start(m, t, L::S_EXPLOSIVE);
    set_handler(m, t, L::EXPLOSIVE_LOOP);
    explosive_loop(m)
}

/// Damages once with `BLAST_ATTACKS` when it blows up. Original:
/// `Prop_Explosive_052cea+$44`.
pub fn explosive_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(144);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear_flag(m, t, L::HIT);
        impact_blast(m, t);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if !branch(m, !dead) {
        m.spend(184);
        clear_flag(m, t, L::DEAD);
        sound::play(m, L::SND_EXPLOSIVE);
        spawner::install(m, t, L::LARGE_DEBRIS);
        m.write_u32(t + L::ATTACKS, L::BLAST_ATTACKS);
        slug::clear_flags13(m, t);
        slug::clear_flags13(m, t);
        hits::run_attack_list(m, t);
        set_handler(m, t, L::EXPLOSIVE_WRECK);
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Original: `Prop_ExplosiveWreck_052dce`.
pub fn explosive_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    score::award_attacker(m, t, L::EXPLOSIVE_POINTS);
    m.write_u32(t + L::ATTACKS, L::NONE);
    slug::clear_flags13(m, t);
    m.write_u32(t + L::COLLISION, L::NONE);
    anim::start(m, t, L::S_EXPLOSIVE_WRECK);
    set_handler(m, t, L::EXPLOSIVE_WRECK_LOOP);
    wreck_loop(m)
}

// ---------------------------------------------------------------------
// Cascotes
// ---------------------------------------------------------------------

/// At the owner's impact point.
fn at_impact(m: &mut impl Memory, t: u32) -> u32 {
    let o = owner(m, t);
    for (dst, src) in [(L::X, L::IMPACT_X), (L::Y, L::IMPACT_Y)] {
        let v = m.read_u16(o + src);
        m.write_u16(t + dst, v);
    }
    o
}

/// Random value `0..=mask` with its sign from bit 0.
fn random_signed(m: &mut impl Memory, mask: u16) -> u16 {
    let (v, _) = rng::masked(m, mask);
    if branch(m, v & 1 == 0) {
        return v;
    }
    m.spend(4);
    v.wrapping_neg()
}

/// Original: `PropDebris_Chunk_0537ea`.
pub fn chunk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::alloc_entry(m, t, L::CHUNK_GFX);
    at_impact(m, t);
    chunk_launch(m, t)
}

/// Original: `PropDebris_ChunkAlt_05379c` (other graphics).
pub fn chunk_alt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(30);
    anim::alloc_entry(m, t, L::CHUNK_ALT_GFX);
    chunk_launch(m, t)
}

/// Small jump: horizontal speed only. Original:
/// `PropDebris_Chunk_0537ea__L053804`.
fn chunk_launch(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(56 + 12);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::GRAVITY, L::CHUNK_GRAVITY);
    let vx = random_signed(m, L::CHUNK_VX_MASK);
    m.write_u16(t + L::VEL_X, vx);
    chunk_start(m, t)
}

/// Rubble that goes upwards. Original: `PropDebris_ChunkAlt_05379c+$E`.
pub fn chunk_up(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108 + 22);
    anim::alloc_entry(m, t, L::CHUNK_ALT_GFX);
    manual_icons::stop_motion(m, t);
    let (vy, _) = rng::masked(m, L::CHUNK_UP_VY_MASK);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::GRAVITY, L::CHUNK_GRAVITY);
    let vx = random_signed(m, L::CHUNK_UP_VX_MASK);
    m.write_u16(t + L::VEL_X, vx);
    chunk_start(m, t)
}

/// Original: `PropDebris_Chunk_0537ea__L053828`.
fn chunk_start(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(76);
    m.write_u16(t + L::TIMER, L::CHUNK_FRAMES);
    anim::start(m, t, L::S_CHUNK);
    set_handler(m, t, L::CHUNK_LOOP);
    chunk_loop(m)
}

/// Falls and, with `CHUNK_FADE_AT` frames left, starts to fade; gone out of
/// view or when the time is up. Original: `PropDebris_Chunk_0537ea+$56`.
pub fn chunk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 56);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    let n = m.read_u16(t + L::TIMER);
    if !branch(m, n != L::CHUNK_FADE_AT) {
        // With the `move.b` and `rts` of `$05E722`.
        m.spend(20 + 28);
        // `$05E722`: `move.b d0,$59(a6)`.
        m.write_u8(t + L::FADE, L::CHUNK_FADE);
    }
    anim::step(m, t);
    let out = items::out_of_view_seen(m, t, Some(L::CHUNK_MARGINS));
    if branch(m, out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(12);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    leave(m, n == 0)
}

/// Original: `PropDebris_Flying_053894`.
pub fn flying(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    anim::alloc_entry(m, t, L::FLYING_GFX);
    flying_launch(m, t)
}

/// Original: `PropDebris_FlyingAlt_053886`.
pub fn flying_alt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(30);
    anim::alloc_entry(m, t, L::FLYING_ALT_GFX);
    flying_launch(m, t)
}

/// Goes upwards (left or right by frame) or, if the hit was not of class
/// `NO_INHERIT`, at twice the speed of the attack; random gravity and script.
/// Original: `PropDebris_Flying_053894__L05389e`.
fn flying_launch(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(112 + 28 + 92);
    manual_icons::stop_motion(m, t);
    let o = at_impact(m, t);
    m.write_u16(t + L::VEL_Y, L::FLYING_VY);
    let odd = m.read_u8(L::FRAME_COUNTER) & 1 != 0;
    if !branch(m, !odd) {
        m.spend(4);
    }
    let vx = if odd { L::FLYING_VX.wrapping_neg() } else { L::FLYING_VX };
    m.write_u16(t + L::VEL_X, vx);
    let class = m.read_u8(o + L::ATTACK_CLASS);
    if !branch(m, class == L::NO_INHERIT) {
        m.spend(80);
        let a = m.read_u32(o + L::ATTACKER);
        let (ax, ay) = (m.read_u16(a + L::VEL_X), m.read_u16(a + L::VEL_Y));
        m.write_u16(t + L::VEL_X, ax << 1);
        m.write_u16(t + L::VEL_Y, ay << 1);
    }
    let (g, _) = rng::masked(m, L::FLYING_G_MASK);
    let g = (g | L::FLYING_G_MIN) & L::FLYING_G_MASK;
    let v = m.read_u16(t + L::GRAVITY).wrapping_sub(g);
    m.write_u16(t + L::GRAVITY, v);
    random_script(m, t);
    set_handler(m, t, L::FLYING_LOOP);
    flying_loop(m)
}

/// On the ground bounces at half speed leaving a small explosion; goes if the
/// bounce is already weak. Original: `PropDebris_Flying_053894+$80`.
pub fn flying_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let hit = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    if !branch(m, !hit) {
        m.spend(104);
        let vy = m.read_u16(t + L::VEL_Y);
        m.write_u16(t + L::VEL_Y, ((vy.wrapping_neg() as i16) >> 1) as u16);
        let e = tasks::spawn(m, L::SMALL_EXPLOSION, t);
        fort::place_child(m, t, e);
        let vy = m.read_u16(t + L::VEL_Y) as i16;
        if branch(m, vy < L::FLYING_MIN_BOUNCE) {
            m.spend(8);
            return tasks::finish(m);
        }
    }
    m.spend(36);
    anim::step(m, t);
    let out = items::out_of_view_seen(m, t, None);
    leave(m, out)
}

// ---------------------------------------------------------------------
// Fire trap
// ---------------------------------------------------------------------

/// Movement step with collision, ignoring the result (`$027CEE`, with the probe
/// left by `d3`/`d4`).
fn probe_move(m: &mut impl Machine, t: u32) {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

/// Setup of the trap parts: graphics, still, level, probe and script.
fn flame_init(m: &mut impl Machine, t: u32, attr: u16, script: u32) {
    anim::alloc_entry(m, t, L::FLAME_GFX);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::PRIO, attr);
    probe_move(m, t);
    anim::start(m, t, script);
}

/// Original: `Prop_TrapFlame_053a42`.
pub fn trap_flame(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(184);
    flame_init(m, t, L::FLAME_ATTR, L::S_FLAME);
    m.write_u16(t + L::TIMER, 0);
    m.write_u8(t + L::SHARED, 0);
    tasks::spawn(m, L::FLAME_BASE, t);
    set_handler(m, t, L::FLAME_LOOP);
    trap_flame_loop(m)
}

/// Crackles at random (1/8) and, if not waiting, tests its three attack lists
/// (anyone, player 1, player 2): on a hit sets the victim on fire and waits
/// `FLAME_COOLDOWN` frames. Out of view tells the base and goes. Original:
/// `Prop_TrapFlame_053a42+$44`.
pub fn trap_flame_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56 + 16 + 40);
    scene_step(m, t);
    let (v, _) = rng::next(m);
    if !branch(m, v & 7 != 0) {
        m.spend(20);
        sound::play(m, L::SND_FLAME);
    }
    let timer = m.read_u16(t + L::TIMER);
    if !branch(m, timer as i16 <= 0) {
        m.spend(22);
        m.write_u16(t + L::TIMER, timer - 1);
    } else {
        for (k, &(list, victim)) in L::FLAME_ATTACKS.iter().enumerate() {
            m.spend(100);
            m.write_u32(t + L::ATTACKS, list);
            slug::clear_flags13(m, t);
            slug::clear_flags13(m, t);
            hits::run_attack_list(m, t);
            let touched = m.read_u8(t + L::FLAGS2) & L::CONTACT != 0;
            if branch(m, !touched) {
                continue;
            }
            m.spend([42, 46, 36][k] + 104);
            if k == 0 {
                clear_flag(m, t, L::CONTACT);
            }
            m.write_u32(t + L::ATTACKER, victim);
            clear_flag(m, t, L::CONTACT);
            let c = tasks::spawn(m, L::FLAME_HIT, t);
            anim::copy_sprite_pos(m, t, c);
            let a = m.read_u32(t + L::ATTACKER);
            m.write_u32(c + L::ATTACKER, a);
            m.write_u16(t + L::TIMER, L::FLAME_COOLDOWN);
            break;
        }
    }
    let out = items::out_of_view(m, t, Some(L::FLAME_MARGINS));
    if !branch(m, !out) {
        m.spend(20);
        m.write_u8(t + L::SHARED, 0xFF);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Base of the flame: follows it and goes with it. Original:
/// `Prop_TrapFlameBase_053b9e`.
pub fn flame_base(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    flame_init(m, t, L::FLAME_BASE_ATTR, L::S_FLAME_BASE);
    m.write_u16(t + L::TIMER, 0);
    set_handler(m, t, L::FLAME_BASE_LOOP);
    flame_base_loop(m)
}

/// Original: `Prop_TrapFlameBase_053b9e+$34`.
pub fn flame_base_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    let o = owner(m, t);
    for f in [L::X, L::Y] {
        let v = m.read_u16(o + f);
        m.write_u16(t + f, v);
    }
    anim::step(m, t);
    let o = owner(m, t);
    let gone = m.read_u8(o + L::SHARED) == 0xFF;
    leave(m, gone)
}

/// Flare of the hit. Original: `Prop_TrapFlameHitFx_053bfe`.
pub fn flame_hit_fx(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    flame_init(m, t, L::FLAME_FX_ATTR, L::S_FLAME_FX);
    set_handler(m, t, L::FLAME_FX_LOOP);
    anim_once_loop(m)
}

/// Animates with the scene until the script ends. Original:
/// `Prop_TrapFlameHitFx_053bfe+$2E` y `Prop_BurnSmokePuff_053cf2+$22`.
pub fn anim_once_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    leave(m, done)
}

/// Trap hit: the flare and, two frames later, the fire. Original:
/// `Prop_TrapFlameHitSpawn_053c44`.
pub fn flame_hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    let c = tasks::spawn(m, L::FLAME_HIT_FX, t);
    anim::copy_sprite_pos(m, t, c);
    set_handler(m, t, L::FLAME_HIT_WAIT);
    Flow::Return
}

/// Original: `$053C5C`.
pub fn flame_hit_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    set_handler(m, t, L::BURN);
    Flow::Return
}

/// Fire on the victim (`+$50`): if out of health it throws them upwards at
/// twice the horizontal speed and lasts `BURN_FRAMES`. Original:
/// `Prop_BurnFollowVictim_053c64`.
pub fn burn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let v = m.read_u32(t + L::ATTACKER);
    if !branch(m, v != L::NONE) {
        m.spend(8);
        return tasks::finish(m);
    }
    let hp = m.read_u8(v + L::VICTIM_HP) as i8;
    m.spend(20 + 28);
    if !branch(m, hp > 0) {
        m.spend(56);
        let vx = m.read_u16(v + L::VEL_X);
        m.write_u16(v + L::VEL_X, vx << 1);
        m.write_u16(v + L::VEL_Y, L::BURN_VY);
        m.write_u16(t + L::TIMER, L::BURN_FRAMES);
    }
    set_handler(m, t, L::BURN_LOOP);
    burn_loop(m)
}

/// Follows the victim and releases smoke every 4 frames. Original:
/// `Prop_BurnFollowVictim_053c64+$40`.
pub fn burn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96 + 12);
    let v = m.read_u32(t + L::ATTACKER);
    for f in [L::X, L::Y, L::PRIO] {
        let x = m.read_u16(v + f);
        m.write_u16(t + f, x);
    }
    let n = m.read_u16(t + L::TIMER);
    if !branch(m, n & 3 != 0) {
        m.spend(84);
        let c = tasks::spawn(m, L::BURN_SMOKE, t);
        fort::place_child(m, t, c);
        let y = m.read_u16(c + L::Y);
        m.write_u16(c + L::Y, y.wrapping_add(L::BURN_SMOKE_DY));
        let a = m.read_u16(t + L::PRIO);
        m.write_u16(c + L::PRIO, a);
    }
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    leave(m, (n as i16) < 0)
}

/// Original: `Prop_BurnSmokePuff_053cf2`.
pub fn burn_smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    anim::alloc_entry(m, t, L::BURN_SMOKE_GFX);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::S_BURN_SMOKE);
    set_handler(m, t, L::BURN_SMOKE_LOOP);
    anim_once_loop(m)
}

/// Indestructible: with its child to the right; only reacts to hits with an
/// animation. Original: `Prop_Indestructible_053964`.
pub fn indestructible(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(220);
    let rec = m.read_u32(t + L::REC_PTR);
    fort::place_from_record(m, t, rec);
    anim::alloc_entry(m, t, L::INDESTRUCTIBLE_GFX);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::PRIO, 0);
    anim::start(m, t, L::S_INDESTRUCTIBLE);
    m.write_u8(t + L::PHASE, 0);
    let c = tasks::spawn(m, L::INDESTRUCTIBLE_CHILD, t);
    fort::place_child(m, t, c);
    let x = m.read_u16(c + L::X);
    m.write_u16(c + L::X, x.wrapping_add(L::INDESTRUCTIBLE_CHILD_DX));
    set_handler(m, t, L::INDESTRUCTIBLE_LOOP);
    indestructible_loop(m)
}

/// Restores the health every frame; when hit, animates by the attacker's
/// direction; on leaving by the left is removed with its children. Original:
/// `Prop_Indestructible_053964+$4E`.
pub fn indestructible_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 16);
    scene_step(m, t);
    m.write_u16(t + L::HP, L::INDESTRUCTIBLE_HP);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(32);
        hit_by_attacker_dir(m, t);
        clear_flag(m, t, L::HIT);
    }
    let out = fort::off_left(m, t);
    if !branch(m, !out) {
        return score::free(m);
    }
    m.spend(16);
    Flow::Return
}

/// Hit script by the direction of the attacker's X speed: with `SHARED` at 0
/// only if moving right, otherwise only left; still, nothing. Original:
/// `Prop_PickSpriteByVictimDir_053d80`.
pub fn hit_by_attacker_dir(m: &mut impl Memory, t: u32) {
    let a = m.read_u32(t + L::ATTACKER);
    let vx = m.read_u16(a + L::VEL_X);
    m.spend(40 + 16);
    if branch(m, vx == 0) {
        return;
    }
    let left = vx & 0x8000 != 0;
    let shared = m.read_u8(t + L::SHARED) != 0;
    m.spend(16 + 8);
    if !branch(m, !shared) {
        if !branch(m, !left) {
            m.spend(46);
            anim::start(m, t, L::S_HIT_FROM_RIGHT);
        }
    } else if !branch(m, left) {
        m.spend(36);
        anim::start(m, t, L::S_HIT_FROM_LEFT);
    }
}

/// Child of the indestructible. Original: `Prop_IndestructibleChild_0539f0`.
pub fn indestructible_child(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    anim::alloc_entry(m, t, L::INDESTRUCTIBLE_CHILD_GFX);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::PRIO, L::INDESTRUCTIBLE_CHILD_PRIO);
    anim::start(m, t, L::S_INDESTRUCTIBLE_CHILD);
    set_handler(m, t, L::INDESTRUCTIBLE_CHILD_LOOP);
    indestructible_child_loop(m)
}

/// Moves with the scene, compensating camera 1's movement; when the script ends
/// synchronises with the parent. Original:
/// `Prop_IndestructibleChild_0539f0+$28`.
pub fn indestructible_child_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88 + 16);
    platforms::move_with_scene(m, t);
    let dx = m.read_u16(L::CAMERA1_DX);
    let x = m.read_u16(t + L::X);
    m.write_u16(t + L::X, x.wrapping_sub(dx));
    let dy = m.read_u16(L::CAMERA1_DY);
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::Y, y.wrapping_add(dy));
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(16);
        sync_with_parent(m, t);
    }
    Flow::Return
}

/// If the parent's `SHARED` changed, script by the new value, which it copies.
/// Original: `Prop_SyncSpriteWithParent_053dca`.
pub fn sync_with_parent(m: &mut impl Memory, t: u32) {
    let o = owner(m, t);
    let v = m.read_u8(o + L::SHARED);
    let mine = m.read_u8(t + L::SHARED);
    m.spend(40 + 52);
    if !branch(m, v == mine) {
        m.spend(16);
        let set = branch(m, v != 0);
        m.spend(if set { 36 } else { 46 });
        anim::start(m, t, if v == 0 { L::S_CHILD_SYNC_0 } else { L::S_CHILD_SYNC_1 });
    }
    let v = m.read_u8(o + L::SHARED);
    m.write_u8(t + L::SHARED, v);
}

/// Crouch zones of a house's wreck.
fn house_crouch_zones(m: &mut impl Memory, t: u32) {
    for (h, dx, dy) in L::HOUSE_CROUCH_ZONES {
        let c = tasks::spawn(m, h, t);
        anim::copy_sprite_pos(m, t, c);
        let x = m.read_u16(c + L::X);
        m.write_u16(c + L::X, x.wrapping_add(dx));
        let y = m.read_u16(c + L::Y);
        m.write_u16(c + L::Y, y.wrapping_add(dy));
        m.write_u8(c + L::CROUCH_ZONE_PARAM, 1);
    }
}

/// House, variant `k`: with a script, takes hits until it is a wreck; variants
/// without a script paint the wreck directly (with its crouch zones) and are
/// removed. Original: `Prop_HouseVariants_052e20` (`+$00`, `+$24`, `+$48`,
/// `+$6C`, `+$F6`, `+$11A`).
pub fn house(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    let rec = m.read_u32(t + L::REC_PTR);
    fort::place_from_record(m, t, rec);
    let (wreck, script) = L::HOUSE_VARIANTS[k];
    m.write_u32(t + L::WRECK_BLIT, wreck);
    let Some(script) = script else {
        m.spend(296);
        house_crouch_zones(m, t);
        scroll::blit_cells(m, t, L::HOUSE_RUBBLE_CELLS);
        m.spend(32);
        blit(m, wreck);
        m.spend(8);
        return tasks::finish(m);
    };
    m.spend(114);
    house_start(m, script)
}

/// Entry without placement: script `script` and the common part. Original:
/// `Prop_HouseVariants_052e20+$E6` / `+$194`.
pub fn house_with_script(m: &mut impl Machine, script: u32) -> Flow {
    // The first entry jumps (`bra`) to the common part; the other falls into
    // it.
    m.spend(if script == L::S_HOUSE_B { 46 } else { 36 });
    house_start(m, script)
}

/// Original: `Prop_HouseVariants_052e20__L052fc0`.
fn house_start(m: &mut impl Machine, script: u32) -> Flow {
    m.spend(64);
    let t = m.task_register();
    anim::start(m, t, script);
    m.write_u16(t + L::MARGIN, L::HOUSE_MARGIN);
    m.write_u16(t + L::HP, L::HOUSE_HP);
    m.write_u8(t + L::PHASE, 0);
    set_handler(m, t, L::HOUSE_LOOP);
    house_loop(m)
}

/// Hits with sound; out of health: sound, no collision, points, crouch zones,
/// fixed remains, debris 16 px higher, wreck and removal (the original's call
/// to `$0434DC` is an `rts`). Original: `Prop_HouseVariants_052e20+$1B8`.
pub fn house_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(52);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear_flag(m, t, L::HIT);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if !branch(m, !dead) {
        m.spend(332);
        sound::play(m, L::SND_HOUSE);
        m.write_u32(t + L::COLLISION, L::NONE);
        score::award_attacker(m, t, L::HOUSE_POINTS);
        house_crouch_zones(m, t);
        scroll::blit_cells(m, t, L::HOUSE_RUBBLE_CELLS);
        m.spend(156);
        let y = m.read_u16(t + L::Y);
        m.write_u16(t + L::Y, y.wrapping_sub(L::HOUSE_DEBRIS_DY));
        for d in L::HOUSE_DEBRIS {
            spawner::install(m, t, d);
        }
        let wreck = m.read_u32(t + L::WRECK_BLIT);
        blit(m, wreck);
        m.spend(10 + 8);
        return tasks::finish(m);
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Breaking sound by stage. Original: `Prop_PlayBreakMusicByPhase_053e0c`.
pub fn break_sound(m: &mut impl Memory, t: u32) {
    let k = usize::from(m.read_u8(t + L::PHASE)).min(L::BREAK_SOUNDS.len() - 1);
    for i in 0..L::BREAK_SOUNDS.len() - 1 {
        m.spend(16);
        if !branch(m, k != i) {
            m.spend(30 - 20);
            break;
        }
    }
    m.spend(20 + 16);
    sound::play(m, L::BREAK_SOUNDS[k]);
}

/// Hut, variant `k`: takes hits; out of health: its stage's sound, no
/// collision, points, debris 16 px to the right, wreck and removal. Original:
/// `Prop_HutVariants_0530cc` (`+$2A`·k).
pub fn hut(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == L::HUT_VARIANTS.len() - 1 { 116 } else { 126 } + 52);
    let rec = m.read_u32(t + L::REC_PTR);
    fort::place_from_record(m, t, rec);
    let (phase, wreck, script) = L::HUT_VARIANTS[k];
    m.write_u8(t + L::PHASE, phase);
    m.write_u32(t + L::WRECK_BLIT, wreck);
    anim::start(m, t, script);
    m.write_u16(t + L::MARGIN, L::HOUSE_MARGIN);
    m.write_u16(t + L::HP, L::HOUSE_HP);
    set_handler(m, t, L::HUT_LOOP);
    hut_loop(m)
}

/// Original: `Prop_HutVariants_0530cc+$1B2`.
pub fn hut_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(52);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear_flag(m, t, L::HIT);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if !branch(m, !dead) {
        m.spend(188);
        break_sound(m, t);
        m.write_u32(t + L::COLLISION, L::NONE);
        score::award_attacker(m, t, L::HUT_POINTS);
        let x = m.read_u16(t + L::X);
        m.write_u16(t + L::X, x.wrapping_add(L::HUT_DEBRIS_DX));
        for d in L::HUT_DEBRIS {
            spawner::install(m, t, d);
        }
        let wreck = m.read_u32(t + L::WRECK_BLIT);
        blit(m, wreck);
        m.spend(10 + 8);
        return tasks::finish(m);
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Two-stage tower: spawn record, contact with the players and its event list;
/// each stage takes `TOWER_HP` and drops debris. Original: `Prop_Tower_053306`.
pub fn tower(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(224);
    let rec = m.read_u32(t + L::REC_PTR);
    fort::place_from_record(m, t, rec);
    anim::alloc_entry(m, t, L::TOWER_GFX);
    m.write_u16(t + L::MARGIN, L::TOWER_MARGIN);
    m.write_u16(t + L::HP, L::TOWER_HP);
    anim::start(m, t, L::TOWER_SCRIPTS[0]);
    platforms::move_with_scene(m, t);
    m.write_u32(t + L::CONTACT_BOX, L::TOWER_CONTACT);
    m.write_u8(t + L::TOWER_STOP, 0);
    events::spawn_watch(m, L::TOWER_EVENTS, L::TOWER_EVENTS_FLAG);
    set_handler(m, t, L::TOWER_LOOP);
    tower_loop(m)
}

/// Stage `k` of the tower: hits and, out of health, sound, debris and the next
/// stage; removed when it leaves on the left.
fn tower_stage(m: &mut impl Machine, k: usize, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(80);
    m.write_u8(L::CHILD_FLAG, 0);
    platforms::move_with_scene(m, t);
    contact::touch_players(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(52);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear_flag(m, t, L::HIT);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if !branch(m, !dead) {
        m.spend([136, 156][k]);
        if k == 0 {
            clear_flag(m, t, L::DEAD);
        }
        sound::play(m, L::TOWER_SOUNDS[k]);
        for &d in L::TOWER_DEBRIS[k] {
            spawner::install(m, t, d);
        }
        set_handler(m, t, next);
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Original: `Prop_Tower_053306+$56`.
pub fn tower_loop(m: &mut impl Machine) -> Flow {
    tower_stage(m, 0, L::TOWER_STAGE2)
}

/// Second stage: paints the broken tower and restores the health. Original:
/// `Prop_TowerStage2_0533da`.
pub fn tower_stage2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    blit(m, L::TOWER_BLITS[0]);
    m.spend(76);
    m.write_u16(t + L::HP, L::TOWER_HP);
    anim::start(m, t, L::TOWER_SCRIPTS[1]);
    set_handler(m, t, L::TOWER_STAGE2_LOOP);
    tower_stage2_loop(m)
}

/// Original: `Prop_TowerStage2_0533da+$24`.
pub fn tower_stage2_loop(m: &mut impl Machine) -> Flow {
    tower_stage(m, 1, L::TOWER_WRECK)
}

/// Wreck: points to the attacker, stops the event list, paints the wreck and is
/// left without a hit box. Original: `Prop_TowerWreck_053482`.
pub fn tower_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    score::award_attacker(m, t, L::TOWER_POINTS);
    m.write_u8(t + L::TOWER_STOP, 0xFF);
    blit(m, L::TOWER_BLITS[1]);
    m.spend(96);
    m.write_u32(t + L::COLLISION, L::NONE);
    anim::start(m, t, L::TOWER_SCRIPTS[2]);
    set_handler(m, t, L::TOWER_WRECK_LOOP);
    tower_wreck_loop(m)
}

/// Original: `Prop_TowerWreck_053482+$38`.
pub fn tower_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let out = fort::off_left(m, t);
    leave(m, out)
}

/// Scenery that breaks on the first hit (variant `k`: 0 takes stage and
/// orientation from its record): moves with the scene, animates while to the
/// left of `ONE_HIT_MAX_X`; when hit sounds, drops debris and goes. Original:
/// `TaskHandler_083be2` / `TaskHandler_083c02`.
pub fn one_hit(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend([82, 20][k] + 88 + 28);
    anim::alloc_entry(m, t, L::ONE_HIT_GFX[k]);
    if k == 0 {
        m.write_u16(t + L::ATTR, L::ONE_HIT_ATTR);
        let p = m.read_u8(t + L::ONE_HIT_INIT[0]);
        m.write_u8(t + L::PHASE, p);
        let f = m.read_u8(t + L::ONE_HIT_INIT[1]);
        m.write_u8(t + L::FACING, f);
    }
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    m.write_u16(t + L::MARGIN, L::ONE_HIT_MARGIN);
    anim::start(m, t, L::ONE_HIT_SCRIPTS[0]);
    let odd = m.read_u8(t + L::PHASE) & 1 != 0;
    if !branch(m, !odd) {
        m.spend(36);
        anim::start(m, t, L::ONE_HIT_SCRIPTS[1]);
    }
    set_handler(m, t, L::ONE_HIT_LOOP);
    one_hit_loop(m)
}

/// Original: `TaskHandler_083be2+$64`.
pub fn one_hit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    let x = m.read_u16(t + L::X) as i16;
    if !branch(m, x > L::ONE_HIT_MAX_X) {
        m.spend(16);
        anim::step(m, t);
    }
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(66 + 8);
        sound::play(m, L::ONE_HIT_SOUND);
        spawner::install(m, t, L::ONE_HIT_DEBRIS);
        return tasks::finish(m);
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    leave(m, out)
}
