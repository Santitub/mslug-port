//! Loose prisoner (POW) in the scenery: sitting or tied until hit, gets free
//! and walks off; if a player touches him, he thanks them and runs away; at
//! platform edges he jumps or lets himself down.
//!
//! Original: `Pow_AnimTblB_03f636__L03f9b8` (common preparation), the sitting
//! one (`$03FC38`, left as data by the disassembly inside
//! `Pow_AnimTblC_03fa0e`), `Pow_Freed_03fc6a`, `Pow_FreedCheer_03fca4`,
//! `Pow_FreedWait_03fcc0`, walking, jumping and falling (`Pow_Despawn_03ff14` …
//! `Pow_Land_040234`), the one tied to the post with his rope
//! (`Pow_Tied_03fcd8` … `Pow_RiderGreet_03fe1a`), `Pow_Physics_03fece` and
//! `Pow_OffworldFree_03efce` (`asm/pow/results_squadleader_03daa8.s`).

use super::{anim, collision, fort, items, motion, pickup, platforms, player_death, soldier, sound, tasks, turret, video};
use crate::layout::{pow as L, task as T};
use super::tasks::when;
use crate::cycles::{branch, taken, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, JMP_ABS, JSR, RTS};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Common preparation: faces left if `+$9A` asks for it, his graphics,
/// priority, still, on ground, and his shadow (child task). Original:
/// `Pow_AnimTblB_03f636__L03f9b8`.
pub fn setup(m: &mut impl Machine, t: u32) {
    m.spend(12 + 200);
    let left = m.read_u8(t + L::SPAWN_LEFT) != 0;
    if taken(m, left, 16) {
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f | L::FACING_LEFT);
    }
    anim::alloc_entry(m, t, L::GFX);
    anim::set_attr(m, t, L::ATTR_BASE);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::PRIORITY);
    for f in L::MOTION {
        m.write_u16(t + f, 0);
    }
    // `$027F60` always returns with C = 0: the `scc` leaves $FF.
    let g = soldier::on_ground(m, t);
    // Its `d3` is the column of the next probe if it falls outside the map.
    let mut r = m.regs();
    r.d[3] = (r.d[3] & 0xFFFF_FF00) | if g { 0xFF } else { 0 };
    m.set_regs(r);
    m.write_u8(t + L::GROUNDED, 0xFF);
    tasks::spawn(m, L::SHADOW, t);
}

/// Drops in front the item he carries (`+$9B`, with its parameters in `+$9C`).
/// `None` if he carries nothing. Original: `$03EFEC`
/// (`Pow_HitboxHdr_03efe4+$8`, left after data by the disassembly).
pub fn drop_item(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(24);
    let kind = m.read_u8(t + L::ITEM);
    items::spawn_from(m, t, kind, L::ITEM_PARAMS)
}

/// The prisoner's physics: on ground walks along it; otherwise, falls.
/// Original: `Pow_Physics_03fece`.
pub fn physics(m: &mut impl Machine, t: u32) {
    soldier::physics_flag_bne(m, t, L::GROUNDED);
}

/// Goes if out of view (with his margins). Original: `Pow_OffworldFree_03efce`.
pub fn offworld(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16 + JSR);
    if items::out_of_view_seen(m, t, Some(L::MARGINS)) {
        m.spend(BN + JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(BT + RTS);
    Flow::Return
}

/// Sitting: preparation, his animation and the loop. Original: `$03FC38`
/// (`Pow_AnimTblC_03fa0e+$22A`).
pub fn seated(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(78);
    setup(m, t);
    anim::start(m, t, L::S_SEATED);
    set_handler(m, t, L::SEATED_LOOP);
    seated_loop(m)
}

/// Sitting loop: physics, animation and, when hit, freed. Original: `$03FC4C`
/// (`Pow_AnimTblC_03fa0e+$23E`).
pub fn seated_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 8);
    physics(m, t);
    anim::step(m, t);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::FREED);
    offworld(m, t)
}

