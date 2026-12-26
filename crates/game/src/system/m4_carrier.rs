//! Mission 4 entities: the transport that rises with the camera and its turret
//! (with mount and wheels), the soldiers it drops, the platform, the track, the
//! water with splashing, the rubble and the "camera floor" that raises the
//! scroll limit as the players advance. Original:
//! `asm/enemies/bosses/m4_carrier_boss_helpers_085134.s`
//! (`M4_PlatformSpawn_085134` … `M4_Turret_Shake_085ebc`).

use super::{anim, events, fort, fortress, hits, items, layer, manual_icons, motion, pickup, platforms, scroll, slug,
            soldier, sound, spawner, tasks, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{m4_carrier as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn parent(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + L::PARENT)
}

fn clear_bit(m: &mut impl Memory, a: u32, b: u8) {
    let v = m.read_u8(a) & !(1 << b);
    m.write_u8(a, v);
}

fn scroll_y(m: &mut impl Memory) -> i16 {
    m.read_u16(L::SCROLL_Y) as i16
}

/// Cell the original leaves in `d3`/`d4` for the movement with collision.
fn move_probe(m: &mut impl Machine, t: u32) -> bool {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at))
}

/// Starts script `k` (0–3) of the table, unless null.
fn start_from(m: &mut impl Memory, t: u32, table: u32, k: u8) {
    let s = m.read_u32(table + u32::from(k & 3) * 4);
    if taken(m, s != L::NIL, 16) {
        anim::start(m, t, s);
    }
}

/// Hit taken: sound by attack class, and bit 3 of `+$13` is cleared. Returns
/// whether there was one.
fn took_hit(m: &mut impl Memory, t: u32) -> bool {
    if fort::hit_side(m, t).is_none() {
        return false;
    }
    true
}

fn hit_feedback(m: &mut impl Memory, t: u32) {
    fort::hit_sound_always(m, t, L::HIT_SOUNDS);
    clear_bit(m, t + L::FLAGS_13, 3);
}

/// Applies attack box `attack` this frame.
fn attack_once(m: &mut impl Memory, t: u32, attack: u32, twice: bool) {
    m.write_u32(t + L::ATTACK, attack);
    slug::clear_flags13(m, t);
    if twice {
        slug::clear_flags13(m, t);
    }
    hits::run_attack_list(m, t);
}

/// Platform placed on screen. Original: `M4_PlatformSpawn_085134`.
pub fn platform(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(216);
    let c = tasks::spawn(m, L::PLATFORM, t);
    anim::copy_sprite_pos(m, t, c);
    m.write_u16(c + L::X, L::PLATFORM_X);
    let (_, y) = fortress::from_screen(m, L::PLATFORM_SCREEN.0, L::PLATFORM_SCREEN.1);
    m.write_u16(c + L::Y, y);
    m.write_u32(c + L::PARAMS, 0);
    m.write_u32(c + L::PARAMS_B, 0);
    m.write_u8(c + L::PARAMS, 0);
    m.write_u8(c + L::PARAMS + 1, L::PLATFORM_99);
    m.write_u8(c + L::FLAGS_11, 1);
    tasks::finish(m)
}

/// Transport: health by difficulty, creates the turret and waits for the camera
/// to reach its height. Original: `M4_Carrier_Init_085190`.
pub fn carrier(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180);
    anim::alloc_entry(m, t, L::CARRIER_GFX);
    let hp = soldier::by_difficulty(m, t, L::CARRIER_HP);
    m.write_u16(t + L::HP, hp);
    let c = tasks::spawn(m, L::TURRET, t);
    fort::place_child(m, t, c);
    m.write_u8(t + L::STATE_20, 0);
    m.write_u8(t + L::STATE_21, 0);
    m.write_u8(t + L::HIT_FLAG, 0);
    set_handler(m, t, L::CARRIER_WAIT);
    carrier_wait(m)
}

