//! Final boss (mission 6): two halves that walk across the screen, each with a
//! head, four articulated parts and a health part; the root waits for both to
//! fall.
//!
//! Each half has two attack timers (cannons and beam) that write orders to its
//! bytes `+$83..+$87`; each part reads and clears its order and jumps to the
//! state it says (new script, shot...). The parts' scripts call the spawn
//! routines (cannons, beam, debris, smoke).
//!
//! Original: `FinalBoss_Tmpl72_071068` … `FinalBoss_SmokePuff_072388`
//! (`asm/enemies/bosses/gunship_m5boss_finalboss_06dfe8.s`) and
//! `FinalBoss_WreckA_07201a` … `FinalBoss_SpawnPuffC_072f88`
//! (`asm/enemies/bosses/m5tank_finalboss_scriptedprop_071ffc.s`);
//! `Players_AnyAhead_05e5e0` / `Player2_IsAhead_05e5f8`
//! (`asm/props/late_props_turrets_05e000.s`).

use super::{
    anim, collision, contact, explosion, fort, hits, human_death, items, m5_boss, motion, pickup,
    platforms, player_death, rng, score, scroll, slug, soldier, sound, spawner, tasks, video,
    walker,
};
use super::boss_part::parent_gone;
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{final_boss as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn clear_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v & !bits);
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | bits);
}

/// Attribute and layer (`andi #$FFE3` + `ori`).
fn attr_layer(m: &mut impl Memory, t: u32, attr: u16, layer: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::LAYER_KEEP) | layer);
}

/// Child with routine `h` at `t`'s position.
fn child(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    let c = tasks::spawn(m, h, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

fn regs_at(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

fn rnd(m: &mut impl Machine) -> u16 {
    rng::next_regs(m)
}

/// `v` with its sign changed if the entity faces left. Original:
/// `Facing_NegIfLeft_072782` (C = negated).
pub fn neg_if_left(m: &mut impl Memory, t: u32, v: u16) -> u16 {
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    m.spend(16);
    let c = if branch(m, !left) { 36 } else { 40 };
    m.spend(c);
    if left { v.wrapping_neg() } else { v }
}

/// The same written inline (`btst`, `beq`, `neg.w`): the caller counts the
/// `btst`.
fn neg_here(m: &mut impl Memory, t: u32, v: u16) -> u16 {
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, left, 4) { v.wrapping_neg() } else { v }
}

/// Is player 2 out of the game or ahead? (the original's C). Original:
/// `Player2_IsAhead_05e5f8`.
pub fn player2_ahead(m: &mut impl Memory, t: u32) -> bool {
    m.spend(20 + 36);
    player_ahead_or_out(m, t, 1)
}

/// `jsr $5E3A2` and, if the player is active, `jsr $5E618`, with their
/// branches.
fn player_ahead_or_out(m: &mut impl Memory, t: u32, p: u32) -> bool {
    let e = tasks::player_task_if_alive(m, p);
    branch(m, e.is_none());
    let Some(e) = e else { return true };
    m.spend(16);
    let ahead = pickup::player_ahead_timed(m, t, e);
    branch(m, ahead)
}

/// Is player 1 ahead (or out of the game) and [`player2_ahead`] true as well?
/// With player 1 active and behind, no. Original: `Players_AnyAhead_05e5e0`
/// (C).
pub fn players_any_ahead(m: &mut impl Memory, t: u32) -> bool {
    m.spend(20);
    if !player_ahead_or_out(m, t, 0) {
        m.spend(36);
        return false;
    }
    player2_ahead(m, t)
}

// --- Root -----------------------------------------------------------------

/// Creates both halves and waits. Original: `FinalBoss_Tmpl72_071068`.
pub fn root(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(304);
    sound::play(m, L::SND_START);
    let c = child(m, t, L::LEFT);
    m.write_u16(c + L::X, L::HALF_POS[0].0);
    m.write_u16(c + L::Y, L::HALF_POS[0].1);
    m.write_u8(c + L::FACING, 1);
    m.write_u8(c + L::LINKED, 1);
    m.write_u8(c + L::MAIN, 1);
    let c = child(m, t, L::RIGHT);
    m.write_u16(c + L::X, L::HALF_POS[1].0);
    m.write_u16(c + L::Y, L::HALF_POS[1].1);
    m.write_u8(c + L::LINKED, 1);
    m.write_u8(c + L::MAIN, 0);
    m.write_u8(t + L::STATE, 0);
    set_handler(m, t, L::WAIT);
    m.write_u8(t + L::ALIVE, 0);
    m.write_u8(t + L::TICKS, 0);
    Flow::Return
}

/// Until the halves pass for the first time, clears a flag. Original:
/// `FinalBoss_WaitChildren_0710dc`.
pub fn wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let first = (m.read_u8(t + L::TICKS) as i8) < 1;
    if taken(m, first, 44) {
        m.write_u8(L::SCRATCH_FLAG, 0);
        set_handler(m, t, L::WAIT_LOOP);
    }
    wait_loop(m)
}

/// With only one half goes to state 1; with none, ends. Original:
/// `FinalBoss_WaitChildren_0710dc` (`$0710F2`).
pub fn wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let alive = m.read_u8(t + L::ALIVE);
    let few = (alive as i8) < 2;
    if taken(m, few, 28) {
        m.write_u8(t + L::STATE, 1);
        let none = alive == 0;
        if taken(m, none, 28) {
            set_handler(m, t, L::END);
        }
    }
    m.write_u8(t + L::ALIVE, 0);
    m.write_u8(t + L::TICKS, 0);
    Flow::Return
}

/// Silences the engine and ends after a wait. Original: `FinalBoss_End_07111c`.
pub fn end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    sound::stop(m, L::SND_LOOP);
    m.write_u16(t + L::TIMER, L::END_WAIT);
    set_handler(m, t, L::END_LOOP);
    end_loop(m)
}

/// Original: `FinalBoss_End_07111c` (`$071132`).
pub fn end_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    add16(m, t + L::TIMER, 0xFFFF);
    let waiting = m.read_u16(t + L::TIMER) as i16 > 0;
    if branch(m, waiting) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(24);
    m.write_u8(L::BOSS_FLAG, 0);
    tasks::finish(m)
}

// --- Mitades --------------------------------------------------------------

/// Half `side` (0 left, 1 right) from its spawn point. Original:
/// `FinalBoss_Left_071160` / `FinalBoss_Right_Tmpl74_07122e`.
pub fn half(m: &mut impl Machine, side: usize) -> Flow {
    let t = m.task_register();
    m.spend(72);
    set_bits(m, t + L::FLAGS, L::ACTIVE);
    let (wx, wy) = L::HALF_WORLD[side];
    let (_, y) = anim::world_to_screen(m, wx, wy);
    m.write_u16(t + L::Y, y);
    anim::alloc_entry(m, t, L::HALF_GFX[side]);
    half_common(m, side)
}

/// Loose half (not counted by the root) with the alternative graphics.
/// Original: `FinalBoss_Tmpl73_07114e` (`side` = 0) and `$071216` (1, facing
/// left).
pub fn half_alt(m: &mut impl Machine, side: usize) -> Flow {
    let t = m.task_register();
    m.spend(if side == 1 { 54 } else { 42 });
    if side == 1 {
        m.write_u8(t + L::FACING, 1);
    }
    m.write_u8(t + L::LINKED, 0);
    anim::alloc_entry(m, t, L::HALF_GFX_ALT);
    half_common(m, side)
}

