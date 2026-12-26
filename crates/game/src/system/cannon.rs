//! Cannon (template `$3E`): advances to its place, aims and fires bursts of
//! projectiles alternating sides; at half health it breaks (changes scripts and
//! drops pieces) and when killed it is wrecked. Its projectiles take their
//! speed from a table, turn the pose with their angle and explode on the
//! ground.
//!
//! Original: `Cannon_*` (`$063EC6`–`$064532`), in
//! `asm/enemies/soldiers/sniper_camper_mortar_062008.s`.

use super::{anim, banner, explosion, fort, hits, items, manual_icons, motion, pickup, platforms, score, slug, sound, soldier, spawner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{cannon as L, collision as C, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Drawing attribute and layer.
fn attr_layer(m: &mut impl Memory, t: u32, attr: u16, layer: u16) {
    anim::set_attr(m, t, attr);
    let a = (m.read_u16(t + L::ATTR) & L::LAYER_KEEP) | layer;
    m.write_u16(t + L::ATTR, a);
}

fn set13(m: &mut impl Memory, t: u32, bits: u8, on: bool) {
    let f = m.read_u8(t + L::FLAGS2);
    m.write_u8(t + L::FLAGS2, if on { f | bits } else { f & !bits });
}

/// Follows the scene (`$02783A`).
fn scene(m: &mut impl Machine, t: u32) {
    platforms::move_with_scene(m, t);
}

/// Picks the script: by side and whether it is broken (with the time of picking
/// and starting it).
fn pose(m: &mut impl Memory, t: u32) -> (usize, usize) {
    let s = side(m, t);
    m.spend(16);
    if !branch(m, s != 0) {
        m.spend(10);
    }
    m.spend(16);
    let b = broken(m, t);
    let cost = if branch(m, b) { 36 } else { 46 };
    m.spend(cost);
    (s, usize::from(b))
}

fn side(m: &mut impl Memory, t: u32) -> usize {
    usize::from(m.read_u8(t + L::SIDE) & 1)
}

/// Template `$3E` (`k` = 0) and its variant with another box (`k` = 1).
/// Original: `Cannon_Tmpl3E_063ec6` (and its entry `+$12`).
pub fn start(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 42 } else { 32 } + 430);
    set13(m, t, L::FREE, true);
    m.write_u32(t + L::HITBOX, L::HITBOXES[k]);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TIMER_1C, L::TIMER_1C_INIT);
    slug::add_timer(m, t);
    let w = soldier::by_difficulty(m, t, L::WAIT_TABLE);
    m.write_u16(t + L::WAIT, w);
    let life = soldier::by_difficulty(m, t, L::LIFE_TABLE);
    m.write_u16(t + L::LIFE, life);
    m.write_u16(t + L::HALF_LIFE, ((life as i16) >> 1) as u16);
    m.write_u8(t + L::SIDE, 0);
    m.write_u8(t + L::BROKEN, 0);
    attr_layer(m, t, L::ATTR_BASE, L::LAYER);
    manual_icons::stop_motion(m, t);
    let c = tasks::spawn(m, L::PART, t);
    anim::copy_sprite_pos(m, t, c);
    m.write_u16(c + L::PART_PARAM, 0);
    let x = u16::from(m.read_u8(t + L::PARAM) & L::PARAM_MASK) << 4;
    m.write_u16(t + L::STOP_X, x);
    anim::start(m, t, L::ANIM_ENTER);
    set_handler(m, t, L::ENTER_LOOP);
    enter_loop(m)
}

/// Advances with the scene to its X. Original: `Cannon_Tmpl3E_063ec6+$B6`.
pub fn enter_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    scene(m, t);
    anim::step(m, t);
    let go = m.read_u16(t + L::X) as i16 <= m.read_u16(t + L::STOP_X) as i16;
    when(m, t, go, L::IDLE);
    m.spend(10);
    hit_check(m)
}

/// Still: aims when the script ends. Original: `Cannon_Idle_063f9e`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    set13(m, t, L::FREE, false);
    anim::start(m, t, L::ANIM_IDLE);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `Cannon_Idle_063f9e+$18`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::AIM);
    m.spend(10);
    hit_check(m)
}