/// Original: `$0851D2`.
pub fn carrier_wait(m: &mut impl Machine) -> Flow {
    m.spend(32);
    let y = scroll_y(m);
    if branch(m, y > L::FIGHT_SCROLL) {
        return approach(m);
    }
    m.spend(48);
    let t = m.task_register();
    m.write_u8(L::CLEAR_10E39A, 0);
    platforms::move_with_scene(m, t);
    Flow::Return
}

/// Approaches (creates soldier launcher B) until the first hit. Original:
/// `M4_Carrier_Approach_0851f0`.
pub fn approach(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    tasks::spawn(m, L::DROPPER_B, t);
    m.write_u32(t + L::BOX, L::APPROACH_BOX);
    anim::start(m, t, L::S_APPROACH);
    set_handler(m, t, L::APPROACH_LOOP);
    approach_loop(m)
}

/// Original: `$085216`.
pub fn approach_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    m.write_u8(L::CLEAR_10E39A, 0);
    platforms::move_with_scene(m, t);
    m.write_u8(t + L::HIT_FLAG, 0);
    let go = took_hit(m, t);
    if taken(m, go, 164) {
        m.write_u8(t + L::HIT_FLAG, L::DONE);
        anim::start(m, t, L::S_APPROACH_HIT);
        hit_feedback(m, t);
        spawner::install(m, t, L::APPROACH_FX);
        set_handler(m, t, L::FIGHT);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Combat until out of health. Original: `M4_Carrier_Fight_085270`.
pub fn fight(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    sound::play(m, L::FIGHT_SOUND);
    layer::blit(m, L::FIGHT_BLIT);
    m.spend(28);
    set_handler(m, t, L::FIGHT_LOOP);
    fight_loop(m)
}

/// Original: `$08528C`.
pub fn fight_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    m.write_u8(L::CLEAR_10E39A, 0);
    platforms::move_with_scene(m, t);
    m.write_u8(t + L::HIT_FLAG, 0);
    let go = took_hit(m, t);
    if taken(m, go, 100) {
        m.write_u8(t + L::HIT_FLAG, L::DONE);
        anim::start(m, t, L::S_FIGHT_HIT);
        hit_feedback(m, t);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    if taken(m, go, 276 + 0) {
        m.write_u32(t + L::BOX, L::NIL);
        m.write_u8(t + L::STATE_20, L::DONE);
        scroll::blit_cells(m, t, L::WRECK_CELLS);
        for fx in L::WRECK_FX {
            spawner::install(m, t, fx);
        }
        m.write_u8(t + L::FLAG_74, L::DONE);
        attack_once(m, t, L::WRECK_ATTACK, true);
        set_handler(m, t, L::WRECK);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Wreck: tall sprites, mission watcher and waits for the turret to have fallen
/// (`+$21`). Original: `M4_Carrier_Wreck_085338`.
pub fn wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(172);
    m.write_u32(t + L::ATTACK, L::NIL);
    slug::clear_flags13(m, t);
    sound::play(m, L::WRECK_SOUND);
    wreck_sprites(m, 0);
    m.write_u8(t + L::FLAG_74, 0);
    events::spawn_watch(m, L::WRECK_WATCH, L::WRECK_WATCH_FLAG);
    layer::blit(m, L::WRECK_BLIT);
    m.spend(28);
    set_handler(m, t, L::WRECK_LOOP);
    wreck_loop(m)
}

/// Original: `$08537C`.
pub fn wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    m.write_u8(L::CLEAR_10E39A, 0);
    let on = m.read_u8(t + L::STATE_21) == L::DONE;
    if !branch(m, !on) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// The wreck's four tall sprites with palette `k`. Original:
/// `M4_SetupSprites4_085b7e` / `M4_SetupSprites4B_085bd8`.
pub fn wreck_sprites(m: &mut impl Memory, k: usize) {
    m.spend(144);
    for (i, &pal) in L::WRECK_PALETTES[k].iter().enumerate() {
        video::start_high_entry_anim(m, L::WRECK_SPRITES + i as u16, pal, 0xFFFF, 1);
    }
}

/// Turret: creates the wheels, is placed on screen and waits for the camera.
/// Original: `M4_Turret_Init_085394`.
pub fn turret(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(248);
    let c = tasks::spawn(m, L::WHEEL, t);
    let p = parent(m, t);
    let x = m.read_u16(p + L::X);
    m.write_u16(c + L::X, x);
    let y = m.read_u16(p + L::Y);
    m.write_u16(c + L::Y, y);
    let (x, y) = fortress::from_screen(m, L::TURRET_SCREEN.0, L::TURRET_SCREEN.1);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    anim::alloc_entry(m, t, L::TURRET_GFX);
    anim::start(m, t, L::S_TURRET);
    m.write_u16(t + L::ATTR, L::TURRET_ATTR);
    m.write_u32(t + L::SOLID, L::TURRET_SOLID);
    set_handler(m, t, L::TURRET_WAIT);
    turret_wait(m)
}

/// Original: `$0853EE`.
pub fn turret_wait(m: &mut impl Machine) -> Flow {
    m.spend(32);
    let y = scroll_y(m);
    if branch(m, y > L::FIGHT_SCROLL) {
        return turret_active(m);
    }
    m.spend(64);
    let t = m.task_register();
    super::contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    Flow::Return
}

/// Combat: moves between the edges, shakes, recoils when hit and falls when the
/// transport dies. Original: `M4_Turret_Active_085412`.
pub fn turret_active(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    manual_icons::stop_motion(m, t);
    clear_bit(m, t + L::FLAGS_12, 1);
    m.write_u32(t + L::ATTACK, L::NIL);
    slug::clear_flags13(m, t);
    tasks::spawn(m, L::MOUNT, t);
    set_handler(m, t, L::ACTIVE_LOOP);
    active_loop(m)
}

/// Original: `$08543C`.
pub fn active_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    super::contact::touch_players(m, t);
    move_probe(m, t);
    edge_check(m, t);
    shake(m, t);
    anim::step(m, t);
    knockback(m, t);
    let p = parent(m, t);
    let go = m.read_u8(p + L::STATE_20) == L::DONE;
    if taken(m, go, 96) {
        m.write_u32(t + L::BOX, L::NIL);
        spawner::install(m, t, L::DEATH_FX);
        set_handler(m, t, L::TURRET_DEATH);
    }
    m.spend(16);
    Flow::Return
}

/// Falls to the bottom and tells the transport. Original:
/// `M4_Turret_Death_085484`.
pub fn turret_death(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180);
    m.write_u32(t + L::BOX, L::NIL);
    sound::play(m, L::DEATH_SOUND);
    spawner::install(m, t, L::DEATH_FX_B);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::ACC_Y, L::DEATH_ACC);
    anim::start(m, t, L::S_DEATH);
    set_handler(m, t, L::DEATH_LOOP);
    death_loop(m)
}

