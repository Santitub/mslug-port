//! Squad helpers called by the sprite scripts: publishing the member's state in
//! the shared block and creating the pairs, trios and effects that go with each
//! attack (the escorted pair, the patterned trio, the falling pair, the smoke,
//! the gliding attacker and the child of the final pose). Each setup copies the
//! task's position and adds an offset.
//!
//! Original: `asm/enemies/squad/spawn_states_041fb4.s`
//! (`Squad_WriteBackState_042040`, `SquadPair_Spawn*`,
//! `TrioSpawner_PatternedPair_042206`) and `SquadSpawn_*` ($0422EA…$042388).
//! Also the tasks of the escorted pair and of the final pose
//! (`asm/enemies/squad/children_handlers_041408.s`: `PairChild_*`,
//! `SquadChild_DespawnNoLink_0415A2`, `SquadChild_FinalPose_041BC6`) and
//! `Squad_SinCosVelocity_0420A4`.

use super::{anim, explosion, fort, hits, items, motion, platforms, slug, sound, soldier, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{anim as A, squad as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Registers left by `Squad_WriteBackState` (d0 = slot, d1 = state, d2 =
/// previous value, a0 = shared block).
pub struct WriteBack {
    pub slot: u16,
    pub state: u8,
    pub seen: u8,
    pub shared: u32,
}

/// Publishes the member's new state in its slot of the shared block, only if
/// the slot still has the last one it published. Original:
/// `Squad_WriteBackState_042040`.
pub fn write_back(m: &mut impl Memory, t: u32) -> WriteBack {
    m.spend(82);
    let state = m.read_u8(t + L::STATE);
    let shared = m.read_u32(t + L::SHARED);
    let slot = u16::from(m.read_u8(t + L::MEMBER) & 7) + L::SHARED_SLOTS;
    let seen = m.read_u8(shared + u32::from(slot));
    let same = seen == m.read_u8(t + L::PUBLISHED);
    if taken(m, same, 26) {
        m.write_u8(shared + u32::from(slot), state);
        m.write_u8(t + L::PUBLISHED, state);
    }
    m.spend(16);
    WriteBack { slot, state, seen, shared }
}

/// Creates a child `handler` at `t`'s position, offset by (dx, dy).
fn child_at(m: &mut impl Memory, t: u32, handler: u32, dx: u16, dy: u16) -> u32 {
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    add(m, c, A::X, dx);
    add(m, c, A::Y, dy);
    c
}

fn add(m: &mut impl Memory, t: u32, off: u32, v: u16) {
    let x = m.read_u16(t + off).wrapping_add(v);
    m.write_u16(t + off, x);
}

/// Sets a0 (last task created) and a1 (its routine), like the original.
fn set_a0(m: &mut impl Machine, a0: u32, a1: u32) {
    let mut r = m.regs();
    r.a[0] = a0;
    r.a[1] = a1;
    m.set_regs(r);
}

/// The two tasks of the escorted pair, separated by the distance. Returns the
/// second.
fn pair(m: &mut impl Machine, t: u32) -> u32 {
    m.spend(48);
    sound::play(m, L::PAIR_SOUND);
    let d = m.read_u16(t + L::DISTANCE) >> 1;
    taken(m, d > L::PAIR_DISTANCE_MAX, 4);
    let d = d.min(L::PAIR_DISTANCE_MAX);
    let at = L::PAIR_OFFSETS + (u32::from(d) << 2);
    let (dx, dy) = (m.read_u16(at), m.read_u16(at + 2));
    child_at(m, t, L::PAIR_A, dx, dy);
    let c = tasks::spawn(m, L::PAIR_B, t);
    anim::copy_sprite_pos(m, t, c);
    m.write_u16(c + L::DISTANCE, d);
    add(m, c, A::X, dx);
    add(m, c, A::Y, dy);
    c
}

/// Escorted pair that inherits the task's flags `+$7F`/`+$88` and publishes
/// state `$87`. `flag_7f`: what it sets first (entries `$0420E8` = 1 and
/// `$0420F6` = 0); `None` is entry `$0420FE`, which touches nothing first.
/// Original: `SquadPair_SpawnFlagged_0420E8` / `SquadPair_SpawnCore_0420FE`.
pub fn spawn_pair_core(m: &mut impl Machine, t: u32, flag_7f: Option<u8>) {
    m.spend(382);
    if let Some(f) = flag_7f {
        m.spend(if f == 0 { 24 } else { 34 });
        m.write_u8(t + L::FLAG_88, 0);
        m.write_u8(t + L::FLAG_7F, f);
    }
    let c = pair(m, t);
    let f = m.read_u8(t + L::FLAG_7F);
    m.write_u8(c + L::FLAG_7F, f);
    let f = m.read_u8(t + L::FLAG_88);
    m.write_u8(c + L::FLAG_88, f);
    m.write_u8(t + L::STATE, L::PAIR_STATE);
    // The original ends with `jsr Squad_WriteBackState`: a0 is left pointing at
    // the shared block, not at the child.
    let w = write_back(m, t);
    set_a0(m, w.shared, L::PAIR_B);
}

/// Escorted pair without publishing a state: the second task comes out with
/// `+$7F` = 0 and `+$88` = 1. Original: `SquadPair_SpawnPlain_042188` (and the
/// `bra` of `SquadPair_SpawnJoinTail_0420E4`).
pub fn spawn_pair_plain(m: &mut impl Machine, t: u32) {
    m.spend(338);
    let c = pair(m, t);
    m.write_u8(c + L::FLAG_7F, 0);
    m.write_u8(c + L::FLAG_88, 1);
    set_a0(m, c, L::PAIR_B);
}

/// Patterned trio: counter `+$9A` advances and picks one of 4 offsets; the
/// second task stores the chosen index. Original:
/// `TrioSpawner_PatternedPair_042206`.
pub fn spawn_trio(m: &mut impl Machine, t: u32) {
    m.spend(408);
    sound::play(m, L::TRIO_SOUND);
    let n = m.read_u16(t + L::PATTERN);
    m.write_u16(t + L::PATTERN, n.wrapping_add(1));
    let k = u16::from(m.read_u8(L::TRIO_PATTERN + u32::from(n & 0xF)) & 3);
    let at = L::TRIO_OFFSETS + (u32::from(k) << 2);
    let (dx, dy) = (m.read_u16(at), m.read_u16(at + 2));
    child_at(m, t, L::TRIO_A, dx, dy);
    let c = child_at(m, t, L::TRIO_B, dx, dy);
    m.write_u16(c + L::PATTERN, k);
    set_a0(m, c, L::TRIO_B);
}

/// Falling pair: the first moves `distance·32 − $40` to the left; the second, 8
/// px to the right and with the distance in `+$34`. Original:
/// `SquadSpawn_DropPair_0422EA`.
pub fn spawn_drop_pair(m: &mut impl Machine, t: u32) {
    m.spend(192);
    let a = child_at(m, t, L::DROP_A, 0, 0);
    let d = m.read_u16(t + L::DISTANCE);
    let off = (d << L::DROP_STEP_SHIFT).wrapping_sub(L::DROP_BIAS);
    add(m, a, A::X, off.wrapping_neg());
    let c = child_at(m, t, L::DROP_B, L::DROP_B_DX, 0);
    m.write_u16(c + L::ANGLE, d);
    set_a0(m, c, L::DROP_B);
}

/// Smoke at the task's position, with attribute `$E000`. Original:
/// `SquadSpawn_FxChild_042324`.
pub fn spawn_fx(m: &mut impl Machine, t: u32) {
    m.spend(80);
    let c = child_at(m, t, L::FX, 0, 0);
    m.write_u16(c + L::ATTR, L::FX_ATTR);
    set_a0(m, c, L::FX);
}

/// Gliding attacker (with sound), 10 px to the right and 40 up. Original:
/// `SquadSpawn_GlideAttacker_04233E`.
pub fn spawn_glide(m: &mut impl Machine, t: u32) {
    m.spend(116);
    sound::play(m, L::GLIDE_SOUND);
    let c = child_at(m, t, L::GLIDE, L::GLIDE_DX, L::GLIDE_DY);
    set_a0(m, c, L::GLIDE);
}

/// Child of the final pose: offset and with the task's X speed and Y
/// acceleration. Original: `SquadSpawn_FinalPoseChild_042366`.
pub fn spawn_final(m: &mut impl Machine, t: u32) {
    m.spend(136);
    let c = child_at(m, t, L::FINAL, L::FINAL_DX, L::FINAL_DY);
    for off in [L::VEL_X, L::ACC_Y] {
        let v = m.read_u16(t + off);
        m.write_u16(c + off, v);
    }
    set_a0(m, c, L::FINAL);
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn set_bit(m: &mut impl Memory, a: u32, b: u8) {
    let v = m.read_u8(a) | (1 << b);
    m.write_u8(a, v);
}

/// Sprite attribute and layer (bits 2–4 of `+$38`).
fn layer(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::LAYER_KEEP) | bits);
}

/// Cell the original leaves in `d3`/`d4` for the movement with collision.
fn cell(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// Kills the children and ends. Original: `Jsr5B6ThenJmpScheduler_040ef2`.
pub fn kill_and_finish(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Speed (`+$28`, `+$2A`) in direction `angle` (0–255) with the rate in `+$36`
/// (minimum $100). Original: `Squad_SinCosVelocity_0420A4`.
pub fn sincos_velocity(m: &mut impl Memory, t: u32, angle: u16) {
    m.spend(108);
    let i = u32::from(angle & 0xFF) * 2;
    let s = m.read_u16(L::SIN + i) as i16 as i32;
    let c = m.read_u16(L::COS + i) as i16 as i32;
    let mut speed = m.read_u16(t + L::SPEED) & 0x7FFF;
    if taken(m, speed as i16 <= L::MIN_SPEED as i16, 4) {
        speed = L::MIN_SPEED;
    }
    m.spend(224);
    let k = i32::from(speed as i16);
    m.write_u16(t + L::VEL_X + 2, ((s * k) >> 8) as u16);
    m.write_u16(t + L::VEL_X, ((c * k) >> 8) as u16);
}

/// Disappears without a box in a fire explosion. Original:
/// `SquadChild_DespawnNoLink_0415A2`.
pub fn despawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    layer(m, t, L::GONE_ATTR, 0);
    m.write_u32(t + L::BOX, T::NIL);
    explosion::start(m, 5)
}

/// Escorted pair A: an effect that moves with the scenery until its script ends
/// or it is out of view. Original: `PairChild_HandlerA_0415C6`.
pub fn pair_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    layer(m, t, L::CHILD_ATTR, L::CHILD_LAYER);
    anim::alloc_entry(m, t, L::PAIR_A_GFX);
    anim::start(m, t, L::PAIR_A_SCRIPT);
    pair_a_install(m)
}

/// Original: `PairChildA_InstallRun_0415F2`.
pub fn pair_a_install(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::PAIR_A_LOOP);
    pair_a_loop(m)
}

/// Original: `$0415F8`.
pub fn pair_a_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::KILL_AND_FINISH);
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::KILL_AND_FINISH);
    m.spend(16);
    Flow::Return
}