/// Standing (loose from the start): preparation; the wait starts on the next
/// frame. Original: `Pow_Entry_03fe5a`.
pub fn entry(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62);
    setup(m, t);
    set_handler(m, t, L::IDLE);
    Flow::Return
}

/// Like [`entry`] but starts walking at once. Original: `Pow_EntryB_03fec6`.
pub fn entry_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    setup(m, t);
    walk_off(m)
}

/// Waits standing still. Original: `Pow_Idle_03fe66`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::start(m, t, L::S_IDLE);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Physics and animation; when hit, salutes. Original: `Pow_Idle_03fe66+$18`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    physics(m, t);
    m.spend(JSR);
    anim::step(m, t);
    m.spend(JSR);
    let hit = fort::hit_side(m, t).is_some();
    m.spend(if hit { BN + 16 + 12 } else { BT } + JMP_ABS);
    if hit {
        set_handler(m, t, L::IDLE_WAVE);
    }
    offworld(m, t)
}

/// Salutes (falling if in the air) and at the end walks off. Original:
/// `Pow_IdleWave_03fe9c`.
pub fn idle_wave(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    anim::start(m, t, L::S_IDLE_WAVE);
    set_handler(m, t, L::IDLE_WAVE_LOOP);
    idle_wave_loop(m)
}

/// Original: `Pow_IdleWave_03fe9c+$10`.
pub fn idle_wave_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 8);
    soldier::fall(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::WALK_OFF);
    offworld(m, t)
}

/// Freed: getting-free animation and the loop. Original: `Pow_Freed_03fc6a`.
pub fn freed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    anim::start(m, t, L::S_FREED);
    set_handler(m, t, L::FREED_LOOP);
    freed_loop(m)
}

/// Once free walks off and leaves a cheering task in his place. Original:
/// `Pow_Freed_03fc6a+$10`.
pub fn freed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 8);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 76) {
        set_handler(m, t, L::WALK_OFF);
        let (c, _) = tasks::spawn_last(m, L::CHEER, t);
        anim::copy_sprite_pos(m, t, c);
    }
    offworld(m, t)
}

/// Cheer: its graphics and the animation; starts moving on the next frame.
/// Original: `Pow_FreedCheer_03fca4`.
pub fn cheer(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    anim::alloc_entry(m, t, L::GFX);
    anim::start(m, t, L::S_CHEER);
    set_handler(m, t, L::CHEER_LOOP);
    Flow::Return
}

/// Moves with the scene and ends with the animation. Original:
/// `Pow_FreedWait_03fcc0`.
pub fn cheer_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let out = anim::step(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Bit 0 of `+$3A`: at 1 walks with positive speed (to the right).
fn set_facing_bit(m: &mut impl Memory, t: u32, on: bool) {
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, if on { f | L::FACING_LEFT } else { f & !L::FACING_LEFT });
}

fn flip(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ L::FACING_LEFT);
}

fn facing_bit(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & L::FACING_LEFT != 0
}

// --- Walking (`Pow_Despawn_03ff14` … `Pow_WalkStop_040054`) -------------

/// Manager's shot: takes its bit. Original: `Pow_Walk_03ff62__L03ffea`.
fn walk_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16 + BSR);
    let rescued = pickup::toucher(m, t, L::RESCUE_BOX);
    m.spend(if rescued.is_some() { BN + 12 + 16 + 12 } else { BT } + JSR);
    if let Some((p, _)) = rescued {
        m.write_u8(t + L::RESCUER, p);
        set_handler(m, t, L::RESCUED);
    }
    if fort::hit_side(m, t).is_some() {
        m.spend(BN + JMP_ABS);
        return tasks::finish(m);
    }
    // `jmp $03EFCE(pc)`.
    m.spend(BT + 8);
    offworld(m, t)
}

/// Loose: changes to the walking graphics and picks a direction. Original:
/// `Pow_Despawn_03ff14`.
pub fn walk_off(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    video::release_task_entries(m, t);
    anim::alloc_entry(m, t, L::GFX_WALK);
    pick_walk(m)
}