/// Original: `$0854C0`.
pub fn death_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    move_probe(m, t);
    anim::step(m, t);
    let high = m.read_u16(t + L::Y) as i16 > L::DEATH_FLOOR;
    if !branch(m, high) {
        m.spend(36);
        let p = parent(m, t);
        m.write_u8(p + L::STATE_21, L::DONE);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Has the turret reached the edge it is heading for? On hitting the upper one
/// creates the effects of the bump and the smoke and starts to shake. Original:
/// `M4_Turret_EdgeCheck_085d32` (C = at the edge; nobody looks at it).
pub fn edge_check(m: &mut impl Memory, t: u32) -> bool {
    m.spend(64 + 36);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    let (_, sy) = fortress::to_screen(m, x, y);
    let sy = sy as i16;
    let up = m.read_u16(t + L::VEL_Y) & 0x8000 != 0;
    let up = branch(m, up);
    m.spend(8);
    if !up {
        if branch(m, sy > L::EDGE_LOW) {
            return false;
        }
        m.spend(10);
        return true;
    }
    if branch(m, sy < L::EDGE_HIGH) {
        return false;
    }
    m.spend(164);
    let c = spawner::install(m, t, L::EDGE_FX[0]);
    let y = m.read_u16(c + L::Y).wrapping_sub(8);
    m.write_u16(c + L::Y, y);
    let c = spawner::install(m, t, L::EDGE_FX[1]);
    let a = m.read_u16(c + L::ATTR).wrapping_sub(8);
    m.write_u16(c + L::ATTR, a);
    m.write_u8(t + L::SHAKE, L::EDGE_SHAKE);
    let c = tasks::spawn(m, L::SMOKE, t);
    anim::copy_sprite_pos(m, t, c);
    true
}

/// Shake: while `+$75` lasts, Y alternates ±1. Original:
/// `M4_Turret_Shake_085ebc`.
pub fn shake(m: &mut impl Memory, t: u32) {
    m.spend(16 + 16);
    let n = m.read_u8(t + L::SHAKE);
    if branch(m, n as i8 <= 0) {
        return;
    }
    let n = n - 1;
    m.write_u8(t + L::SHAKE, n);
    m.spend(36);
    let odd = branch(m, n & 1 != 0);
    m.spend(if odd { 12 } else { 22 });
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::Y, if !odd { y.wrapping_add(1) } else { y.wrapping_sub(1) });
}

