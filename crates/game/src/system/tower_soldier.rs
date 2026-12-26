//! Soldier of the watchtower and of the bridge pillars: waits leaning out until
//! on screen and, with the player in sight, releases a mortar grenade (which
//! comes out of the ground, bursts, flashes and leaves a casing). If his piece
//! breaks he falls: takes a lying partner along, jumps, and if he touches
//! ground flees amid smoke; if hit in the air he just falls. If the soldier has
//! already fallen, the current grenade becomes a normal soldier.
//!
//! Original: `TowerSoldier_*` (`$05F384`–`$05F9FE`,
//! `asm/props/late_props_turrets_05e000.s`) and `Parent_CopyPos_05e4dc`.

use super::{anim, fort, hits, items, manual_icons, motion, pickup, platforms, scroll, slug, soldier, sound, tasks, turret};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{task as T, tower_soldier as L};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + L::OWNER)
}

fn add16(m: &mut impl Memory, a: u32, v: u16) {
    let x = m.read_u16(a).wrapping_add(v);
    m.write_u16(a, x);
}

fn faces_left(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & 1 != 0
}

fn at(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

fn child(m: &mut impl Memory, t: u32, handler: u32) -> u32 {
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Muffled hit sound (the blinking is removed).
fn ignore_hit(m: &mut impl Memory, t: u32) {
    fort::hit_side(m, t);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !L::HIT_FLASH);
}

fn owner_gone(m: &mut impl Memory, t: u32) -> bool {
    let o = owner(m, t);
    m.read_u8(o + L::STATE) == L::GONE
}

/// Tells the soldier he can fire again.
fn reload_owner(m: &mut impl Memory, t: u32) {
    let o = owner(m, t);
    m.write_u8(o + L::STATE, L::RELOAD);
}

/// The task is placed where its owner is. Original: `Parent_CopyPos_05e4dc`.
pub fn copy_owner_pos(m: &mut impl Memory, t: u32) {
    m.spend(72);
    let o = owner(m, t);
    for f in [L::X, L::Y] {
        let v = m.read_u16(o + f);
        m.write_u16(t + f, v);
    }
}

/// Has it left? Original: `Offworld_Box2C0EDE_05f9ac` (C).
pub fn off_world(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36 + 36);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    branch(m, !out);
    out
}

/// Original: `Offworld_Box2C0ED4_05f990` (C).
pub fn shot_off_world(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36 + 36);
    let out = items::out_of_view_seen(m, t, Some(L::MARGINS_SHOT));
    branch(m, !out);
    out
}

/// Original: `Offworld_Box2C0EE8_05f9c8` (C).
pub fn mate_off_world(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36 + 36);
    let out = items::out_of_view_seen(m, t, Some(L::MARGINS_B));
    branch(m, !out);
    out
}

fn leave(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let out = off_world(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Setup: leaning out, with his animation. `armed` = fires from the start (the
/// tower; the pillar enters at `$05F38A` without touching `MODE`). Original:
/// `TowerSoldier_Init_05f384`.
pub fn init(m: &mut impl Machine, armed: bool) -> Flow {
    let t = m.task_register();
    m.spend(164);
    if armed {
        m.spend(12);
        m.write_u8(t + L::MODE, L::ARMED);
    }
    anim::alloc_entry(m, t, L::GFX);
    for a in L::SCALE {
        m.write_u8(t + a, 0xFF);
    }
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::SCRIPT_IDLE);
    m.write_u8(t + L::COOLDOWN, 0);
    set_handler(m, t, L::LOOP);
    init_loop(m)
}

/// On coming on screen starts watching (or firing). Original:
/// `TowerSoldier_Init_05f384+$46`.
pub fn init_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    let far = m.read_u16(t + L::X) as i16 > L::WAKE_X;
    if branch(m, far) {
        return Flow::Return;
    }
    let armed = m.read_u8(t + L::MODE) == L::ARMED;
    m.spend(44);
    taken(m, armed, 28);
    set_handler(m, t, if armed { L::FIRE } else { L::WATCH });
    Flow::Return
}

/// Vigila. Original: `TowerSoldier_Watch_05f3f2`.
pub fn watch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::DOWN, 0);
    set_handler(m, t, L::WATCH_LOOP);
    watch_loop(m)
}