fn half_common(m: &mut impl Machine, side: usize) -> Flow {
    let t = m.task_register();
    m.spend(if side == 0 { 398 } else { 388 } + 124 + 232);
    m.write_u8(t + L::SIDE, side as u8);
    m.write_u16(t + L::TIMER_1C, L::TIMER_1C_INIT);
    slug::add_timer(m, t);
    child(m, t, L::HEAD);
    for k in 0..3 {
        child(m, t, L::LIMB[k]);
    }
    child(m, t, L::LIMB[3 + side]);
    for f in L::ORDERS[..4].iter() {
        m.write_u8(t + f, 1);
    }
    m.write_u8(t + L::ORDER_HEAD, 0);
    let hp = soldier::by_difficulty(m, t, L::HALF_HP[side]);
    m.write_u16(t + L::HP, hp);
    let c = child(m, t, L::PART);
    m.write_u16(c + L::PART_DY, 0);
    attr_layer(m, t, L::HALF_ATTR, L::HALF_LAYER);
    let main = m.read_u8(t + L::MAIN) != 0;
    if taken(m, main, 52) {
        attr_layer(m, t, L::HALF_ATTR_MAIN, L::HALF_LAYER);
    }
    let r = rnd(m) & 0x3F;
    m.write_u16(t + L::CANNON_WAIT, r);
    let r = rnd(m) & 0x3F;
    m.write_u16(t + L::BEAM_WAIT, r);
    m.write_u8(t + L::CANNON_PHASE, 0);
    m.write_u8(t + L::BEAM_PHASE, 0);
    m.write_u32(t + L::HITBOX, L::HALF_HITBOX);
    m.write_u32(t + L::BOX, L::HALF_BOX);
    m.write_u32(t + L::ATTACKS, L::HALF_ATTACKS);
    m.write_u32(t + L::ATTACKS_B, L::HALF_ATTACKS_B);
    m.write_u16(t + L::TIMER, 1);
    let vx = neg_if_left(m, t, L::HALF_SPEED);
    m.write_u16(t + L::VEL_X, vx);
    set_handler(m, t, L::INTRO_LOOP);
    intro_loop(m)
}

/// Original: `FinalBoss_Right_Tmpl74_07122e` (`$071388`).
pub fn intro_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    sync_parent(m, t, true);
    add16(m, t + L::TIMER, 0xFFFF);
    let go = m.read_u16(t + L::TIMER) as i16 <= 0;
    when(m, t, go, L::SNAP_IDLE);
    Flow::Return
}

/// Settles on the ground. Original: `FinalBoss_SnapIdle_0713a2`.
pub fn snap_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(26);
    collision::snap_to_ground(m, t);
    idle(m)
}

/// Still, with the engine running. Original: `FinalBoss_Idle_0713ac`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    let v = m.read_u16(t + L::VEL_X);
    let vx = neg_here(m, t, v);
    let k = usize::from(vx as i16 > 0);
    let cost = if branch(m, k == 1) { 36 } else { 46 };
    m.spend(cost);
    anim::start(m, t, L::ANIM_IDLE[k]);
    sound::play(m, L::SND_LOOP);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Walking over the scene; turns on reaching the edge or leaving the central
/// band. Original: `FinalBoss_Idle_0713ac` (`$0713F0`).
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(138);
    contact::touch_players(m, t);
    hit_test_players(m, t);
    let go = motion::walk_c(m, t);
    when(m, t, go, L::WALK);
    anim::step(m, t);
    let go = in_screen_by_vel(m, t);
    when(m, t, go, L::WALK);
    let go = edge_flag_by_vel(m, t);
    when(m, t, go, L::WALK);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    hit_test(m)
}

/// About-turn. Original: `FinalBoss_Walk_071448` (and `$07143E` with `count1`:
/// a one-frame wait).
pub fn walk(m: &mut impl Machine, count1: bool) -> Flow {
    let t = m.task_register();
    m.spend(if count1 { 22 } else { 12 } + 96);
    m.write_u16(t + L::TIMER, if count1 { 1 } else { L::WALK_TIME });
    let vx = m.read_u16(t + L::VEL_X).wrapping_neg();
    m.write_u16(t + L::VEL_X, vx);
    sound::stop(m, L::SND_LOOP);
    anim::start(m, t, L::ANIM_WALK);
    set_handler(m, t, L::WALK_LOOP);
    walk_loop(m)
}

/// Original: `FinalBoss_Walk_071448` (`$07146E`).
pub fn walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(106);
    contact::touch_players(m, t);
    hit_test_players(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::WALK_B);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    hit_test(m)
}

/// Second phase of the turn (with `rearm`, resetting the wait). Original:
/// `FinalBoss_WalkB_0714a4` (and `FinalBoss_Rts_07149e`).
pub fn walk_b(m: &mut impl Machine, rearm: bool) -> Flow {
    let t = m.task_register();
    m.spend(64);
    if rearm {
        m.spend(12);
        m.write_u16(t + L::TIMER, L::WALK_TIME);
    }
    anim::start(m, t, L::ANIM_WALK_B);
    set_handler(m, t, L::WALK_B_LOOP);
    walk_b_loop(m)
}

/// Original: `FinalBoss_WalkB_0714a4` (`$0714B6`).
pub fn walk_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(102);
    contact::touch_players(m, t);
    hit_test_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    add16(m, t + L::TIMER, 0xFFFF);
    let go = m.read_u16(t + L::TIMER) == 0;
    when(m, t, go, L::WALK_C);
    hit_test(m)
}

/// Original: `FinalBoss_WalkC_0714e4`.
pub fn walk_c(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::ANIM_WALK_C);
    set_handler(m, t, L::WALK_C_LOOP);
    walk_c_loop(m)
}

/// Original: `FinalBoss_WalkC_0714e4` (`$0714F6`).
pub fn walk_c_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(106);
    contact::touch_players(m, t);
    hit_test_players(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    hit_test(m)
}

/// Stopped with script `k`. Original: `FinalBoss_Stand_071526` / `$07153C`.
pub fn stand(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 62 } else { 52 } + 48);
    clear_bits(m, t + L::FLAGS2, L::HIT);
    anim::start(m, t, L::ANIM_STAND[k]);
    sound::stop(m, L::SND_LOOP);
    set_handler(m, t, L::STAND_LOOP);
    stand_loop(m)
}

/// Original: `FinalBoss_Stand_071526` (`$07155E`).
pub fn stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    contact::touch_players(m, t);
    hit_test_players(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::WALK_C);
    hit_test(m)
}

/// Death: tells the parts and falls. Original: `FinalBoss_Die_071582`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(160);
    sound::play(m, L::SND_DIE);
    clear_bits(m, t + L::FLAGS, L::ACTIVE);
    anim::start(m, t, L::ANIM_DIE);
    for f in L::ORDERS {
        m.write_u8(t + f, L::ORDER_DEAD);
    }
    set_handler(m, t, L::DIE_LOOP);
    die_loop(m)
}

/// Original: `FinalBoss_Die_071582` (`$0715C2`).
pub fn die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::EXPLODE_STATE);
    sync_parent(m, t, false);
    let go = items::out_of_view(m, t, Some(L::HALF_MARGINS));
    when(m, t, go, L::RESET_PARTS);
    Flow::Return
}

/// Three explosions and a column of smoke. Original:
/// `FinalBoss_Explode_0715fa`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(280);
    clear_bits(m, t + L::FLAGS, L::ACTIVE);
    sound::play(m, L::SND_EXPLODE);
    for dx in L::EXPLOSION_DX {
        let c = child(m, t, L::EXPLOSION);
        add16(m, c + L::X, dx);
    }
    smoke_column(m, t);
    anim::step(m, t);
    tasks::finish(m)
}

/// End of every frame: tells the root, counts the attacks, hits and death, and
/// out of view. Original: `FinalBoss_HitTest_071664`.
pub fn hit_test(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    sync_parent(m, t, true);
    tick_attack_timers(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear_bits(m, t + L::FLAGS2, L::HIT);
    }
    let go = fort::dead(m, t);
    when(m, t, go, L::DIE);
    let go = items::out_of_view(m, t, Some(L::HALF_MARGINS));
    when(m, t, go, L::RESET_PARTS);
    Flow::Return
}

// --- Piezas ---------------------------------------------------------------

/// Jumps to state `h` given by the order table (`jmp (a0)`).
fn jump(m: &mut impl Machine, h: u32) -> Flow {
    match h {
        0x07_170E => part_restart(m),
        0x07_1786 => part_state(m, 1),
        0x07_17BE => part_state(m, 2),
        0x07_17F6 => part_state(m, 3),
        0x07_182E => part_state(m, 4),
        0x07_1866 => part_quit(m),
        L::HEAD_IDLE => head_idle(m),
        0x07_1A4E => head_hurt(m, 0),
        0x07_1A64 => head_hurt(m, 1),
        0x07_1A7A => head_hurt(m, 2),
        _ => Flow::Goto(h),
    }
}