/// Aims (script by side and whether it is broken). Original:
/// `Cannon_Fire_063fd0`.
pub fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let (s, b) = pose(m, t);
    anim::start(m, t, L::ANIM_AIM[s][b]);
    set_handler(m, t, L::AIM_LOOP);
    aim_loop(m)
}

/// Aims again if it breaks; on screen, fires when the wait ends. Original:
/// `Cannon_Fire_063fd0+$5C`.
pub fn aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene(m, t);
    anim::step(m, t);
    let go = break_check(m, t);
    when(m, t, go, L::AIM);
    let x = m.read_u16(t + L::X) as i16;
    m.spend(16);
    if !branch(m, x < L::FIRE_X.0) {
        m.spend(16);
        if !branch(m, x > L::FIRE_X.1) {
            m.spend(16);
            let go = wait_done(m, t);
            when(m, t, go, L::FIRE);
        }
    }
    m.spend(10);
    hit_check(m)
}

/// Changes side, unless there is a player ahead: then it prepares another burst
/// on the same one. Original: `Cannon_FireB_06406c`.
pub fn fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let ahead = target_ahead(m, t);
    if branch(m, ahead) {
        return rearm(m);
    }
    m.spend(44);
    let (s, b) = pose(m, t);
    anim::start(m, t, L::ANIM_FIRE[s][b]);
    let f = m.read_u8(t + L::SIDE) ^ 1;
    m.write_u8(t + L::SIDE, f);
    set_handler(m, t, L::FIRE_LOOP);
    fire_loop(m)
}

/// Original: `Cannon_FireB_06406c+$6A`.
pub fn fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::BURST_START);
    m.spend(10);
    hit_check(m)
}

/// Prepares the burst (shots by difficulty) and starts it. Original:
/// `Cannon_Rearm_0640f0`.
pub fn rearm(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    m.write_u16(t + L::SHOTS, 0);
    let n = soldier::by_difficulty(m, t, L::BURST_TABLE);
    m.write_u16(t + L::SHOTS_LEFT, n);
    burst(m)
}

/// One shot of the burst. Original: `Cannon_FireC_064104`.
pub fn burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    let w = soldier::by_difficulty(m, t, L::BURST_WAIT_TABLE);
    m.write_u16(t + L::WAIT, w);
    let (s, b) = pose(m, t);
    anim::start(m, t, L::ANIM_BURST[s][b]);
    set_handler(m, t, L::BURST_LOOP);
    burst_loop(m)
}

/// When the script ends, the next shot; with none left, aims again with a new
/// wait. Original: `Cannon_FireC_064104+$6C`.
pub fn burst_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 68) {
        set_handler(m, t, L::BURST);
        let n = m.read_u16(t + L::SHOTS).wrapping_add(1);
        m.write_u16(t + L::SHOTS, n);
        let left = m.read_u16(t + L::SHOTS_LEFT).wrapping_sub(1);
        m.write_u16(t + L::SHOTS_LEFT, left);
        if taken(m, left as i16 <= 0, 76) {
            set_handler(m, t, L::AIM);
            let w = soldier::by_difficulty(m, t, L::WAIT_TABLE);
            m.write_u16(t + L::WAIT, w);
        }
    }
    m.spend(10);
    hit_check(m)
}

/// Wrecked: its script, one step, removed on the next frame. Original:
/// `Cannon_Anim_0641b2`.
pub fn wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    anim::start(m, t, L::ANIM_WRECK);
    scene(m, t);
    anim::step(m, t);
    set_handler(m, t, L::FINISH);
    Flow::Return
}

/// End of every state: hits (points and sound), death and out of view.
/// Original: `Cannon_HitCheck_0641d2`.
pub fn hit_check(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 68) {
        score::award_by_attack(m, t);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        set13(m, t, L::FREE, false);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::WRECK);
    m.spend(40);
    let go = items::out_of_view(m, t, Some(L::MARGINS));
    when(m, t, go, L::FINISH);
    m.spend(16);
    Flow::Return
}

/// Removed with its children. Original: `Jsr5B6ThenJmpScheduler_06422a`.
pub fn kill(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// The projectile explodes. Original: `Cannon_Explode_064238`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    attr_layer(m, t, L::ATTR_WRECK, 0);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    explosion::start(m, 2)
}