/// Which way he walks (`+$98`: 0 = as he faces, 1 = direction bit to 0, other =
/// to 1) and how long before stopping. Original: `Pow_PickWalk_03ff24`.
pub fn pick_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88 + 12);
    m.write_u8(t + L::GROUNDED, 0);
    m.write_u32(t + L::ANIM_BASE, L::ANIM_BASE_WALK);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !L::FLAGS_13_CLEAR);
    let kind = m.read_u8(t + L::KIND);
    if taken(m, kind != 0, 8) {
        m.spend(if kind == 1 { 8 + 26 } else { 10 + 16 });
        set_facing_bit(m, t, kind != 1);
    }
    m.write_u16(t + L::WALK_TIMER, L::WALK_FRAMES);
    walk(m)
}

/// Walking: animation and speed in his facing. Original: `Pow_Walk_03ff62`.
pub fn walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 40);
    anim::start(m, t, L::S_WALK);
    let left = !facing_bit(m, t);
    let v = if taken(m, left, 4) { L::WALK_SPEED.wrapping_neg() } else { L::WALK_SPEED };
    m.write_u16(t + L::VEL_X, v);
    set_handler(m, t, L::WALK_LOOP);
    walk_loop(m)
}

/// If he loses the ground, turns in the air; against a wall or out of time
/// (only those who walk as they face), stops; on crossing an edge, jumps or
/// lets himself down. Original: `Pow_Walk_03ff62+$24`.
pub fn walk_loop(m: &mut impl Machine) -> Flow {
    const SET: u32 = 16 + 12;
    let t = m.task_register();
    m.spend(BSR);
    physics(m, t);
    m.spend(12);
    if m.read_u8(t + L::GROUNDED) == 0 {
        m.spend(BN + SET + BRA);
        set_handler(m, t, L::WALK_TURN);
    } else if m.read_u8(t + L::STATE) & L::HIT_WALL != 0 {
        m.spend(BT + 16 + BT + SET);
        set_handler(m, t, L::WALK_STOP);
    } else if m.read_u8(t + L::KIND) == 0 {
        let n = m.read_u16(t + L::WALK_TIMER);
        m.write_u16(t + L::WALK_TIMER, n.wrapping_sub(1));
        m.spend(BT + 16 + BN + 12 + BN + 12 + if n == 0 { BN + SET } else { BT });
        if n == 0 {
            set_handler(m, t, L::WALK_STOP);
        }
    } else {
        m.spend(BT + 16 + BN + 12 + BT);
    }
    m.spend(JSR);
    let edge = soldier::edge_ahead(m, t);
    m.spend(4);
    if let Some((col, side)) = edge {
        m.spend(BN + 12 + 8 + if side & 1 != 0 { BN + SET + BRA } else { BT + SET });
        m.write_u8(t + L::EDGE, col);
        set_handler(m, t, if side & 1 != 0 { L::JUMP } else { L::FALL });
    } else {
        m.spend(BT);
    }
    m.spend(JSR);
    anim::step(m, t);
    walk_tail(m, t)
}

/// In the air after losing the ground: still, falls until on ground; then walks
/// again. Original: `Pow_WalkTurn_040014`.
pub fn walk_turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    m.write_u32(t + L::ANIM_BASE, L::ANIM_BASE_WALK);
    anim::start(m, t, L::S_WALK_TURN);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::WALK_TURN_LOOP);
    walk_turn_loop(m)
}

/// Original: `Pow_WalkTurn_040014+$20`.
pub fn walk_turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40 + 26);
    let landed = soldier::fall(m, t);
    m.write_u8(t + L::GROUNDED, if landed { 0xFF } else { 0 });
    let go = landed;
    when(m, t, go, L::WALK);
    anim::step(m, t);
    walk_tail(m, t)
}

/// Stops; when the animation ends, turns around and walks on. Original:
/// `Pow_WalkStop_040054`.
pub fn walk_stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    m.write_u16(t + L::VEL_X, 0);
    anim::start(m, t, L::S_WALK_STOP);
    set_handler(m, t, L::WALK_STOP_LOOP);
    walk_stop_loop(m)
}