/// Part `k` (0..5) of a half. Original: `FinalBoss_Limb1_07186e` …
/// `FinalBoss_Limb5_071916`.
pub fn limb(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(98);
    let (prio, order, table, index, script) = L::LIMBS[k];
    m.write_u16(t + L::PRIO_ADD, prio);
    m.write_u16(t + L::ORDER_FIELD, order);
    m.write_u32(t + L::LIMB_TABLE, table);
    m.write_u16(t + L::PART_INDEX, index);
    anim::start(m, t, script);
    part_dispatch(m)
}

/// Copies the half's bit and starts its base script. Original:
/// `FinalBoss_PartDispatch_071700`.
pub fn part_dispatch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    let p = owner(m, t);
    let l = m.read_u8(p + L::LINKED);
    m.write_u8(t + L::LINKED, l);
    play_part_cry(m, t);
    part_restart(m)
}

/// Script `k` for the part (if any), then the loop.
fn part_script(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 96 } else { 106 });
    // With an index of 5 or more the original stops at `trap #15`.
    let i = m.read_u16(t + L::PART_INDEX);
    let s = m.read_u32(L::PART_ANIMS[k] + u32::from(i) * 4);
    let has = s != L::NO_ANIM;
    if taken(m, has, 16) {
        anim::start(m, t, s);
    }
    set_handler(m, t, L::PART_LOOP);
    part_loop(m)
}

/// Original: `FinalBoss_PartDispatch_071700` (`$07170E`).
pub fn part_restart(m: &mut impl Machine) -> Flow {
    part_script(m, 0)
}

/// State `k` (1..4) of the part: its script. Original: `FinalBoss_PartA_071786`
/// … `FinalBoss_PartD_07182e`.
pub fn part_state(m: &mut impl Machine, k: usize) -> Flow {
    part_script(m, k)
}

/// Follows the half and handles its order. Original:
/// `FinalBoss_PartDispatch_071700` (`$071748`).
pub fn part_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    let p = owner(m, t);
    let s = m.read_u8(p + L::STATE);
    m.write_u8(t + L::STATE, s);
    copy_parent_prio(m, t);
    offset_by_limb(m, t);
    let order = fetch_order(m, t, L::PART_JUMPS);
    taken(m, order.is_some(), 8);
    if let Some(h) = order {
        return jump(m, h);
    }
    let p = owner(m, t);
    m.spend(32 + 32);
    let mark = m.read_u8(p + L::FLAGS3) & 0x80 != 0;
    if taken(m, mark, 16) {
        set_bits(m, t + L::FLAGS3, 1);
    }
    anim::step(m, t);
    Flow::Return
}

/// Removed on the next pass. Original: `SetTaskHandler_071866`.
pub fn part_quit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    set_handler(m, t, L::FINISH);
    Flow::Return
}

// --- Head ---------------------------------------------------------------

/// Original: `FinalBoss_Head_071940`.
pub fn head(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    let (prio, order, table, index) = L::HEAD_PART;
    m.write_u16(t + L::PRIO_ADD, prio);
    m.write_u16(t + L::ORDER_FIELD, order);
    m.write_u32(t + L::LIMB_TABLE, table);
    m.write_u16(t + L::PART_INDEX, index);
    let r = (rnd(m) & 0x3F).wrapping_add(0x1E);
    m.write_u16(t + L::CANNON_WAIT, r);
    anim::alloc_entry(m, t, L::HEAD_GFX);
    head_idle(m)
}

/// Head at rest (health 1). Original: `FinalBoss_HeadIdle_071976`.
pub fn head_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    m.write_u8(t + L::HEAD_STATE, 1);
    m.write_u16(t + L::HP, 1);
    clear_bits(m, t + L::FLAGS2, L::HIT);
    clear_bits(m, t + L::FLAGS2, L::DEAD);
    anim::start(m, t, L::ANIM_HEAD_IDLE);
    anim::step(m, t);
    set_handler(m, t, L::HEAD_IDLE_LOOP);
    head_idle_loop(m)
}

/// Opens its mouth with a player in range; dies with the half. Original:
/// `FinalBoss_HeadIdle_071976` (`$0719A6`).
pub fn head_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(134);
    let p = owner(m, t);
    let s = m.read_u8(p + L::STATE);
    m.write_u8(t + L::STATE, s);
    let open = head_target_timer(m, t);
    if taken(m, open, 28) {
        set_handler(m, t, L::HEAD_SPRITE_C);
    }
    let p = owner(m, t);
    let f = m.read_u16(t + L::ORDER_FIELD);
    let dead = m.read_u8(p + u32::from(f)) == L::HEAD_DEAD;
    if taken(m, dead, 28) {
        set_handler(m, t, L::HEAD_DIE_B);
    }
    let order = fetch_order(m, t, L::HEAD_JUMPS);
    taken(m, order.is_some(), 8);
    if let Some(h) = order {
        return jump(m, h);
    }
    m.spend(16);
    Flow::Return
}

/// Reads and clears the half's order for this part.
fn take_order(m: &mut impl Memory, t: u32) -> u8 {
    let p = owner(m, t);
    let a = p + u32::from(m.read_u16(t + L::ORDER_FIELD));
    let v = m.read_u8(a);
    m.write_u8(a, 0);
    v
}

/// Wounded head `k` (script and state). Original:
/// `FinalBoss_HeadSpriteA_071a4e` … `FinalBoss_HeadSpriteC_071a7a`.
pub fn head_hurt(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(58);
    let (s, script) = L::HEAD_HURT[k];
    m.write_u8(t + L::HEAD_STATE, s);
    anim::start(m, t, script);
    head_hit(m)
}

/// Original: `FinalBoss_HeadHit_0719e8`.
pub fn head_hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    m.write_u16(t + L::HP, 1);
    clear_bits(m, t + L::FLAGS2, L::HIT);
    clear_bits(m, t + L::FLAGS2, L::DEAD);
    set_handler(m, t, L::HEAD_HIT_LOOP);
    head_hit_loop(m)
}

/// Open: one hit brings it down. Original: `FinalBoss_HeadHit_0719e8`
/// (`$071A00`).
pub fn head_hit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(144);
    copy_parent_prio(m, t);
    offset_by_limb(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::HEAD_IDLE);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 44) {
        score::award_by_attack(m, t);
        set_handler(m, t, L::HEAD_DIE);
    }
    let go = take_order(m, t) == L::HEAD_DEAD;
    when(m, t, go, L::HEAD_DIE_B);
    Flow::Return
}

fn spark_if_open(m: &mut impl Memory, t: u32) {
    let open = m.read_u8(t + L::HEAD_STATE) == L::HEAD_SPARK_STATE;
    if taken(m, open, 48) {
        child(m, t, L::SPARK);
    }
}

/// Head shot down. Original: `FinalBoss_HeadDie_071a90`.
pub fn head_die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    spark_if_open(m, t);
    m.write_u8(t + L::HEAD_STATE, L::HEAD_DEAD);
    sound::play(m, L::SND_HEAD_DIE);
    anim::start(m, t, L::ANIM_HEAD_DIE);
    set_handler(m, t, L::HEAD_DIE_LOOP);
    head_die_loop(m)
}

/// Original: `FinalBoss_HeadDie_071a90` (`$071ACC`).
pub fn head_die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    copy_parent_prio(m, t);
    offset_by_limb(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::HEAD_FLASH_STATE);
    let go = take_order(m, t) == L::HEAD_DEAD;
    when(m, t, go, L::HEAD_DIE_B);
    Flow::Return
}

/// Blinks (animates every other frame). Original: `FinalBoss_HeadFlash_071b04`.
pub fn head_flash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::TIMER, L::HEAD_FLASH);
    set_handler(m, t, L::HEAD_FLASH_LOOP);
    head_flash_loop(m)
}