/// Projectile: speed from the table by shot, attacks and graphics. Original:
/// `Cannon_Shell_06425c`.
pub fn shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(346);
    let k = u32::from(m.read_u16(t + L::SHOTS) & 3) * 6;
    let ay = m.read_u16(L::SHELL_TABLE + k + 2);
    m.write_u16(t + L::ACC_Y, ay);
    let vy = m.read_u16(L::SHELL_TABLE + k + 4);
    m.write_u16(t + L::VEL_Y, vy);
    let vx = m.read_u16(L::SHELL_TABLE + k);
    let vx = by_facing(m, t, vx).0;
    m.write_u16(t + L::VEL_X, vx);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::SHELL_FLAG_6B);
    m.write_u32(t + L::ATTACKS, L::SHELL_ATTACKS);
    for g in L::SHELL_GFX {
        anim::alloc_entry(m, t, g);
    }
    slug::clear_flags13(m, t);
    attr_layer(m, t, L::ATTR_FX, L::LAYER);
    anim::start(m, t, L::ANIM_SHELL);
    set_handler(m, t, L::SHELL_LOOP);
    shell_loop(m)
}

/// Flies; pose by the angle of its speed, alternates the sprite every frame and
/// attacks; explodes on the ground or when hit; removed out of view. Original:
/// `Cannon_Shell_06425c+$7E`.
pub fn shell_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let mut r = m.regs();
    r.a[5] = C::SCRATCH_BASE;
    m.set_regs(r);
    let at = (r.d[3] as u16, r.d[4] as u16);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    when(m, t, go, L::EXPLODE);
    m.spend(32);
    let vx = m.read_u16(t + L::VEL_X);
    let vy = m.read_u16(t + L::VEL_Y);
    let dx = if (vx as i16) < 0 { vx } else { vx.wrapping_neg() };
    if !branch(m, (vx as i16) < 0) {
        m.spend(4);
    }
    m.spend(52);
    let a = u16::from(banner::atan2(m, ((dx as i16) >> 4) as u16, ((vy as i16) >> 4) as u16));
    if !branch(m, a >= L::SHELL_ANGLE.0) {
        m.spend(4);
    }
    m.spend(8);
    if !branch(m, a <= L::SHELL_ANGLE.1) {
        m.spend(4);
    }
    m.spend(62);
    let a = (a as i16).clamp(L::SHELL_ANGLE.0 as i16, L::SHELL_ANGLE.1 as i16) as u16;
    m.write_u16(t + L::SHELL_POSE, (a - L::SHELL_ANGLE.0) >> 2);
    let odd = m.read_u8(L::FRAME) & 1 != 0;
    let odd = taken(m, odd, 12);
    m.spend(60);
    let spr = if odd { L::SPRITE_B } else { L::SPRITE_A };
    let v = m.read_u16(t + spr);
    m.write_u16(t + L::SPRITE, v);
    anim::step(m, t);
    let d1 = m.regs().d[1] as u8;
    let (o, a0, d1) = hits::run_attack_list_d1(m, t, d1);
    let mut r = m.regs();
    r.d[7] = o as i32 as u32;
    r.a[0] = a0;
    r.d[1] = (r.d[1] & 0xFFFF_FF00) | u32::from(d1);
    m.set_regs(r);
    let go = m.read_u8(t + L::FLAGS2) & L::EXPLODE_BIT != 0;
    when(m, t, go, L::EXPLODE);
    m.spend(40);
    let go = items::out_of_view_seen(m, t, Some(L::SHELL_MARGINS));
    when(m, t, go, L::KILL);
    m.spend(16);
    Flow::Return
}

/// Muzzle flash. Original: `Cannon_Flash_06437a`.
pub fn flash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    anim::alloc_entry(m, t, L::GFX);
    attr_layer(m, t, L::ATTR_FX, L::LAYER);
    anim::start(m, t, L::ANIM_FLASH);
    set_handler(m, t, L::FLASH_LOOP);
    flash_loop(m)
}