/// Original: `Pow_WalkStop_040054+$14`.
pub fn walk_stop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34 + 10);
    physics(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 56) {
        flip(m, t);
        m.write_u16(t + L::WALK_TIMER, L::WALK_AGAIN_FRAMES);
        set_handler(m, t, L::WALK);
    }
    walk_tail(m, t)
}

// --- Jump and fall at an edge (`Pow_Jump_04008c` … `Pow_Land_040234`) ----

/// Cell left in `d3`/`d4` by the previous routine (used by the movement with
/// collision of `snap_to_edge`).
fn leaked_cell(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// Stuck to the edge he is crossing (`+$72`).
fn snap(m: &mut impl Machine, t: u32) -> (u16, (u16, u16)) {
    let col = m.read_u8(t + L::EDGE);
    let at = leaked_cell(m);
    soldier::snap_to_edge(m, t, col, at)
}

/// Gathers momentum at the edge; when the animation ends, jumps. Original:
/// `Pow_Jump_04008c`.
pub fn jump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    anim::start(m, t, L::S_JUMP);
    set_handler(m, t, L::JUMP_LOOP);
    jump_loop(m)
}

/// Original: `Pow_Jump_04008c+$10`.
pub fn jump_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68 + 10);
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::VEL_Y, 0);
    snap(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::JUMP_AIR);
    walk_tail(m, t)
}

/// Climbs the edge; if he loses it walks again and, at the top, crouches.
/// Original: `Pow_JumpAir_0400c2`.
pub fn jump_air(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::start(m, t, L::S_JUMP_AIR);
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::VEL_Y, L::JUMP_AIR_VEL_Y);
    set_handler(m, t, L::JUMP_AIR_LOOP);
    jump_air_loop(m)
}

/// Original: `Pow_JumpAir_0400c2+$1A`.
pub fn jump_air_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16 + 10);
    let (foot, _) = snap(m, t);
    if taken(m, (foot as i16) < 0, 38) {
        set_handler(m, t, L::PICK_WALK);
    } else {
        m.spend(20);
        let top = foot.wrapping_sub(L::JUMP_CROUCH_DY) < m.read_u16(t + L::Y);
        when(m, t, top, L::CROUCH);
    }
    let done = anim::step(m, t);
    if taken(m, done, 32) {
        anim::start(m, t, L::S_JUMP_AIR);
    }
    walk_tail(m, t)
}

/// Crouched at the top of the edge; when the animation ends, hops. Original:
/// `Pow_Crouch_040120`.
pub fn crouch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    anim::start(m, t, L::S_CROUCH);
    set_handler(m, t, L::CROUCH_LOOP);
    crouch_loop(m)
}

/// Original: `Pow_Crouch_040120+$10`.
pub fn crouch_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 10);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::CROUCH_HOP);
    walk_tail(m, t)
}

/// Backward hop that slows down little by little; when the animation ends,
/// walks. Original: `Pow_CrouchHop_04014a`.
pub fn crouch_hop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    anim::start(m, t, L::S_CROUCH_HOP);
    let (vx, vy, ay) = L::HOP_VEL;
    let vx = player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
    set_handler(m, t, L::CROUCH_HOP_LOOP);
    crouch_hop_loop(m)
}

/// Original: `Pow_CrouchHop_04014a+$30`.
pub fn crouch_hop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 34 + 10);
    // Slows by 1/16 per frame. The original meant to subtract the absolute
    // value (`seq` / `eor` / `sub`), but with `seq` the subtraction is only
    // cancelled when the shift gives 0: it subtracts the signed `v >> 4`.
    let v = m.read_u16(t + L::VEL_X);
    taken(m, v != 0, 42);
    m.write_u16(t + L::VEL_X, v.wrapping_sub(((v as i16) >> 4) as u16));
    physics(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::PICK_WALK);
    walk_tail(m, t)
}

/// Leans over the edge, stuck to it; when the animation ends, lets himself
/// down. Original: `Pow_Fall_0401a8`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::start(m, t, L::S_FALL);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u16(t + L::ACC_Y, 0);
    set_handler(m, t, L::FALL_LOOP);
    fall_loop(m)
}