/// Original: `FinalBoss_HeadFlash_071b04` (`$071B10`).
pub fn head_flash_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    copy_parent_prio(m, t);
    offset_by_limb(m, t);
    let n = m.read_u8(t + L::TIMER).wrapping_sub(1);
    m.write_u8(t + L::TIMER, n);
    let go = n == 0;
    when(m, t, go, L::HEAD_RESPAWN_STATE);
    let even = n & 1 == 0;
    if taken(m, even, 16) {
        anim::step(m, t);
    }
    let go = take_order(m, t) == L::HEAD_DEAD;
    when(m, t, go, L::HEAD_DIE_B);
    Flow::Return
}

/// Waits by difficulty and comes out again. Original:
/// `FinalBoss_HeadRespawn_071b56`.
pub fn head_respawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    let w = soldier::by_difficulty(m, t, L::HEAD_RESPAWN);
    m.write_u16(t + L::TIMER, w);
    set_handler(m, t, L::HEAD_RESPAWN_LOOP);
    head_respawn_loop(m)
}

/// Original: `FinalBoss_HeadRespawn_071b56` (`$071B6C`).
pub fn head_respawn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    add16(m, t + L::TIMER, 0xFFFF);
    let go = m.read_u16(t + L::TIMER) as i16 <= 0;
    when(m, t, go, L::HEAD_IDLE);
    let go = take_order(m, t) == L::HEAD_DEAD;
    when(m, t, go, L::GONE);
    Flow::Return
}

/// The half is dead: the head stays as a corpse. Original:
/// `FinalBoss_HeadDieB_071b9a` (with `SetTaskHandler_04a166`).
pub fn head_die_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    // With the `$04A166` that sets the routine (44).
    m.spend(164 + 44);
    spark_if_open(m, t);
    copy_parent_prio(m, t);
    offset_by_limb(m, t);
    anim::step(m, t);
    attr_layer(m, t, L::HEAD_CORPSE_ATTR, L::HEAD_CORPSE_LAYER);
    human_death::body_gfx(m, t);
    set_handler(m, t, L::CORPSE);
    Flow::Return
}

// --- Cannon and projectiles -----------------------------------------------

/// Cannon with script `k`. Original: `FinalBoss_Cannon_071be6` / `$071BF6`.
pub fn cannon(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 46 } else { 36 } + 28 + 72);
    anim::start(m, t, L::ANIM_CANNON[k]);
    let p = owner(m, t);
    let linked = m.read_u8(p + L::LINKED) != 0;
    let cost = if branch(m, !linked) { 4 } else { 14 };
    m.spend(cost);
    anim::alloc_entry(m, t, L::CANNON_GFX[usize::from(linked)]);
    set_bits(m, t + L::FLAGS_6B, L::FLAG_6B);
    m.write_u16(t + L::PRIO_ADD, 0);
    set_handler(m, t, L::CANNON_LOOP);
    cannon_loop(m)
}

fn follow_delta(m: &mut impl Memory, t: u32) {
    copy_parent_prio(m, t);
    let dx = m.read_u16(t + L::DELTA[0]);
    add16(m, t + L::X, dx);
    let dy = m.read_u16(t + L::DELTA[1]);
    add16(m, t + L::Y, dy);
}

/// Original: `FinalBoss_Cannon_071be6` (`$071C32`).
pub fn cannon_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    follow_delta(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::CANNON_SHELL);
    let go = parent_gone(m, t);
    when(m, t, go, L::CANNON_HIT);
    let go = items::out_of_view_seen(m, t, Some(L::CANNON_MARGINS));
    when(m, t, go, L::GONE);
    Flow::Return
}

/// The projectile leaves with trajectory `+$98` of its table. Original:
/// `FinalBoss_CannonShell_071c84`.
pub fn cannon_shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(278);
    let alone = m.read_u8(t + L::STATE) == 1;
    taken(m, alone, 20);
    let table = L::SHELL_TABLES[usize::from(alone)];
    m.write_u8(t + L::FACING, 0);
    let e = table + u32::from(m.read_u8(t + L::SHOT) & 0xF) * 6;
    let ay = m.read_u16(e + 2);
    m.write_u16(t + L::ACC_Y, ay);
    let vy = m.read_u16(e + 4);
    m.write_u16(t + L::VEL_Y, vy);
    let v = m.read_u16(e);
    let vx = neg_if_left(m, t, v);
    m.write_u16(t + L::VEL_X, vx);
    let ahead = players_any_ahead(m, t);
    if taken(m, ahead, 12) {
        m.write_u16(t + L::VEL_X, vx.wrapping_neg());
    }
    m.write_u16(t + L::HP, L::SHELL_HP);
    m.write_u32(t + L::ATTACKS, L::SHELL_ATTACKS);
    anim::start(m, t, L::ANIM_SHELL);
    set_handler(m, t, L::SHELL_LOOP);
    shell_loop(m)
}

/// Rising; passes in front when it starts to fall. Original:
/// `FinalBoss_CannonShell_071c84` (`$071CF6`).
pub fn shell_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let falling = m.read_u16(t + L::VEL_Y) as i16 <= 0;
    if taken(m, falling, 40) {
        m.write_u16(t + L::ATTR, L::SHELL_FALL_ATTR);
        set_handler(m, t, L::SHELL_FALL_LOOP);
    }
    shell_fall_loop(m)
}

/// Flies oriented by its speed; can be shot down. Original:
/// `FinalBoss_CannonShell_071c84` (`$071D0C`).
pub fn shell_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(328);
    let at = regs_at(m);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    when(m, t, go, L::CANNON_HIT);
    let up = m.read_u16(t + L::VEL_Y) as i16 >= 0;
    if taken(m, up, 36) {
        let p = owner(m, t);
        let a = m.read_u16(p + L::ATTR);
        m.write_u16(t + L::ATTR, a);
    }
    let vx = ((m.read_u16(t + L::VEL_X) as i16) >> 4) as u16;
    let vy = ((m.read_u16(t + L::VEL_Y) as i16) >> 4) as u16;
    let a = super::banner::atan2(m, vx, vy);
    m.write_u16(t + L::POSE, u16::from(a) >> 3);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS2) & L::EXPLODE != 0;
    when(m, t, go, L::EXPLODE_C);
    // The original ignores the result: the class decides the sound.
    fort::hit_side(m, t);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    clear_bits(m, t + L::FLAGS2, L::HIT);
    let go = fort::dead(m, t);
    when(m, t, go, L::CANNON_HIT);
    let go = parent_gone(m, t);
    when(m, t, go, L::CANNON_HIT);
    let go = items::out_of_view_seen(m, t, Some(L::CANNON_MARGINS));
    when(m, t, go, L::GONE);
    Flow::Return
}

/// Original: `FinalBoss_CannonHit_071dba`.
pub fn cannon_hit(m: &mut impl Machine) -> Flow {
    m.spend(30);
    sound::play(m, L::SND_CANNON_HIT);
    explode_c(m)
}

/// Cannon flash. Original: `FinalBoss_CannonB_071dc8`.
pub fn cannon_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    let p = owner(m, t);
    let linked = m.read_u8(p + L::LINKED) != 0;
    let cost = if branch(m, !linked) { 4 } else { 14 };
    m.spend(cost);
    anim::alloc_entry(m, t, L::CANNON_GFX[usize::from(linked)]);
    m.write_u16(t + L::PRIO_ADD, 0);
    anim::start(m, t, L::ANIM_CANNON_B);
    flash_arm(m)
}

fn flash_arm(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::CANNON_B_LOOP);
    cannon_b_loop(m)
}

/// Original: `FinalBoss_CannonB_071dc8` (`$071DFE`).
pub fn cannon_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    follow_delta(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE);
    let go = parent_gone(m, t);
    when(m, t, go, L::GONE);
    let go = items::out_of_view_seen(m, t, Some(L::CANNON_MARGINS));
    when(m, t, go, L::GONE);
    Flow::Return
}

/// Shell casing. Original: `FinalBoss_Casing_071e50`.
pub fn casing(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    anim::alloc_entry(m, t, L::CASING_GFX);
    anim::start(m, t, L::ANIM_CASING);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ 1);
    attr_layer(m, t, L::CASING_ATTR, L::FX_LAYER);
    set_handler(m, t, L::CASING_LOOP);
    casing_loop(m)
}