fn push_dir(m: &mut impl Memory, t: u32, bit: bool) {
    let d = (m.read_u8(t + L::DIR_BITS) << 1) | u8::from(bit);
    m.write_u8(t + L::DIR_BITS, d);
}

fn turret_screen_y(m: &mut impl Memory, t: u32) -> i16 {
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    fortress::to_screen(m, x, y).1 as i16
}

/// Hit: recoil downwards (random by difficulty); without a hit, goes back up to
/// the edge. Original: `M4_Turret_Knockback_085da8` (with
/// `M4_Turret_Recoil_085e14`).
pub fn knockback(m: &mut impl Memory, t: u32) {
    m.spend(64);
    m.write_u32(t + L::BOX, L::KNOCK_BOX);
    m.write_u16(t + L::HP, L::KNOCK_HP);
    let none = fort::hit_side(m, t).is_none();
    if branch(m, none) {
        return recoil_or_stop(m, t);
    }
    m.spend(168);
    let v = soldier::by_difficulty(m, t, L::KNOCK_SPEED);
    m.write_u16(t + L::VEL_Y, v);
    anim::start(m, t, L::S_KNOCK);
    clear_bit(m, t + L::FLAGS_13, 3);
    sound::play(m, L::KNOCK_SOUND);
    let y = turret_screen_y(m, t);
    if branch(m, y <= L::EDGE_LOW) {
        return recoil(m, t);
    }
    m.spend(56);
    push_dir(m, t, false);
}

/// Not hit: rises to the upper edge and stops there. Original:
/// `M4_Turret_Recoil_085e14`.
pub fn recoil_or_stop(m: &mut impl Memory, t: u32) {
    m.spend(48);
    let y = turret_screen_y(m, t);
    if branch(m, y >= L::EDGE_HIGH) {
        return recoil_stop(m, t);
    }
    recoil(m, t)
}

/// Original: `M4_Turret_RecoilStop_085e4e`.
pub fn recoil_stop(m: &mut impl Memory, t: u32) {
    m.spend(68);
    push_dir(m, t, true);
    m.write_u16(t + L::VEL_Y, 0);
}

/// Original: `M4_Turret_RecoilLeft_085e2a`.
pub fn recoil(m: &mut impl Memory, t: u32) {
    m.spend(112);
    let v = soldier::by_difficulty(m, t, L::RECOIL_SPEED);
    m.write_u16(t + L::VEL_Y, v.wrapping_neg());
    push_dir(m, t, false);
}

/// Three-frame smoke with an attack box. Original: `M4_SmokePuff_0854e8`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::TIMER, L::SMOKE_TIME);
    set_handler(m, t, L::SMOKE_LOOP);
    smoke_loop(m)
}

/// Original: `$0854F4`.
pub fn smoke_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    platforms::move_with_scene(m, t);
    attack_once(m, t, L::SMOKE_ATTACK, true);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let on = (n as i16) < 0;
    if !branch(m, !on) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Mount: follows the turret and sounds when hit; ends with the transport.