/// Escorted pair B: the projectile that leaves in the direction of its distance
/// (`+$76`) at a rate by difficulty. Original: `PairChild_HandlerB_041626`.
pub fn pair_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_bit(m, t + L::FLAGS_6B, 4);
    let plain = m.read_u8(t + L::FLAG_88) != 0;
    let speed = if !branch(m, plain) {
        m.spend(52);
        let parent = m.read_u32(t + L::SHARED);
        let fast = m.read_u8(parent + L::PARENT_7C) == 0xFF;
        taken(m, fast, 20);
        m.spend(26);
        let k = usize::from(fast);
        soldier::by_difficulty(m, t, L::PAIR_B_SPEED[k])
    } else {
        m.spend(36);
        soldier::by_difficulty(m, t, L::PAIR_B_SPEED_88)
    };
    m.spend(208);
    m.write_u16(t + L::SPEED, speed);
    let d = m.read_u16(t + L::DISTANCE);
    let angle = m.read_u16(L::PAIR_B_ANGLES.wrapping_add(d.wrapping_mul(2) as i16 as u32));
    sincos_velocity(m, t, angle);
    m.write_u32(t + L::ATTACK, L::PAIR_B_ATTACK);
    m.write_u32(t + L::BOX, L::PAIR_B_BOX);
    m.write_u16(t + L::HP, L::PAIR_B_HP);
    anim::alloc_entry(m, t, L::PAIR_B_GFX);
    slug::clear_flags13(m, t);
    let s = m.read_u32(L::PAIR_B_SCRIPTS.wrapping_add((d << 2) as i16 as u32));
    if taken(m, s != T::NIL, 16) {
        anim::start(m, t, s);
    }
    m.spend(80);
    layer(m, t, L::CHILD_ATTR, L::CHILD_LAYER);
    set_handler(m, t, L::PAIR_B_LOOP);
    pair_b_loop(m)
}