/// Original: `FinalBoss_Casing_071e50` (`$071E88`).
pub fn casing_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE);
    Flow::Return
}

/// Flare-up. Original: `FinalBoss_Flame_071eb6`.
pub fn flame(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(122);
    anim::alloc_entry(m, t, L::FLAME_GFX);
    anim::start(m, t, L::ANIM_FLAME);
    let dx = neg_if_left(m, t, L::FLAME_DELTA.0);
    m.write_u16(t + L::DELTA[0], dx);
    m.write_u16(t + L::DELTA[1], L::FLAME_DELTA.1);
    m.write_u16(t + L::PRIO_ADD, 0);
    flash_arm(m)
}

/// Attached to the half with an offset; when the script ends, `next`.
fn attached_loop(m: &mut impl Machine, delta: (u16, u16), next: u32) -> Flow {
    let t = m.task_register();
    m.spend(184);
    copy_parent_prio(m, t);
    let dx = neg_if_left(m, t, delta.0);
    add16(m, t + L::X, dx);
    add16(m, t + L::Y, delta.1);
    let go = anim::step(m, t);
    when(m, t, go, next);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS2) & L::EXPLODE != 0;
    when(m, t, go, L::FLUSH_EXPLODE);
    let go = parent_gone(m, t);
    when(m, t, go, L::FLUSH_EXPLODE);
    let go = items::out_of_view_seen(m, t, Some(L::HALF_MARGINS));
    when(m, t, go, L::GONE);
    Flow::Return
}

/// Beam. Original: `FinalBoss_Beam_071ee6`.
pub fn beam(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    m.write_u16(t + L::PRIO_ADD, 1);
    anim::alloc_entry(m, t, L::BEAM_GFX);
    anim::start(m, t, L::ANIM_BEAM);
    set_handler(m, t, L::BEAM_LOOP);
    beam_loop(m)
}

/// Original: `FinalBoss_Beam_071ee6` (`$071F08`).
pub fn beam_loop(m: &mut impl Machine) -> Flow {
    attached_loop(m, L::BEAM_DELTA, L::DEBRIS)
}

/// Released at the speed from `speed` (negated, and by side).
fn launch(m: &mut impl Machine, speed: u32, alloc: bool, script: u32, h: u32) {
    let t = m.task_register();
    m.spend(if alloc { 220 } else { 200 });
    set_bits(m, t + L::FLAGS_6B, L::FLAG_6B);
    let v = soldier::by_difficulty(m, t, speed).wrapping_neg();
    let vx = neg_if_left(m, t, v);
    m.write_u16(t + L::VEL_X, vx);
    attr_layer(m, t, L::DEBRIS_ATTR, L::FX_LAYER);
    if alloc {
        anim::alloc_entry(m, t, L::BEAM_GFX);
    }
    anim::start(m, t, script);
    set_handler(m, t, h);
}

/// Falls with collision; on contact or when destroyed, `explode`.
fn falling_loop(m: &mut impl Machine, explode: u32, margins: Option<u32>) -> Flow {
    let t = m.task_register();
    m.spend(if margins.is_some() { 136 } else { 116 });
    let at = regs_at(m);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    when(m, t, go, explode);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS2) & L::EXPLODE != 0;
    when(m, t, go, explode);
    let go = parent_gone(m, t);
    when(m, t, go, explode);
    let go = items::out_of_view_seen(m, t, margins);
    when(m, t, go, L::GONE);
    Flow::Return
}

/// The released beam. Original: `FinalBoss_Debris_071f72`.
pub fn debris(m: &mut impl Machine) -> Flow {
    launch(m, L::DEBRIS_SPEED, true, L::ANIM_DEBRIS, L::DEBRIS_LOOP);
    debris_loop(m)
}

/// Original: `FinalBoss_Debris_071f72` (`$071FC0`).
pub fn debris_loop(m: &mut impl Machine) -> Flow {
    falling_loop(m, L::SHIFT_EXPLODE[0], Some(L::HALF_MARGINS))
}

/// Out of view, removed. Original: `FinalBoss_FlameTail_FreeIfOffWorld_071ffc`.
pub fn flame_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let go = items::out_of_view_seen(m, t, Some(L::HALF_MARGINS));
    when(m, t, go, L::GONE);
    Flow::Return
}

/// Debris attached to the half. Original: `FinalBoss_WreckA_07201a`.
pub fn wreck_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    m.write_u16(t + L::PRIO_ADD, 1);
    anim::alloc_entry(m, t, L::BEAM_GFX);
    anim::start(m, t, L::ANIM_WRECK_A);
    set_handler(m, t, L::WRECK_A_LOOP);
    wreck_a_loop(m)
}

/// Original: `FinalBoss_WreckA_07201a` (`$07203C`).
pub fn wreck_a_loop(m: &mut impl Machine) -> Flow {
    attached_loop(m, L::WRECK_A_DELTA, L::WRECK_A_FALL)
}

/// Original: `FinalBoss_WreckA_Fall_0720a6`.
pub fn wreck_a_fall(m: &mut impl Machine) -> Flow {
    launch(m, L::WRECK_A_SPEED, false, L::ANIM_WRECK_A_FALL, L::WRECK_A_FALL_LOOP);
    wreck_a_fall_loop(m)
}

/// Original: `FinalBoss_WreckA_Fall_0720a6` (`$0720EA`).
pub fn wreck_a_fall_loop(m: &mut impl Machine) -> Flow {
    falling_loop(m, L::SHIFT_EXPLODE[1], Some(L::HALF_MARGINS))
}

/// Head debris. Original: `FinalBoss_WreckB_072144`.
pub fn wreck_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    anim::alloc_entry(m, t, L::WRECK_B_GFX);
    attr_layer(m, t, L::DEBRIS_ATTR, L::HALF_LAYER);
    anim::start(m, t, L::ANIM_WRECK_B);
    set_handler(m, t, L::WRECK_B_LOOP);
    wreck_b_loop(m)
}

/// Bursts once the head is brought down. Original: `FinalBoss_WreckB_072144`
/// (`$072176`).
pub fn wreck_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = owner(m, t);
    let down = m.read_u8(p + L::HEAD_STATE) == L::HEAD_DEAD;
    if branch(m, down) {
        return flush_explode(m);
    }
    m.spend(88 + 32 + 16 + 20 + 16);
    let x = m.read_u16(p + L::X).wrapping_add(m.read_u16(t + L::OFFSET[0]));
    m.write_u16(t + L::X, x);
    let y = m.read_u16(p + L::Y).wrapping_add(m.read_u16(t + L::OFFSET[1]));
    m.write_u16(t + L::Y, y);
    let go = anim::step(m, t);
    when(m, t, go, L::WRECK_B_FALL);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS2) & L::EXPLODE != 0;
    when(m, t, go, L::FLUSH_EXPLODE);
    let go = parent_gone(m, t);
    when(m, t, go, L::FLUSH_EXPLODE);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE);
    Flow::Return
}

/// Original: `FinalBoss_WreckB_Fall_0721ea`.
pub fn wreck_b_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(192);
    let v = soldier::by_difficulty(m, t, L::WRECK_B_SPEED[0]);
    let vx = neg_if_left(m, t, v);
    m.write_u16(t + L::VEL_X, vx);
    let a = soldier::by_difficulty(m, t, L::WRECK_B_SPEED[1]);
    let ax = neg_if_left(m, t, a);
    m.write_u16(t + L::ACC_X, ax);
    anim::start(m, t, L::ANIM_WRECK_B_FALL);
    set_handler(m, t, L::WRECK_B_FALL_LOOP);
    wreck_b_fall_loop(m)
}

/// Original: `FinalBoss_WreckB_Fall_0721ea` (`$072224`).
pub fn wreck_b_fall_loop(m: &mut impl Machine) -> Flow {
    falling_loop(m, L::FLUSH_EXPLODE, None)
}