/// Original: `Pow_Fall_0401a8+$18`.
pub fn fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44 + 10);
    snap(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FALL_AIR);
    walk_tail(m, t)
}

/// Climbs down the edge; if he loses it, falls spinning, and lands on touching
/// ground. Original: `Pow_FallAir_0401de`.
pub fn fall_air(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::start(m, t, L::S_FALL_AIR);
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::VEL_Y, L::FALL_AIR_VEL_Y);
    set_handler(m, t, L::FALL_AIR_LOOP);
    fall_air_loop(m)
}

/// Original: `Pow_FallAir_0401de+$1A`.
pub fn fall_air_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(54 + 8 + 16 + 10);
    let (foot, cell) = snap(m, t);
    // When the animation ends the state starts again (repeating it).
    let go = anim::step(m, t);
    when(m, t, go, L::FALL_AIR);
    let go = (foot as i16) < 0;
    when(m, t, go, L::WALK_TURN);
    let go = !collision::probe_floor(m, t, cell).in_air;
    when(m, t, go, L::LAND);
    walk_tail(m, t)
}

/// Lands still; when the animation ends, walks. Original: `Pow_Land_040234`.
pub fn land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    anim::start(m, t, L::S_LAND);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u8(t + L::GROUNDED, 0);
    set_handler(m, t, L::LAND_LOOP);
    land_loop(m)
}

/// Original: `Pow_Land_040234+$1C`.
pub fn land_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34 + 10);
    physics(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::PICK_WALK);
    walk_tail(m, t)
}

/// Calls from the jump scripts: raise / lower Y by `$24` px. Original:
/// `$03F626` (after data of `Pow_AnimTblA_03effa`) and `Pow_SubX36_03f62e`.
pub fn script_up(m: &mut impl Memory, t: u32) {
    m.spend(32);
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::Y, y.wrapping_add(L::SCRIPT_DY));
}

/// Original: `Pow_SubX36_03f62e`.
pub fn script_down(m: &mut impl Memory, t: u32) {
    m.spend(32);
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::Y, y.wrapping_sub(L::SCRIPT_DY));
}

// --- Rescatado (`Pow_Rescued_040268` … `Pow_RescuedExit_040392`) --------

/// Adds a rescued prisoner to player `p` if still playing. Original:
/// `Pow_AddRescued_03ef9a__L03efa2`.
pub fn add_rescued(m: &mut impl Memory, p: u8) {
    m.spend(56 + 16);
    let alive = tasks::player_task_if_alive(m, u32::from(p & 1)).is_some();
    if taken(m, alive, 4 + 8) {
        m.spend(if p != 0 { 10 + 20 } else { 8 + 30 });
        let a = L::RESCUED_COUNT[usize::from(p != 0)];
        let n = m.read_u16(a);
        m.write_u16(a, n.wrapping_add(1));
    }
}

/// Common end of the rescue: if hit, disappears; out of view, goes. Original:
/// `Pow_Rescued_040268__L0402f0`.
fn rescued_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(JSR);
    if fort::hit_side(m, t).is_some() {
        m.spend(BN + JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(BT + BRA);
    offworld(m, t)
}

/// Rescued: "thank you!", counted for the player, and takes some quick steps to
/// the centre of the screen. Original: `Pow_Rescued_040268`.
pub fn rescued(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(130 + 40);
    sound::play(m, L::THANKS_SOUND);
    let p = m.read_u8(t + L::RESCUER);
    add_rescued(m, p);
    m.write_u32(t + L::ANIM_BASE, 0xFFFF_FFFF);
    anim::start(m, t, L::S_WALK);
    let right = (L::SCREEN_MID.wrapping_sub(m.read_u16(t + L::X)) as i16) >= 0;
    m.spend(if right { 8 + 38 } else { 10 + 28 });
    set_facing_bit(m, t, right);
    m.write_u16(t + L::VEL_X, if right { L::RESCUED_SPEED } else { L::RESCUED_SPEED.wrapping_neg() });
    m.write_u16(t + L::STEPS, L::RESCUED_STEPS);
    set_handler(m, t, L::RESCUED_LOOP);
    rescued_loop(m)
}

/// Original: `Pow_Rescued_040268+$58`.
pub fn rescued_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(46);
    physics(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::STEPS).wrapping_sub(1);
    m.write_u16(t + L::STEPS, n);
    if taken(m, n == 0, 28) {
        flip(m, t);
        let bows = m.read_u8(t + L::BOWS) != 0;
        m.spend(if bows { 8 + 38 } else { 10 + 28 });
        let h = if bows { L::RESCUED_BOW } else { L::RESCUED_RUN };
        set_handler(m, t, h);
    }
    rescued_tail(m, t)
}