/// With the player in sight (and the wait over) launches a grenade. Original:
/// `TowerSoldier_Watch_05f3f2+$C`.
pub fn watch_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    ignore_hit(m, t);
    let left = faces_left(m, t);
    taken(m, left, 20);
    m.spend(16);
    let seen = pickup::player_in_box(m, t, L::SIGHT[usize::from(left)]).is_some();
    if taken(m, seen, 16) {
        let n = m.read_u8(t + L::COOLDOWN);
        if branch(m, n as i8 > 0) {
            m.spend(12);
            m.write_u8(t + L::COOLDOWN, n - 1);
        } else {
            m.spend(86);
            child(m, t, L::GRENADE);
            set_handler(m, t, L::FIRE);
        }
    }
    m.spend(32);
    let go = owner_gone(m, t);
    when(m, t, go, L::DIE);
    leave(m, t)
}

/// Waits for his grenade to end. Original: `TowerSoldier_Fire_05f482`.
pub fn fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::STATE, 0);
    set_handler(m, t, L::FIRE_LOOP);
    fire_loop(m)
}

/// Original: `TowerSoldier_Fire_05f482+$C`.
pub fn fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    ignore_hit(m, t);
    let armed = m.read_u8(t + L::MODE) == L::ARMED;
    let mut gone = false;
    if taken(m, armed, 32) {
        let g = owner_gone(m, t);
        gone = branch(m, g);
    }
    if !gone {
        m.spend(16);
        let up = m.read_u8(t + L::STATE) != L::GONE;
        gone = !branch(m, up);
    }
    if gone {
        m.spend(28);
        set_handler(m, t, L::DIE);
    }
    m.spend(16);
    let reload = m.read_u8(t + L::STATE) == L::RELOAD;
    if taken(m, reload, 40) {
        m.write_u8(t + L::COOLDOWN, L::COOLDOWN_INIT);
        set_handler(m, t, L::WATCH);
    }
    m.spend(32);
    let go = owner_gone(m, t);
    when(m, t, go, L::DIE);
    leave(m, t)
}

/// His piece has broken: jumps (with the lying partner) and causes damage on
/// falling. Original: `TowerSoldier_Die_05f508`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(240);
    child(m, t, L::INIT_B);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u16(t + L::ACC_Y, L::DIE_ACC_Y);
    m.write_u8(t + L::DOWN, L::GONE);
    anim::start(m, t, L::SCRIPT_DIE);
    m.write_u32(t + L::ATTACKS, L::DIE_ATTACKS);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::DIE_LOOP);
    die_loop(m)
}

/// On touching ground flees; if he hits someone he just falls. Original:
/// `TowerSoldier_Die_05f508+$56`.
pub fn die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 96);
    let at = at(m);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    when(m, t, go, L::FLEE);
    anim::step(m, t);
    trail(m, t);
    ignore_hit(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS_13) & L::ATTACK_HIT != 0;
    when(m, t, go, L::FALL);
    leave(m, t)
}

/// Leaves a platform trail under him (to be stood on). Original:
/// `TowerSoldier_OffsetPlus10_05f91e`.
pub fn trail(m: &mut impl Memory, t: u32) {
    m.spend(76);
    let (dx, dy, w) = L::TRAIL;
    let x = m.read_u16(t + L::X).wrapping_add(dx);
    let y = m.read_u16(t + L::Y).wrapping_add(dy);
    platforms::record(m, t, x, y, w);
}