/// Original: `M4_TurretMount_085526`.
pub fn mount(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_MOUNT);
    set_handler(m, t, L::MOUNT_LOOP);
    mount_loop(m)
}

/// Original: `$085538`.
pub fn mount_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    let p = parent(m, t);
    let x = m.read_u16(p + L::X);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(p + L::Y);
    m.write_u16(t + L::Y, y);
    anim::step(m, t);
    let go = took_hit(m, t);
    if taken(m, go, 52) {
        hit_feedback(m, t);
    }
    m.spend(48);
    let g = parent(m, p);
    let on = m.read_u8(g + L::STATE_21) == L::DONE;
    if !branch(m, !on) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Soldier launcher `k` (0 = normal, 1 = with parameters): creates one every so
/// often by difficulty while the transport lives. Original:
/// `M4_SoldierDropper_085584` / `M4_SoldierDropperB_085608`.
pub fn dropper(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(88);
    let (x, y) = fortress::from_screen(m, L::DROPPER_SCREEN[k].0, L::DROPPER_SCREEN[k].1);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    m.write_u16(t + L::TIMER, 0);
    set_handler(m, t, L::DROPPER_LOOP[k]);
    dropper_loop(m, k)
}

/// Original: `$0855A6` / `$08562A`.
pub fn dropper_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let p = parent(m, t);
    let on = m.read_u8(p + L::STATE_20) == L::DONE;
    if !branch(m, !on) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16 + 56);
    let busy = tasks::has_children(m, t);
    if branch(m, busy) {
        m.spend(16);
        return Flow::Return;
    }
    let n = m.read_u16(t + L::TIMER);
    m.spend(16);
    if !branch(m, n as i16 <= 0) {
        m.spend(22 + 16);
        m.write_u16(t + L::TIMER, n - 1);
        return Flow::Return;
    }
    m.spend(if k == 1 { 172 } else { 112 });
    let c = tasks::spawn(m, L::SOLDIER, t);
    fort::place_child(m, t, c);
    m.write_u8(c + L::FLAGS_11, 0);
    if k == 1 {
        for (i, &v) in L::SOLDIER_B_PARAMS.iter().enumerate() {
            m.write_u8(c + L::PARAMS + i as u32, v);
        }
    }
    let rate = soldier::by_difficulty(m, t, L::SOLDIER_RATE);
    m.write_u16(t + L::TIMER, rate);
    m.spend(16);
    Flow::Return
}

/// The turret's wheels. Original: `M4_Wheel_0856aa`.
pub fn wheel(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(126 + 40);
    for g in L::WHEEL_GFX {
        anim::alloc_entry(m, t, g);
    }
    let x = m.read_u16(t + L::X).wrapping_add(L::WHEEL_OFFSET.0);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(t + L::Y).wrapping_add(L::WHEEL_OFFSET.1);
    m.write_u16(t + L::Y, y);
    m.write_u8(t + L::FRAME, 0);
    start_from(m, t, L::WHEEL_FWD, 0);
    m.write_u16(t + L::ATTR, 0);
    set_handler(m, t, L::WHEEL_LOOP);
    wheel_loop(m)
}

/// Original: `$0856F8`.
pub fn wheel_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    platforms::move_with_scene(m, t);
    let s = m.read_u16(t + L::SPRITE_16);
    m.write_u16(t + L::SPRITE_14, s);
    let p = parent(m, t);
    let g = parent(m, p);
    let go = m.read_u8(g + L::HIT_FLAG) == L::DONE;
    if taken(m, go, 20) {
        let s = m.read_u16(t + L::SPRITE_18);
        m.write_u16(t + L::SPRITE_14, s);
    }
    m.spend(64);
    wheel_anim(m, t);
    let p = parent(m, t);
    let g = parent(m, p);
    let on = m.read_u8(g + L::STATE_20) == L::DONE;
    if !branch(m, !on) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Turns the wheel by the direction of the turret's speed. Original:
/// `M4_Wheel_Anim_085c32`.
pub fn wheel_anim(m: &mut impl Machine, t: u32) {
    m.spend(32 + 16);
    let p = parent(m, t);
    let v = m.read_u16(p + L::VEL_Y);
    if branch(m, v == 0) {
        m.spend(62 + 16);
        let f = m.read_u8(t + L::FRAME);
        start_from(m, t, L::WHEEL_FWD, f);
        anim::step(m, t);
        return;
    }
    m.spend(24);
    if !branch(m, v & 0x8000 != 0) {
        m.spend(98 + 10 + 16);
        let f = m.read_u8(t + L::FRAME).wrapping_sub(1) & 3;
        m.write_u8(t + L::FRAME, f);
        start_from(m, t, L::WHEEL_BACK, f);
        anim::step(m, t);
        return;
    }
    m.spend(16);
    let done = anim::step(m, t);
    if taken(m, done, 98 + 10) {
        let f = m.read_u8(t + L::FRAME).wrapping_add(1) & 3;
        m.write_u8(t + L::FRAME, f);
        start_from(m, t, L::WHEEL_FWD, f);
    }
}

/// Splash. Original: `M4_SplashFx_08573a`.
pub fn splash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    anim::alloc_entry(m, t, L::SPLASH_GFX);
    anim::start(m, t, L::S_SPLASH);
    m.write_u16(t + L::ATTR, 0);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, L::SPLASH_LOOP);
    splash_loop(m)
}

/// Original: `$085762`.
pub fn splash_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let on = anim::step(m, t);
    if !branch(m, !on) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Row of 20 track sections. Original: `M4_Rail_SpawnRow_08577a`.
pub fn rail_row(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + 28 + 8);
    for i in 0..L::RAIL_COUNT {
        m.spend(128);
        branch(m, i + 1 < L::RAIL_COUNT);
        let c = tasks::spawn(m, L::RAIL, t);
        fort::place_child(m, t, c);
        m.write_u8(c + L::STATE_21, i);
        let x = m.read_u16(t + L::X).wrapping_add(L::RAIL_STEP);
        m.write_u16(t + L::X, x);
    }
    set_handler(m, t, L::RAIL_DONE);
    tasks::finish(m)
}

/// Track section: when a player steps on it, it is drawn on the background and
/// ends. Original: `M4_Rail_Segment_0857b4`.
pub fn rail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::RAIL_LOOP);
    rail_loop(m)
}

/// Original: `$0857BA`.
pub fn rail_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    platforms::move_with_scene(m, t);
    let out = items::out_of_view(m, t, Some(L::RAIL_VIEW));
    if !branch(m, out) {
        m.spend(36);
        let none = pickup::player_in_box(m, t, L::RAIL_TOUCH).is_none();
        if branch(m, none) {
            m.spend(16);
            return Flow::Return;
        }
        m.spend(16);
        rail_blit(m, t);
    }
    m.spend(8);
    tasks::finish(m)
}

/// Draws section `+$21` (out of range, 0). Original: `M4_Rail_Blit_085d04`.
pub fn rail_blit(m: &mut impl Memory, t: u32) {
    m.spend(44);
    let mut i = m.read_u8(t + L::STATE_21);
    if taken(m, i as i8 >= L::RAIL_COUNT as i8, 4) {
        i = 0;
    }
    let cmd = m.read_u32(L::RAIL_BLITS + u32::from(i) * 4);
    m.spend(44);
    layer::blit(m, cmd);
    m.spend(16);
}

/// Creates both bodies of water (one per player). Original:
/// `M4_Water_Spawn2_0857f2`.
pub fn water_pair(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124 + 8);
    for h in L::WATER {
        let c = tasks::spawn(m, h, t);
        fort::place_child(m, t, c);
    }
    set_handler(m, t, L::WATER_DONE);
    tasks::finish(m)
}