/// Bow (those who do it), then runs. Original: `Pow_RescuedBow_040304`.
pub fn rescued_bow(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    anim::start(m, t, L::S_BOW);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::RESCUED_BOW_LOOP);
    rescued_bow_loop(m)
}

/// Original: `Pow_RescuedBow_040304+$14`.
pub fn rescued_bow_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(BSR);
    physics(m, t);
    m.spend(JSR);
    let done = anim::step(m, t);
    m.spend(if done { BN + 16 + 12 } else { BT } + BRA);
    if done {
        set_handler(m, t, L::RESCUED_RUN);
    }
    rescued_tail(m, t)
}

/// Gets ready to run. Original: `Pow_RescuedRun_04032e`.
pub fn rescued_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    anim::start(m, t, L::S_RUN_START);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::RESCUED_RUN_LOOP);
    rescued_run_loop(m)
}

/// Original: `Pow_RescuedRun_04032e+$14`.
pub fn rescued_run_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 10);
    physics(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::RESCUED_DASH);
    rescued_tail(m, t)
}

/// Runs off (negative speed) until he bumps into something. Original:
/// `Pow_RescuedRun_04032e+$2A`.
pub fn rescued_dash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    anim::start(m, t, L::S_DASH);
    set_facing_bit(m, t, false);
    m.write_u16(t + L::VEL_X, L::DASH_SPEED);
    set_handler(m, t, L::RESCUED_DASH_LOOP);
    rescued_dash_loop(m)
}

/// Original: `Pow_RescuedRun_04032e+$46`.
pub fn rescued_dash_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 10);
    physics(m, t);
    anim::step(m, t);
    let go = m.read_u8(t + L::STATE) & L::HIT_WALL != 0;
    when(m, t, go, L::RESCUED_EXIT);
    rescued_tail(m, t)
}

/// Against the wall: blinks (animates only on odd frames) and disappears.
/// Original: `Pow_RescuedExit_040392`.
pub fn rescued_exit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::EXIT_TIMER, L::EXIT_FRAMES);
    set_handler(m, t, L::RESCUED_EXIT_LOOP);
    rescued_exit_loop(m)
}

/// Original: `Pow_RescuedExit_040392+$C`.
pub fn rescued_exit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44 + 12);
    physics(m, t);
    let n = m.read_u8(t + L::EXIT_TIMER).wrapping_sub(1);
    m.write_u8(t + L::EXIT_TIMER, n);
    if taken(m, n & 1 != 0, 16) {
        anim::step(m, t);
    }
    if taken(m, n == 0, 8) {
        return tasks::finish(m);
    }
    m.spend(10);
    rescued_tail(m, t)
}

// --- Tied to the post (`Pow_Tied_03fcd8` … `Pow_RiderGreet_03fe1a`) -----

/// Tied: preparation, script, hit box by the length of the rope and one piece
/// of rope per turn (leaves `ROPE_LEN` at `$FF`). Original: `Pow_Tied_03fcd8`.
pub fn tied(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74 + 56 + 28);
    setup(m, t);
    anim::start(m, t, L::S_TIED);
    let len = m.read_u8(t + L::ROPE_LEN);
    taken(m, len > 3, 4);
    let len = len.min(3);
    let hb = m.read_u32(L::TIED_HITBOXES + u32::from(len) * 4);
    m.write_u32(t + L::HITBOX, hb);
    loop {
        m.spend(64);
        let c = tasks::spawn(m, L::ROPE, t);
        let n = m.read_u8(t + L::ROPE_LEN);
        m.write_u8(c + L::ROPE_INDEX, n);
        m.write_u8(t + L::ROPE_LEN, n.wrapping_sub(1));
        if !branch(m, n != 0) {
            break;
        }
    }
    set_handler(m, t, L::TIED_LOOP);
    tied_loop(m)
}