/// Falls in front of the scenery until the animation ends. Original:
/// `TowerSoldier_Fall_05f5aa`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    m.write_u16(t + L::ATTR, L::ATTR_FALL);
    let a = m.read_u16(t + L::ACC_Y) as i16 >> 1;
    m.write_u16(t + L::ACC_Y, a as u16);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u32(t + L::ATTACKS, L::NO_ATTACKS);
    anim::start(m, t, L::SCRIPT_FALL);
    set_handler(m, t, L::FALL_LOOP);
    fall_loop(m)
}

/// Original: `TowerSoldier_Fall_05f5aa+$30`.
pub fn fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let at = at(m);
    motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    let done = anim::step(m, t);
    if branch(m, done) {
        m.spend(8);
        return tasks::finish(m);
    }
    leave(m, t)
}

/// Flees along the ground amid a column of smoke. Original:
/// `TowerSoldier_Flee_05f5fa`.
pub fn flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(232);
    platforms::move_with_scene(m, t);
    sound::play(m, L::SND_FLEE);
    m.write_u16(t + L::ATTR, L::ATTR_FLEE);
    let c = child(m, t, L::SMOKE_COLUMN);
    add16(m, c + L::ATTR, 1);
    scroll::blit_cells(m, t, L::FLEE_CELLS);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::SCRIPT_FLEE);
    set_handler(m, t, L::FLEE_LOOP);
    flee_loop(m)
}

/// Original: `TowerSoldier_Flee_05f5fa+$52`.
pub fn flee_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    motion::walk_c(m, t);
    anim::step(m, t);
    leave(m, t)
}

/// Lying partner: goes when the tower ends. Original:
/// `TowerSoldier_InitB_05f668`.
pub fn mate(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    anim::alloc_entry(m, t, L::GFX);
    for a in L::SCALE {
        m.write_u8(t + a, 0xFF);
    }
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::SCRIPT_B);
    set_handler(m, t, L::INIT_B_LOOP);
    mate_loop(m)
}

/// Original: `TowerSoldier_InitB_05f668+$2E`.
pub fn mate_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let o = owner(m, t);
    let g = owner(m, o);
    let gone = m.read_u8(g + L::STATE) == L::GONE;
    let out = branch(m, gone) || {
        m.spend(16);
        let off = mate_off_world(m, t);
        !branch(m, !off)
    };
    if out {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Mortar grenade: appears in front, rises to the surface. Original:
/// `TowerSoldier_Grenade_05f6c4`.
pub fn grenade(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40 + 92);
    anim::alloc_entry(m, t, L::GRENADE_GFX);
    let left = faces_left(m, t);
    taken(m, left, 4);
    let dx = L::GRENADE_DX[usize::from(left)];
    add16(m, t + L::X, dx);
    add16(m, t + L::Y, L::GRENADE_DY);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::SCRIPT_GRENADE);
    m.write_u16(t + L::VEL_Y, L::GRENADE_VEL_Y);
    loop {
        add16(m, t + L::Y, 0xFFFF);
        let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
        m.spend(52);
        let air = turret::kind_at(m, t, x, y) == 0;
        if !branch(m, air) {
            m.spend(40);
            break;
        }
    }
    m.write_u8(t + L::DOWN, 0);
    set_handler(m, t, L::GRENADE_LOOP);
    grenade_loop(m)
}

/// Off screen, the soldier can fire again.
fn shot_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let out = shot_off_world(m, t);
    if taken(m, out, 36) {
        reload_owner(m, t);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `TowerSoldier_Grenade_05f6c4+$5E`.
pub fn grenade_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::BURST);
    shot_tail(m, t)
}

/// If the soldier has already fallen, becomes a normal soldier with a flash.
fn to_soldier(m: &mut impl Memory, t: u32) {
    m.spend(84);
    set_handler(m, t, L::TO_SOLDIER);
    child(m, t, L::FLASH);
}