/// Spark `k` (0 = `$072278`, 1 = `$07229C`). Original: `FinalBoss_Spark_07229c`.
pub fn spark(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 162 } else { 152 });
    let (vx, vy, ay) = L::SPARKS[k];
    let vx = player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
    anim::alloc_entry(m, t, L::SPARK_GFX);
    anim::start(m, t, L::ANIM_SPARK);
    set_handler(m, t, L::SPARK_LOOP);
    spark_loop(m)
}

/// Original: `FinalBoss_Spark_07229c` (`$0722D8`).
pub fn spark_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    let row = m.regs().d[4] as u16;
    let go = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    when(m, t, go, L::GONE);
    anim::step(m, t);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE);
    Flow::Return
}

/// One of four random explosions. Original: `FinalBoss_RandDispatch4_072306`.
pub fn rand_dispatch(m: &mut impl Machine) -> Flow {
    m.spend(80);
    let r = u32::from(rnd(m) & 3);
    Flow::Goto(m.read_u32(L::RAND_JUMPS + r * 4))
}

/// Slides forward and bursts. Original: `FinalBoss_ShiftX_Explode_07231e` (`k`
/// = 0) / `$072326` (1).
pub fn shift_explode(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 42 } else { 32 });
    let d = neg_here(m, t, L::SHIFT_X[k]);
    add16(m, t + L::X, d);
    flush_explode(m)
}

/// Original: `FinalBoss_FlushAndExplodeB_07233a`.
pub fn flush_explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    video::release_task_entries(m, t);
    attr_layer(m, t, L::EXPLODE_ATTR, 0);
    m.write_u32(t + L::ATTACKS, L::NO_ATTACKS);
    explosion::start(m, 5)
}

/// Original: `FinalBoss_ExplodeC_072364`.
pub fn explode_c(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    attr_layer(m, t, L::EXPLODE_ATTR, 0);
    m.write_u32(t + L::ATTACKS, L::NO_ATTACKS);
    explosion::start(m, 8)
}

/// Puff of smoke. Original: `FinalBoss_SmokePuff_072388`.
pub fn puff(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    attr_layer(m, t, L::PUFF_ATTR, L::HALF_LAYER);
    anim::alloc_entry(m, t, L::PUFF_GFX);
    anim::start(m, t, L::ANIM_PUFF);
    set_handler(m, t, L::PUFF_LOOP);
    puff_loop(m)
}

/// Original: `FinalBoss_SmokePuff_072388` (`$0723BA`).
pub fn puff_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE);
    Flow::Return
}

// --- Auxiliares -----------------------------------------------------------

/// Has it left the central band in its walking direction? Original:
/// `FinalBoss_InScreenByVel_0726d4` (C).
pub fn in_screen_by_vel(m: &mut impl Memory, t: u32) -> bool {
    let x = m.read_u16(t + L::X) as i16;
    let right = m.read_u16(t + L::VEL_X) as i16 > 0;
    m.spend(16 + 16 + 36);
    if branch(m, right) {
        return branch(m, x > L::SCREEN_X.1);
    }
    let out = branch(m, x < L::SCREEN_X.0);
    if !out {
        m.spend(10);
    }
    out
}

/// Is there a player in the box ahead (by the speed)? Only one frame in four.
/// Original: `FinalBoss_TargetAheadByVel_072702` (C).
pub fn target_ahead_by_vel(m: &mut impl Memory, t: u32) -> bool {
    m.spend(24 + 36);
    let skip = m.read_u8(L::FRAME) & 3 != 0;
    if branch(m, skip) {
        return false;
    }
    m.spend(28);
    let mut d = m.read_u8(t + L::FACING);
    let vx = m.read_u16(t + L::VEL_X) as i16;
    if branch(m, vx == 0) {
        return false;
    }
    if taken(m, vx > 0, 8) {
        d ^= 1;
    }
    m.spend(28 + 16);
    let bbox = if taken(m, d & 1 != 0, 20) { 0x2D_90DC } else { 0x2D_90D4 };
    let hit = pickup::player_in_box(m, t, bbox).is_some();
    !branch(m, !hit)
}

/// Has it touched the edge it walks to? Original:
/// `FinalBoss_EdgeFlagByVel_072750` (C).
pub fn edge_flag_by_vel(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 36);
    let vx = m.read_u16(t + L::VEL_X) as i16;
    let e = m.read_u8(t + L::EDGES);
    if branch(m, vx == 0) {
        return false;
    }
    m.spend(16);
    if branch(m, vx > 0) {
        return !branch(m, e & 1 == 0);
    }
    let hit = branch(m, e & 2 != 0);
    if !hit {
        m.spend(10);
    }
    hit
}

/// Counts for the root and copies its state (with `tick`, also the frames).
/// Original: `FinalBoss_SyncStateToParentAndTick_07279a` /
/// `FinalBoss_SyncStateToParent_0727c4`.
pub fn sync_parent(m: &mut impl Memory, t: u32, tick: bool) {
    m.spend(32);
    let linked = m.read_u8(t + L::LINKED) & 1 != 0;
    if !taken(m, linked, 24) {
        return;
    }
    let p = owner(m, t);
    if !taken(m, p != T::NIL, if tick { 48 } else { 36 }) {
        return;
    }
    let a = m.read_u8(p + L::ALIVE).wrapping_add(1);
    m.write_u8(p + L::ALIVE, a);
    if tick {
        let n = m.read_u8(p + L::TICKS).wrapping_add(1);
        m.write_u8(p + L::TICKS, n);
    }
    let s = m.read_u8(p + L::STATE);
    m.write_u8(t + L::STATE, s);
}

/// Counts the attack waits and picks the next one. Original:
/// `FinalBoss_TickAttackTimers_0727ea`.
pub fn tick_attack_timers(m: &mut impl Machine, t: u32) {
    m.spend(72);
    add16(m, t + L::CANNON_WAIT, 0xFFFF);
    let cannon = m.read_u16(t + L::CANNON_WAIT) as i16 <= 0;
    if taken(m, cannon, 32) {
        let busy = m.read_u8(t + L::CANNON_PHASE) != 0;
        branch(m, busy);
        pick_cannon_pattern(m, t);
    }
    add16(m, t + L::BEAM_WAIT, 0xFFFF);
    let beam = m.read_u16(t + L::BEAM_WAIT) as i16 <= 0;
    if taken(m, beam, 16) {
        let alone = m.read_u8(t + L::STATE) == 1;
        let cost = if branch(m, alone) { 16 } else { 26 };
        m.spend(cost);
        if alone {
            pick_beam_pattern_b(m, t);
        } else {
            pick_beam_pattern(m, t);
        }
    }
}

/// Orders to the four parts and the head (`+$84..+$87`, `+$83`).
fn orders(m: &mut impl Memory, t: u32, o: [u8; 5]) {
    for (f, v) in L::ORDERS.iter().zip(o) {
        m.write_u8(t + f, v);
    }
}

/// `cmpi #0` and, if not 0, `cmpi #1`, with their branches.
fn phase_cost(m: &mut impl Memory, phase: u8) {
    m.spend(16);
    if branch(m, phase != 0) {
        m.spend(16);
        branch(m, phase != 1);
    }
}