/// Original: `$0416DE`.
pub fn pair_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let plain = m.read_u8(t + L::FLAG_88) != 0;
    if taken(m, plain, 32) {
        set_bit(m, t + L::FLAGS_13, 6);
        let row = m.regs().d[4] as u16;
        let hit = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
        when(m, t, hit, L::DEATH_CRY);
        m.spend(10);
    } else {
        m.spend(16);
        let at = cell(m);
        let hit = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
        when(m, t, hit, L::DEATH_CRY);
    }
    anim::step(m, t);
    m.spend(28);
    let live = m.read_u8(t + L::FLAG_7F) == 0;
    if taken(m, live, 32) {
        hits::run_attack_list(m, t);
        let hit = m.read_u8(t + L::FLAGS_13) & 0x02 != 0;
        when(m, t, hit, L::DEATH_PLAIN);
        m.spend(32);
        let f = m.read_u8(t + L::FLAGS_13) & !0x08;
        m.write_u8(t + L::FLAGS_13, f);
        let dead = fort::dead(m, t);
        when(m, t, dead, L::DEATH_CRY);
    }
    m.spend(20);
    let out = items::out_of_view_seen(m, t, None);
    when(m, t, out, L::KILL_AND_FINISH);
    m.spend(16);
    Flow::Return
}