/// On the ground, animated; when hit, struggles. Original:
/// `Pow_Tied_03fcd8+$4A`.
pub fn tied_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 8);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::STRUGGLE);
    offworld(m, t)
}

/// Struggles until it touches the ground. Original: `Pow_TiedStruggle_03fd42`.
pub fn struggle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    anim::start(m, t, L::S_STRUGGLE);
    set_handler(m, t, L::STRUGGLE_LOOP);
    struggle_loop(m)
}

/// Original: `Pow_TiedStruggle_03fd42+$10`.
pub fn struggle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 24);
    physics(m, t);
    let go = m.read_u8(t + L::GROUNDED) != 0;
    when(m, t, go, L::BREAK);
    anim::step(m, t);
    offworld(m, t)
}

/// Gets free and, at the end, walks off. Original: `Pow_TiedBreak_03fd6e`.
pub fn break_free(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    anim::start(m, t, L::S_BREAK);
    set_handler(m, t, L::BREAK_LOOP);
    break_loop(m)
}

/// Original: `Pow_TiedBreak_03fd6e+$10`.
pub fn break_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 8);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::WALK_OFF);
    offworld(m, t)
}

/// Piece of rope: its graphics, at the prisoner's place stacked by its number;
/// starts moving on the next frame. Original: `Pow_TiedCheer_03fd98`.
pub fn rope(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(186);
    anim::alloc_entry(m, t, L::ROPE_GFX);
    let dy = u16::from(m.read_u8(t + L::ROPE_INDEX)).wrapping_mul(L::ROPE_STEP);
    let o = m.read_u32(t + T::OWNER);
    let s = m.read_u16(o + L::ROPE_SHRINK);
    m.write_u16(t + L::ROPE_SHRINK, s);
    let x = m.read_u16(o + L::X);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(o + L::Y).wrapping_add(dy);
    m.write_u16(t + L::Y, y);
    set_handler(m, t, L::ROPE_LOOP);
    Flow::Return
}

/// Goes on with the scene and with the prisoner's sprite; flies off when he is
/// hit and withdraws with him or on leaving by the left. Original:
/// `Pow_WaitRider_03fdd0`.
pub fn rope_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let o = m.read_u32(t + T::OWNER);
    let over = m.read_u32(o + T::HANDLER) == L::TASK_FINISHING;
    if taken(m, over, 8) {
        return tasks::finish(m);
    }
    m.spend(16 + 64);
    let hit = m.read_u8(o + L::FLAGS_13) & L::OWNER_HIT != 0;
    when(m, t, hit, L::ROPE_SNAP);
    let s = m.read_u32(o + L::OWNER_SPRITE);
    m.write_u32(t + L::ROPE_SPRITE, s);
    turret::draw(m, t);
    let off = (m.read_u16(t + L::X).wrapping_add(L::ROPE_LEFT) as i16) < 0;
    if taken(m, off, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Flies off (the upper piece with its own script). Original:
/// `Pow_RiderGreet_03fe1a`.
pub fn rope_snap(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 28);
    let k = usize::from(m.read_u8(t + L::ROPE_INDEX) != 0);
    m.spend(if k != 0 { 10 + 32 } else { 8 + 42 });
    anim::start(m, t, L::S_ROPE_SNAP[k]);
    set_handler(m, t, L::ROPE_SNAP_LOOP);
    rope_snap_loop(m)
}

/// Original: `Pow_RiderGreet_03fe1a+$26`.
pub fn rope_snap_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 8) {
        return tasks::finish(m);
    }
    m.spend(8);
    offworld(m, t)
}