/// Cannon phases: prepare, fire (alternating parts) and rest. Original:
/// `FinalBoss_PickCannonPattern_07282c`.
pub fn pick_cannon_pattern(m: &mut impl Machine, t: u32) {
    let phase = m.read_u8(t + L::CANNON_PHASE);
    phase_cost(m, phase);
    match phase {
        0 => {
            let alone = m.read_u8(t + L::STATE) == 1;
            m.spend(16);
            let cost = if branch(m, alone) { 156 } else { 192 };
            m.spend(cost);
            if !alone {
                let n = soldier::by_difficulty(m, t, L::CANNON_BURSTS);
                m.write_u8(t + L::CANNON_LEFT, n as u8);
                let w = soldier::by_difficulty(m, t, L::CANNON_DELAY).wrapping_add(0x1E);
                m.write_u16(t + L::CANNON_WAIT, w);
                m.write_u8(t + L::CANNON_PHASE, 1);
                orders(m, t, [2, 2, 2, 0, 2]);
            } else {
                m.write_u8(t + L::CANNON_LEFT, 0x7F);
                let w = soldier::by_difficulty(m, t, L::CANNON_DELAY).wrapping_add(0x10);
                m.write_u16(t + L::CANNON_WAIT, w);
                m.write_u8(t + L::CANNON_PHASE, 1);
                orders(m, t, [2, 2, 0, 0, 2]);
            }
        }
        1 => {
            m.spend(76 + 60 + 40 + 16);
            orders(m, t, [3, 3, 0, 0, 0]);
            let odd = m.read_u8(t + L::CANNON_LEFT) & 1 != 0;
            if taken(m, odd, 60) {
                orders(m, t, [0, 0, 3, 0, 0]);
            }
            let mut w = soldier::by_difficulty(m, t, L::CANNON_DELAY).wrapping_add(0x1E);
            let pair = m.read_u8(t + L::STATE) != 1;
            if taken(m, pair, 8) {
                w = w.wrapping_add(0xFFF2);
            }
            m.write_u16(t + L::CANNON_WAIT, w);
            let n = m.read_u8(t + L::CANNON_LEFT).wrapping_sub(1);
            m.write_u8(t + L::CANNON_LEFT, n);
            if taken(m, (n as i8) < 0, 12) {
                m.write_u8(t + L::CANNON_PHASE, 2);
            }
        }
        _ => {
            m.spend(172);
            m.write_u8(t + L::CANNON_PHASE, 0);
            let w = soldier::by_difficulty(m, t, L::CANNON_REST);
            let r = rnd(m) & 0x3F;
            m.write_u16(t + L::CANNON_WAIT, w.wrapping_add(r));
            orders(m, t, [4, 4, 4, 0, 0]);
        }
    }
}

/// Beam phases. Original: `FinalBoss_PickBeamPattern_072996`.
pub fn pick_beam_pattern(m: &mut impl Machine, t: u32) {
    let phase = m.read_u8(t + L::BEAM_PHASE);
    phase_cost(m, phase);
    match phase {
        0 => {
            m.spend(192);
            let n = soldier::by_difficulty(m, t, L::BEAM_BURSTS);
            m.write_u8(t + L::BEAM_LEFT, n as u8);
            let w = soldier::by_difficulty(m, t, L::BEAM_DELAY).wrapping_add(0x1E);
            m.write_u16(t + L::BEAM_WAIT, w);
            m.write_u8(t + L::BEAM_PHASE, 1);
            orders(m, t, [0, 0, 0, 2, 3]);
        }
        1 => {
            m.spend(144);
            orders(m, t, [0, 0, 0, 3, 0]);
            let w = soldier::by_difficulty(m, t, L::BEAM_DELAY).wrapping_add(0x1E);
            m.write_u16(t + L::BEAM_WAIT, w);
            m.write_u8(t + L::BEAM_PHASE, 2);
        }
        _ => {
            m.spend(84 + 88);
            let w = soldier::by_difficulty(m, t, L::BEAM_DELAY).wrapping_add(0x1E);
            m.write_u16(t + L::BEAM_WAIT, w);
            let n = m.read_u8(t + L::BEAM_LEFT).wrapping_sub(1);
            m.write_u8(t + L::BEAM_LEFT, n);
            if taken(m, (n as i8) < 0, 84) {
                let w = soldier::by_difficulty(m, t, L::BEAM_REST);
                m.write_u16(t + L::BEAM_WAIT, w);
                let r = rnd(m) & 0x3F;
                add16(m, t + L::BEAM_WAIT, r);
            }
            m.write_u8(t + L::BEAM_PHASE, 0);
            orders(m, t, [0, 0, 0, 4, 0]);
        }
    }
}

/// Beam phases with a single half (faster). Original:
/// `FinalBoss_PickBeamPatternB_072a94`.
pub fn pick_beam_pattern_b(m: &mut impl Machine, t: u32) {
    let phase = m.read_u8(t + L::BEAM_PHASE);
    fn half(m: &mut impl Memory, t: u32) -> u16 {
        ((soldier::by_difficulty(m, t, L::BEAM_DELAY) as i16) >> 1) as u16
    }
    phase_cost(m, phase);
    m.spend(if phase == 1 { 148 } else { 152 });
    match phase {
        0 => {
            let w = half(m, t).wrapping_add(0x14);
            m.write_u16(t + L::BEAM_WAIT, w);
            m.write_u8(t + L::BEAM_PHASE, 1);
            orders(m, t, [0, 0, 0, 2, 0]);
        }
        1 => {
            orders(m, t, [0, 0, 0, 3, 0]);
            let w = half(m, t).wrapping_add(4);
            m.write_u16(t + L::BEAM_WAIT, w);
            m.write_u8(t + L::BEAM_PHASE, 2);
        }
        _ => {
            let w = half(m, t).wrapping_add(0xA);
            m.write_u16(t + L::BEAM_WAIT, w);
            m.write_u8(t + L::BEAM_PHASE, 1);
            orders(m, t, [0, 0, 0, 6, 0]);
        }
    }
}

/// Counts the head's wait; when over, with a player ahead resets it and answers
/// yes. Original: `FinalBoss_HeadTargetTimer_072b5a` (C).
pub fn head_target_timer(m: &mut impl Machine, t: u32) -> bool {
    m.spend(28);
    add16(m, t + L::CANNON_WAIT, 0xFFFF);
    let over = m.read_u16(t + L::CANNON_WAIT) as i16 <= 0;
    if !taken(m, over, 36) {
        m.spend(36);
        return false;
    }
    let hit = pickup::player_in_box(m, t, L::HEAD_BOX).is_some();
    if !taken(m, hit, 80) {
        m.spend(36);
        return false;
    }
    let r = (rnd(m) & 0x3F).wrapping_add(0x1E);
    m.write_u16(t + L::CANNON_WAIT, r);
    true
}

/// Part graphics by half, and timer. Original: `FinalBoss_PlayPartCry_072b96`.
pub fn play_part_cry(m: &mut impl Memory, t: u32) {
    m.spend(112);
    let p = owner(m, t);
    let right = m.read_u8(p + L::SIDE) != 0;
    taken(m, right, 4);
    let mut gfx = L::HALF_GFX[usize::from(right)];
    let loose = m.read_u8(t + L::LINKED) & 1 == 0;
    if taken(m, loose, 4) {
        gfx = L::HALF_GFX_ALT;
    }
    anim::alloc_entry(m, t, gfx);
    m.write_u16(t + L::TIMER_1C, L::TIMER_1C_INIT);
    slug::add_timer(m, t);
}

/// Sticks to the half with its priority added. Original:
/// `FinalBoss_CopyParentPosPrio_072bce`.
pub fn copy_parent_prio(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(56);
    let p = m5_boss::copy_parent(m, t);
    let d = m.read_u16(t + L::PRIO_ADD);
    add16(m, t + L::ATTR, d);
    p
}

/// Offset of the half's current pose. Original:
/// `FinalBoss_OffsetByLimbTable_072bde`.
pub fn offset_by_limb(m: &mut impl Memory, t: u32) {
    m.spend(150);
    let table = m.read_u32(t + L::LIMB_TABLE);
    let p = owner(m, t);
    let i = u32::from(m.read_u8(p + L::LIMB_POSE).wrapping_sub(1) & 0xF) * 4;
    let dy = m.read_u16(table + i + 2);
    add16(m, t + L::Y, dy);
    let v = m.read_u16(table + i);
    let dx = neg_if_left(m, t, v);
    add16(m, t + L::X, dx);
}

/// Reads and clears the part's order and looks up its state in `table`.
/// Original: `FinalBoss_FetchPartSprite_072c08` (C = there is one; `a0` = state).
pub fn fetch_order(m: &mut impl Memory, t: u32, table: u32) -> Option<u32> {
    m.spend(104);
    let v = u32::from(take_order(m, t) & 0xF);
    if !taken(m, v != 0, 36) {
        return None;
    }
    let h = m.read_u32(table + v * 4);
    let has = !branch(m, h == L::NO_ANIM);
    has.then_some(h)
}