/// Death with a scream (and, if `+$7F`, a last attack). Original:
/// `PairChild_DeathCry_041762`.
pub fn death_cry(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    sound::play(m, L::DEATH_SOUND);
    let last = m.read_u8(t + L::FLAG_7F) != 0;
    if taken(m, last, 48) {
        m.write_u32(t + L::ATTACK, L::DEATH_ATTACK);
        slug::clear_flags13(m, t);
        hits::run_attack_list(m, t);
    }
    death_plain(m)
}

/// Death without a box, with a flash. Original: `PairChild_DeathPlain_041788`.
pub fn death_plain(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u32(t + L::BOX, T::NIL);
    layer(m, t, L::GONE_ATTR, 0);
    explosion::start(m, 8)
}

/// Child of the final pose: falls with its script and disappears on touching
/// ground or at the script's end. Original: `SquadChild_FinalPose_041BC6`.
pub fn final_pose(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::FINAL_GFX);
    anim::start(m, t, L::FINAL_SCRIPT);
    set_handler(m, t, L::FINAL_LOOP);
    final_pose_loop(m)
}

/// Original: `$041BE2`.
pub fn final_pose_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let at = cell(m);
    let hit = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    when(m, t, hit, L::DESPAWN);
    m.spend(16);
    let go = anim::step(m, t);
    when(m, t, go, L::DESPAWN);
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::KILL_AND_FINISH);
    m.spend(16);
    Flow::Return
}