/// Water of player `p`: if they touch it while moving, it splashes. Original:
/// `M4_Water_InitP1_085820` / `M4_Water_InitP2_08582a`.
pub fn water(m: &mut impl Machine, p: u8) -> Flow {
    let t = m.task_register();
    m.spend(if p == 0 { 22 } else { 12 });
    m.write_u8(t + L::STATE_20, p);
    water_body(m)
}

/// Original: `M4_Water_Body_085830`.
pub fn water_body(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_WATER);
    set_handler(m, t, L::WATER_LOOP);
    water_loop(m)
}

/// Original: `$085842`.
pub fn water_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let on = items::out_of_view(m, t, Some(L::RAIL_VIEW));
    if !branch(m, !on) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16 + 56);
    let busy = tasks::has_children(m, t);
    if branch(m, busy) {
        m.spend(16);
        return Flow::Return;
    }
    let pl = L::PLAYERS[usize::from(m.read_u8(t + L::STATE_20) != 0)];
    m.spend(40);
    taken(m, pl == L::PLAYERS[1], 24);
    m.spend(36);
    let inside = pickup::in_box(m, t, pl, L::WATER_TOUCH);
    if branch(m, !inside) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(16);
    let still = m.read_u16(pl + L::VEL_X) == 0;
    if branch(m, still) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(124);
    let c = tasks::spawn(m, L::SPLASH, t);
    let x = m.read_u16(pl + L::X);
    m.write_u16(c + L::X, x);
    let y = m.read_u16(pl + L::Y).wrapping_sub(L::SPLASH_DY);
    m.write_u16(c + L::Y, y);
    m.spend(16);
    Flow::Return
}

/// Rubble: four variants (`+$98`); shakes when a player touches it. Original:
/// `M4_Debris_Init_0858d0`.
pub fn debris(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    anim::alloc_entry(m, t, L::DEBRIS_GFX);
    m.write_u16(t + L::ATTR, 0);
    manual_icons::stop_motion(m, t);
    let f = m.read_u8(t + L::PARAMS + 1) & 1;
    m.write_u8(t + L::FLIP, f);
    debris_idle(m)
}

/// Original: `M4_Debris_Idle_0858f2`.
pub fn debris_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62 + 28);
    let k = m.read_u8(t + L::PARAMS);
    start_from(m, t, L::S_DEBRIS_IDLE, k);
    set_handler(m, t, L::DEBRIS_IDLE_LOOP);
    debris_idle_loop(m)
}

/// Original: `$08591E`.
pub fn debris_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = pickup::player_in_box(m, t, L::DEBRIS_TOUCH).is_some();
    when(m, t, go, L::DEBRIS_HIT);
    debris_tail(m, t)
}

fn debris_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(40);
    let on = items::out_of_view(m, t, Some(L::DEBRIS_VIEW));
    if !branch(m, !on) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `M4_Debris_Hit_08595e`.
pub fn debris_hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62 + 28);
    let k = m.read_u8(t + L::PARAMS);
    start_from(m, t, L::S_DEBRIS_HIT, k);
    set_handler(m, t, L::DEBRIS_HIT_LOOP);
    debris_hit_loop(m)
}

/// When the animation ends shakes again if a player is still touching it,
/// otherwise rests. Original: `$08598A`.
pub fn debris_hit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    if taken(m, go, 64) {
        set_handler(m, t, L::DEBRIS_HIT);
        let none = pickup::player_in_box(m, t, L::DEBRIS_TOUCH).is_none();
        when(m, t, none, L::DEBRIS_IDLE);
    }
    debris_tail(m, t)
}

/// Camera floor: goes through the height table and raises the scroll limit when
/// the players on the ground have passed the current one. Original:
/// `M4_CamFloor_Init_0859d4`.
pub fn cam_floor(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::STATE_20, 0);
    for a in L::FLOOR_LIMITS {
        m.write_u16(a, L::FLOOR_START);
    }
    m.write_u16(t + L::X, L::FLOOR_X);
    let go = m.read_u8(L::DEBUG_DIP) & 1 != 0;
    if taken(m, go, 36) {
        anim::start(m, t, L::S_FLOOR);
    }
    cam_floor_step(m)
}