/// For each player (if `t` allows it), looks at their box by side. Original:
/// `FinalBoss_HitTestPlayers_072c44`.
pub fn hit_test_players(m: &mut impl Memory, t: u32) {
    m.spend(16);
    for p in 0..2 {
        m.spend(20);
        let flag = tasks::player_probe_6b(m, t, p);
        if branch(m, flag.is_none()) {
            continue;
        }
        m.spend(4);
        if branch(m, flag != Some(0)) {
            continue;
        }
        // `$05E42A` leaves the player's task in `a0`.
        let e = m.read_u32(crate::layout::routine::PLAYER_TASKS + p * 4);
        let left = m.read_u8(t + L::FACING) & 1 != 0;
        m.spend(32 + 16);
        let k = usize::from(taken(m, left, 16));
        let sub = m.read_u32(e + L::PLAYER_BOXES[k]);
        box_overlap(m, t, sub);
    }
}

/// `cmp`/`blt` and `cmp`/`bgt` (the caller counts the first `cmp`).
fn out_of_range(m: &mut impl Memory, v: i16, lo: i16, hi: i16) -> bool {
    if branch(m, v < lo) {
        return true;
    }
    m.spend(4);
    branch(m, v > hi)
}

/// If `a` is in `t`'s box `+$94`, gives it its depth in `+$8E`. Original:
/// `Entity_CheckActiveBoxOverlap_072C98`.
pub fn box_overlap(m: &mut impl Memory, t: u32, a: u32) {
    m.spend(28);
    if !taken(m, a != T::NIL, 52 + 36) {
        return;
    }
    let b = m.read_u32(t + L::BOX);
    let facing = m.read_u8(t + L::FACING) & 1 != 0;
    let (mut x0, mut x1) = (m.read_u16(b), m.read_u16(b + 2));
    if taken(m, facing, 14) {
        (x0, x1) = (x1.wrapping_neg(), x0.wrapping_neg());
    }
    let x = m.read_u16(t + L::X);
    let ax = m.read_u16(a + L::X) as i16;
    if out_of_range(m, ax, x0.wrapping_add(x) as i16, x1.wrapping_add(x) as i16) {
        return;
    }
    m.spend(60);
    let y = m.read_u16(t + L::Y);
    let (y0, y1) = (m.read_u16(b + 4).wrapping_add(y), m.read_u16(b + 6).wrapping_add(y));
    let ay = m.read_u16(a + L::Y) as i16;
    if out_of_range(m, ay, y0 as i16, y1 as i16) {
        return;
    }
    m.spend(48 + 40);
    let left = m.read_u16(b);
    let mut d = left.wrapping_add(x).wrapping_sub(ax as u16);
    if taken(m, facing, 40) {
        d = (ax as u16).wrapping_sub(x.wrapping_sub(left));
    }
    let d = d.wrapping_neg().wrapping_add(y).wrapping_sub(ay as u16);
    m.write_u16(a + L::PLAYER_DEPTH, d);
}

// --- Calls from the scripts (they return the last child) -------------------

/// Child `h` with an offset (`dx` by side).
fn child_at(m: &mut impl Memory, t: u32, h: u32, dx: u16, dy: u16) -> u32 {
    let c = child(m, t, h);
    let dx = neg_if_left(m, t, dx);
    add16(m, c + L::X, dx);
    add16(m, c + L::Y, dy);
    c
}

/// Beam and casing. Original: `FinalBoss_SpawnBeamAndCasing_072d28`.
pub fn spawn_beam_and_casing(m: &mut impl Machine) -> u32 {
    let t = m.task_register();
    m.spend(228);
    let (b, c) = (L::BEAM_SPAWN[0], L::BEAM_SPAWN[1]);
    child_at(m, t, L::BEAM, b.0, b.1);
    let c = child_at(m, t, L::CASING, c.0, c.1);
    sound::play(m, L::SND_BEAM);
    c
}

/// Original: `FinalBoss_SpawnWreckAndFlame_072d78`.
pub fn spawn_wreck_and_flame(m: &mut impl Machine) -> u32 {
    let t = m.task_register();
    m.spend(132);
    child(m, t, L::WRECK_A);
    let c = child(m, t, L::FLAME);
    sound::play(m, L::SND_WRECK);
    c
}

/// Original: `FinalBoss_SpawnDebris2D91F8_072da4`.
pub fn spawn_debris(m: &mut impl Machine) -> u32 {
    let t = m.task_register();
    m.spend(68);
    spawner::install(m, t, L::DEBRIS_SPAWN);
    walker::spawn_shrapnel(m, t, L::SHRAPNEL, L::SHRAPNEL_COUNT)
}

/// Shrapnel and a column of 17 puffs of smoke. Original:
/// `FinalBoss_SpawnSmokeColumn_072db8`.
pub fn smoke_column(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(20 + 16);
    walker::spawn_shrapnel(m, t, L::SHRAPNEL, L::SHRAPNEL_COUNT);
    let mut c = 0;
    for i in 0..=L::SMOKE_COLUMN {
        m.spend(112);
        crate::cycles::branch(m, i != L::SMOKE_COLUMN);
        c = child(m, t, L::SMOKE);
        add16(m, c + L::Y, L::SMOKE_COLUMN_DY);
    }
    c
}

/// Attack with list B and a mark on the scenery. Original:
/// `FinalBoss_AttackThenDebris_072dea`.
pub fn attack_then_debris(m: &mut impl Machine) {
    let t = m.task_register();
    m.spend(116);
    m.write_u32(t + L::ATTACKS_B, L::ATTACK_LIST);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    m.write_u32(t + L::ATTACKS_B, L::NO_ATTACKS);
    scroll::blit_cells(m, t, L::ATTACK_CELLS);
}

/// Flash and cannon with a random trajectory (`b`: the high variant). Original:
/// `FinalBoss_SpawnCannonPair_072e14` / `FinalBoss_SpawnCannonPairB_072e80`.
pub fn spawn_cannon_pair(m: &mut impl Machine, b: bool) -> u32 {
    let t = m.task_register();
    m.spend(if b { 304 } else { 320 });
    let c = child(m, t, L::CANNON_B);
    let dx = neg_if_left(m, t, if b { 0x2C } else { 0x29 });
    m.write_u16(c + L::DELTA[0], dx);
    add16(m, c + L::DELTA[1], 0x1E);
    let r = rnd(m);
    let c = child(m, t, if b { L::CANNON_ALT } else { L::CANNON });
    if b {
        // Quirk of the original: the trajectory goes to the caller's `+$98`,
        // not the new cannon's.
        m.write_u8(t + L::SHOT, ((r & 7) + 8) as u8);
    } else {
        m.write_u8(c + L::SHOT, (r & 7) as u8);
        let s = m.read_u8(t + L::STATE);
        m.write_u8(c + L::STATE, s);
    }
    let dx = neg_if_left(m, t, if b { 0x2C } else { 0x25 });
    m.write_u16(c + L::DELTA[0], dx);
    m.write_u16(c + L::DELTA[1], 0x44);
    sound::play(m, L::SND_CANNON);
    c
}

/// Smoke and head debris. Original: `FinalBoss_SpawnSmokeAndWreckB_072ee8`.
pub fn spawn_smoke_and_wreck_b(m: &mut impl Machine) -> u32 {
    let t = m.task_register();
    m.spend(248);
    let c = child(m, t, L::PARA_SMOKE);
    let f = m.read_u8(c + L::FACING);
    m.write_u8(c + L::FACING, f ^ 1);
    let dx = neg_if_left(m, t, 0x18);
    add16(m, c + L::X, dx);
    add16(m, c + L::Y, 0x10);
    let c = child(m, t, L::WRECK_B);
    let dx = neg_if_left(m, t, 0x20);
    m.write_u16(c + L::OFFSET[0], dx);
    add16(m, c + L::OFFSET[1], 0x10);
    sound::play(m, L::SND_WRECK_B);
    c
}

/// Puff `k`. Original: `FinalBoss_SpawnPuffA_072f40` … `FinalBoss_SpawnPuffC_072f88`.
pub fn spawn_puff(m: &mut impl Machine, k: usize) -> u32 {
    let t = m.task_register();
    m.spend(112);
    let (dx, dy) = L::PUFFS[k];
    child_at(m, t, L::PUFF, dx, dy)
}