/// Hit taken: the soldier can fire again.
fn hit_reload(m: &mut impl Memory, t: u32) {
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 28) {
        reload_owner(m, t);
    }
}

/// Bursts and advances. Original: `TowerSoldier_GrenadeBurst_05f752`.
pub fn burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72 + 40);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::SCRIPT_BURST);
    let left = faces_left(m, t);
    let v = if taken(m, left, 4) { L::BURST_VEL_X.wrapping_neg() } else { L::BURST_VEL_X };
    m.write_u16(t + L::VEL_X, v);
    set_handler(m, t, L::BURST_LOOP);
    burst_loop(m)
}

/// Original: `TowerSoldier_GrenadeBurst_05f752+$2C`.
pub fn burst_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 32 + 16 + 16);
    let at = at(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
    hit_reload(m, t);
    let o = owner(m, t);
    let down = m.read_u8(o + L::DOWN) == L::GONE;
    if taken(m, down, 0) {
        to_soldier(m, t);
    }
    let go = near_owner(m, t);
    when(m, t, go, L::MUZZLE);
    soldier::check_death(m, t);
    shot_tail(m, t)
}

/// Is it next to its soldier? Original: `TowerSoldier_SpawnDebris_05f94c` (C).
pub fn near_owner(m: &mut impl Memory, t: u32) -> bool {
    let o = owner(m, t);
    m.spend(48 + 36);
    if !axis_near(m, t, o, L::X, L::NEAR.0) {
        return false;
    }
    m.spend(32);
    axis_near(m, t, o, L::Y, L::NEAR.1)
}

/// Does field `f` of `t` and `o` differ by `max` at most?
fn axis_near(m: &mut impl Memory, t: u32, o: u32, f: u32, max: i16) -> bool {
    let d = m.read_u16(o + f).wrapping_sub(m.read_u16(t + f));
    taken(m, d & 0x8000 != 0, 4);
    m.spend(8);
    !branch(m, super::barrel::abs16(d) as i16 > max)
}

/// Flash at the mortar's muzzle. Original: `TowerSoldier_Muzzle_05f7f4`.
pub fn muzzle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 108);
    copy_owner_pos(m, t);
    let left = faces_left(m, t);
    let dx = if taken(m, left, 4) { L::MUZZLE_DX.wrapping_neg() } else { L::MUZZLE_DX };
    add16(m, t + L::X, dx);
    add16(m, t + L::Y, L::MUZZLE_DY);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::SCRIPT_MUZZLE);
    set_handler(m, t, L::MUZZLE_LOOP);
    muzzle_loop(m)
}

/// Original: `TowerSoldier_Muzzle_05f7f4+$38`.
pub fn muzzle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16 + 32 + 16);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::SHELL);
    hit_reload(m, t);
    let o = owner(m, t);
    let down = m.read_u8(o + L::DOWN) == L::GONE;
    if taken(m, down, 16) {
        let done = m.read_u8(t + L::DOWN) == L::GONE;
        if !branch(m, done) {
            to_soldier(m, t);
        }
    }
    soldier::check_death(m, t);
    shot_tail(m, t)
}

/// Shell casing. Original: `TowerSoldier_Shell_05f8a8`.
pub fn shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::SCRIPT_SHELL);
    set_handler(m, t, L::SHELL_LOOP);
    shell_loop(m)
}

/// Original: `TowerSoldier_Shell_05f8a8+$18`.
pub fn shell_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16 + 16);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 0) {
        to_soldier(m, t);
    }
    hit_reload(m, t);
    soldier::check_death(m, t);
    shot_tail(m, t)
}

/// Script call: the soldier takes his piece as broken and lies down. Original:
/// `TowerSoldier_Helper_05f93a`.
pub fn give_up(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let o = owner(m, t);
    m.write_u8(o + L::STATE, L::GONE);
    m.write_u8(t + L::DOWN, L::GONE);
    Flow::Return
}