/// Original: `M4_CamFloor_Step_085a08`.
pub fn cam_floor_step(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(66);
    let i = u32::from(m.read_u8(t + L::STATE_20)) * 2;
    let h = m.read_u16(L::FLOOR_HEIGHTS + i);
    let on = h == L::FLOOR_END;
    if !branch(m, !on) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(56);
    let (_, y) = fortress::from_screen(m, i as u16, h);
    m.write_u16(t + L::Y, y);
    set_handler(m, t, L::FLOOR_LOOP);
    cam_floor_loop(m)
}

/// Original: `$085A3A`.
pub fn cam_floor_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(272);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.write_u16(t + L::X, L::FLOOR_BOX_POS.0);
    m.write_u16(t + L::Y, L::FLOOR_BOX_POS.1);
    attack_once(m, t, L::FLOOR_ATTACK, true);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    platforms::move_with_scene(m, t);
    let go = m.read_u8(L::DEBUG_DIP) & 1 != 0;
    if taken(m, go, 16) {
        anim::step(m, t);
    }
    m.spend(16);
    let go = players_below(m, t);
    if taken(m, go, 36 + 72) {
        let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
        let (_, sy) = fortress::to_screen(m, x, y);
        let mut lim = sy.wrapping_sub(L::FLOOR_MARGIN);
        if taken(m, (lim as i16) < 0, 4) {
            lim = 0;
        }
        for a in L::FLOOR_LIMITS {
            m.write_u16(a, lim);
        }
        let n = m.read_u8(t + L::STATE_20).wrapping_add(1);
        m.write_u8(t + L::STATE_20, n);
        set_handler(m, t, L::FLOOR_STEP);
    }
    m.spend(16);
    Flow::Return
}

/// Mask of live players, on the ground (`+$5B` bit 7) and without bit 0 of
/// `+$13`. Original: `$05E55C`.
pub fn grounded_players(m: &mut impl Memory) -> u8 {
    m.spend(24 + 20 + 20);
    let mut mask = 0;
    for p in 0..2 {
        let e = tasks::player_task_if_alive(m, p);
        branch(m, e.is_none());
        if let Some(e) = e {
            m.spend(16);
            let live = m.read_u8(e + L::FLAGS_13) & 1 == 0;
            let grounded = m.read_u8(e + L::PLAYER_5B) & 0x80 != 0;
            if taken(m, live, 16) && taken(m, grounded, 8) {
                mask |= 1 << p;
            }
        }
    }
    mask
}

/// Are all the players on the ground (and playing) above `t`'s height?
/// Original: `M4_PlayersBelowY_085ace`.
pub fn players_below(m: &mut impl Memory, t: u32) -> bool {
    m.spend(24 + 36);
    let ty = m.read_u16(t + L::Y) as i16;
    let mask = grounded_players(m);
    if branch(m, mask == 0) {
        return false;
    }
    m.spend(8);
    if !branch(m, mask != 1) {
        return one_below(m, L::PLAYERS[0], ty, 10);
    }
    m.spend(8);
    if !branch(m, mask != 2) {
        return one_below(m, L::PLAYERS[1], ty, 10);
    }
    one_below(m, L::PLAYERS[0], ty, 0) && one_below(m, L::PLAYERS[1], ty, 0)
}

/// Is player `e` above `ty` and without the mark of `$032E08`? `last` = cost of
/// the branch it ends with.
fn one_below(m: &mut impl Memory, e: u32, ty: i16, last: u32) -> bool {
    let marked = m.read_u8(e + L::PLAYER_8D) & 0x02 != 0;
    // `$085B68`, which calls `$032E08`.
    m.spend(36 + 16 + 16 + 16 + 36);
    let bare = branch(m, !marked);
    m.spend(if bare { 20 } else { 30 });
    branch(m, marked);
    if branch(m, marked) {
        return false;
    }
    m.spend(24);
    let above = (m.read_u16(e + L::Y) as i16) < ty;
    if branch(m, above) {
        return false;
    }
    m.spend(last);
    true
}