/// Original: `Cannon_Flash_06437a+$32`.
pub fn flash_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::KILL);
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::KILL);
    m.spend(16);
    Flow::Return
}

/// Counts down the wait; `true` at the end. Original: `Cannon_Timer_0643da`.
pub fn wait_done(m: &mut impl Memory, t: u32) -> bool {
    m.spend(28);
    let w = m.read_u16(t + L::WAIT).wrapping_sub(1);
    m.write_u16(t + L::WAIT, w);
    branch(m, w as i16 > 0);
    m.spend(36);
    w as i16 <= 0
}

/// Is there a player ahead on the current side? (it faces that side for a
/// moment). Original: `Cannon_Acquire_0643f4` (C = yes).
pub fn target_ahead(m: &mut impl Memory, t: u32) -> bool {
    m.spend(56);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING_SAVE, f);
    let s = m.read_u8(t + L::SIDE);
    m.write_u8(t + L::FACING, s);
    let c = pickup::any_player_ahead_timed(m, t);
    branch(m, c);
    m.spend(56);
    let f = m.read_u8(t + L::FACING_SAVE);
    m.write_u8(t + L::FACING, f);
    c
}

/// Is it broken? (breaks if due). Original: `Cannon_HitCheckB_064422`.
pub fn broken(m: &mut impl Memory, t: u32) -> bool {
    m.spend(32);
    break_check(m, t);
    let b = m.read_u8(t + L::BROKEN) & 1 != 0;
    branch(m, b);
    m.spend(36);
    b
}

/// At half health it breaks: sound and two pieces; `true` then. Original:
/// `Cannon_Die_06443c`.
pub fn break_check(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    let b = m.read_u8(t + L::BROKEN) & 1 != 0;
    if branch(m, b) {
        m.spend(36);
        return false;
    }
    m.spend(24);
    let more = m.read_u16(t + L::LIFE) as i16 > m.read_u16(t + L::HALF_LIFE) as i16;
    if branch(m, more) {
        m.spend(36);
        return false;
    }
    m.spend(144);
    sound::play(m, L::SND_BREAK);
    let b = m.read_u8(t + L::BROKEN);
    m.write_u8(t + L::BROKEN, b | 1);
    for d in L::BREAK_SPAWNS {
        spawner::install(m, t, d);
    }
    true
}

/// `v` negated when facing left (and whether it was). Original:
/// `Cannon_Offset_064486`.
pub fn by_facing(m: &mut impl Memory, t: u32, v: u16) -> (u16, bool) {
    m.spend(16);
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, left, 40) {
        return (v.wrapping_neg(), true);
    }
    m.spend(36);
    (v, false)
}

/// Shot (called from the script): sound, mirrored flash and projectile ahead
/// (`k` = 0, mirrored) or behind (`k` = 1). Returns the projectile. Original:
/// `Cannon_SpawnPair_06449e`, `Cannon_SpawnPairB_0644e8`.
pub fn spawn_pair(m: &mut impl Memory, t: u32, k: usize) -> u32 {
    m.spend(if k == 0 { 216 } else { 184 });
    sound::play(m, L::SND_FIRE);
    let f = tasks::spawn(m, L::FLASH, t);
    anim::copy_sprite_pos(m, t, f);
    if k == 0 {
        flip(m, f);
    }
    let s = tasks::spawn(m, L::SHELL, t);
    anim::copy_sprite_pos(m, t, s);
    let y = m.read_u16(s + L::Y).wrapping_add(L::SHELL_DY);
    m.write_u16(s + L::Y, y);
    let x = m.read_u16(s + L::X).wrapping_add(L::SHELL_DX[k]);
    m.write_u16(s + L::X, x);
    if k == 0 {
        flip(m, s);
    }
    let n = m.read_u16(t + L::SHOTS);
    m.write_u16(s + L::SHOTS, n);
    s
}

fn flip(m: &mut impl Memory, e: u32) {
    let f = m.read_u8(e + L::FACING) ^ 1;
    m.write_u8(e + L::FACING, f);
}

/// Installs the launcher of its descriptor (from the script). Original:
/// `Cannon_Register_064526`.
pub fn register(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(52);
    spawner::install(m, t, L::REGISTER_SPAWN)
}
