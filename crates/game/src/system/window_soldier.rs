//! Window soldier of the scripted building (mission 1): waits behind the
//! window; when that falls (the building's signal) opens the door and starts
//! leaning out on alternate sides: leans out and, if there is no player near
//! (in his box), throws grenades ([`super::scripted_prop::throw_frag`], from
//! his sprite script); if there is, hides for a few turns and comes back on the
//! other side. With the building already damaged (health below a quarter) waits
//! a random time before each time. Blinks when the building is hit and
//! collapses when it dies.
//!
//! His upper part is another task that follows him with the graphic he gives;
//! his sprite script can release flames and smoke.
//!
//! Original: `ScriptedProp_Child_Flash_075f3c+$08` (`$075F44`),
//! `ScriptedProp_Child_Timer_075fc8`, `ScriptedProp_Child_Parent_075ffc`,
//! `ScriptedProp_SpawnFlagAndInit_076012`, `ScriptedProp_Wall_*`,
//! `ScriptedProp_Child_RandDelay_0760f4`, `ScriptedProp_Tower*_*`,
//! `ScriptedProp_Door*_*`, `ScriptedProp_Child_Collapse_07646e`,
//! `ScriptedProp_Flag_Follow_0764b0`, `ScriptedProp_Cb_Spawn*`,
//! `ScriptedProp_Flame_Run_076766` and `ScriptedProp_Smoke_Rise_0767f4`
//! (`asm/enemies/bosses/m5tank_finalboss_scriptedprop_071ffc.s` and
//! `asm/props/fx_explosions_platforms_crew_076000.s`). The decompilation's
//! names `Tower`/`Door`/`Wall`/`Flag` are wrong: they are states of the soldier
//! and his upper part.

use super::{anim, explosion, hits, motion, pickup, scripted_prop, slug, soldier, spawner, tasks, turret, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{collision as C, task as T, window_soldier as L};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn parent(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn idle_sprite(m: &mut impl Memory, t: u32) {
    let v = m.read_u16(t + L::SPRITE_IDLE);
    m.write_u16(t + L::SPRITE, v);
}

/// Does the building still have more than a quarter of its health? (signed
/// comparison, like the original).
fn healthy(m: &mut impl Memory, t: u32) -> bool {
    let p = parent(m, t);
    (m.read_u16(p + L::P_HP_QUARTER) as i16) < (m.read_u16(p + L::P_HP) as i16)
}

/// Common to all the states: is placed, lowers his counter and blinks with the
/// building. Original: `ScriptedProp_Child_Flash_075f3c+$08` (`$075F44`; the
/// first 8 bytes of that label are an aiming box).
pub fn frame(m: &mut impl Memory, t: u32) {
    m.spend(60);
    let (x, y) = scripted_prop::clamp_screen_x(m, L::ANCHOR.0, L::ANCHOR.1);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    let n = m.read_u16(t + L::TIMER);
    if taken(m, n != 0, 16) {
        m.write_u16(t + L::TIMER, n - 1);
    }
    let p = parent(m, t);
    // Quirk of the original: bit 6 of `+$5B` is inherited from `a0`, which is
    // the building except when the palette has just changed (then it is
    // whatever `PalSlot_LoadListHi` leaves in `a0`).
    let mut a0 = p;
    let f13 = m.read_u8(t + L::FLAGS_13);
    let f5a = m.read_u8(t + L::DRAW_5A);
    m.spend(28);
    let hit = m.read_u8(p + L::P_HIT_NOW) != 0;
    if !branch(m, hit) {
        m.spend(16 + 26);
        if taken(m, f13 & L::FLASHING != 0, 48) {
            a0 = video::load_high_entries(m, L::PAL_NORMAL);
            let f = m.read_u8(t + L::FLAGS_13) & !L::FLASHING;
            m.write_u8(t + L::FLAGS_13, f);
        }
        m.write_u8(t + L::DRAW_5A, f5a & !L::DRAW_5A_HIT);
    } else {
        m.spend(16 + 16);
        if taken(m, f13 & L::FLASHING == 0, 48) {
            a0 = video::load_high_entries(m, L::PAL_FLASH);
            let f = m.read_u8(t + L::FLAGS_13) | L::FLASHING;
            m.write_u8(t + L::FLAGS_13, f);
        }
        let f = m.read_u8(t + L::DRAW_5A) | L::DRAW_5A_HIT;
        m.write_u8(t + L::DRAW_5A, f);
    }
    m.spend(16 + 16);
    let bit6 = m.read_u8(a0 + L::DRAW_5B) & L::DRAW_5B_BIT6 != 0;
    if taken(m, bit6, 16) {
        let f = m.read_u8(t + L::DRAW_5B) | L::DRAW_5B_BIT6;
        m.write_u8(t + L::DRAW_5B, f);
    }
}

/// Time until the next grenade: if any throws are left, uses up one. Original:
/// `ScriptedProp_Child_Timer_075fc8`.
pub fn reload(m: &mut impl Memory, t: u32) {
    m.spend(12 + 16);
    let n = m.read_u16(t + L::COUNT);
    let table = if taken(m, n != 0, 74) {
        m.write_u16(t + L::COUNT, n - 1);
        L::RELOAD_SHOT
    } else {
        m.spend(48);
        L::RELOAD_LAST
    };
    let v = soldier::by_difficulty(m, t, table);
    m.write_u16(t + L::TIMER, v);
}

/// If the building has died, collapses. Original:
/// `ScriptedProp_Child_Parent_075ffc`.
pub fn check_parent(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(32 + 16);
    let p = parent(m, t);
    let dead = m.read_u8(p + L::FLAGS_13) & L::DEAD != 0;
    when(m, t, dead, L::COLLAPSE);
    Flow::Return
}

/// State that starts a sprite script and goes to loop `next`.
fn enter(m: &mut impl Memory, t: u32, script: u32, next: u32) {
    m.spend(80);
    idle_sprite(m, t);
    anim::start(m, t, script);
    set_handler(m, t, next);
}

/// Typical loop: when the animation ends goes to `next`.
fn anim_then(m: &mut impl Machine, t: u32, next: u32) -> Flow {
    m.spend(34 + 10);
    frame(m, t);
    let go = anim::step(m, t);
    when(m, t, go, next);
    check_parent(m, t)
}

/// Loop of the hidden waits: repeats animation `script` until the turns run out
/// and goes to `next`.
fn repeat_then(m: &mut impl Machine, t: u32, script: u32, next: u32) -> Flow {
    m.spend(34 + 10);
    frame(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 12) {
        let n = m.read_u16(t + L::COUNT).wrapping_sub(1);
        m.write_u16(t + L::COUNT, n);
        if !branch(m, n != 0) {
            m.spend(38);
            set_handler(m, t, next);
        } else {
            m.spend(32);
            anim::start(m, t, script);
        }
    }
    check_parent(m, t)
}

/// Appears: his upper part, graphics, counter, and waits behind the window.
/// Original: `ScriptedProp_SpawnFlagAndInit_076012`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(192);
    tasks::spawn(m, L::OVERLAY, t);
    for g in L::GFX {
        anim::alloc_entry(m, t, g);
    }
    m.write_u16(t + L::TIMER_FIELD, L::TIMER_INIT);
    slug::add_timer(m, t);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    m.write_u16(t + L::COUNT, 0);
    m.write_u16(t + L::TIMER, 0);
    m.write_u8(t + L::WAITED, 0);
    set_handler(m, t, L::IDLE);
    Flow::Return
}

/// Behind the window. Original: `ScriptedProp_Wall_Idle_076056`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    enter(m, t, L::S_IDLE, L::IDLE_LOOP);
    idle_loop(m)
}

/// Loop of [`idle`]: when the window falls creates the door (child of the
/// building) and waits to open it. Original:
/// `ScriptedProp_Wall_Idle_076056+$16`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(82 + 16);
    frame(m, t);
    anim::step(m, t);
    let p = parent(m, t);
    let v = m.read_u8(p + L::LINK_11);
    m.write_u8(t + L::LINK_11, v);
    let open = m.read_u8(p + L::P_SIGNAL_GATE) != 0;
    if taken(m, open, 114) {
        tasks::spawn(m, L::GATE, p);
        m.write_u16(t + L::TIMER, L::OPEN_TIME);
        set_handler(m, t, L::WAIT_OPEN);
    }
    Flow::Return
}

/// Waits for the door to open. Original: `ScriptedProp_Wall_WaitTimer_0760a8`.
pub fn wait_open(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(66 + 16);
    idle_sprite(m, t);
    frame(m, t);
    anim::step(m, t);
    let go = m.read_u16(t + L::TIMER) == 0;
    when(m, t, go, L::APPEAR);
    Flow::Return
}

/// Appears in the door. Original: `ScriptedProp_Wall_Alt_0760c8`.
pub fn appear(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    enter(m, t, L::S_APPEAR, L::APPEAR_LOOP);
    appear_loop(m)
}

/// Loop of [`appear`] (without checking the building). Original:
/// `ScriptedProp_Wall_Alt_0760c8+$16`.
pub fn appear_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34 + 16);
    frame(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::AIM_B);
    Flow::Return
}

/// Random wait (by difficulty), then back to the stored state. Original:
/// `ScriptedProp_Child_RandDelay_0760f4`.
pub fn delay(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    let v = soldier::by_difficulty(m, t, L::DELAY_TABLE);
    m.write_u16(t + L::TIMER, v);
    idle_sprite(m, t);
    set_handler(m, t, L::DELAY_LOOP);
    delay_loop(m)
}

/// Loop of [`delay`] (the counter drops twice per frame: here and in
/// [`frame`]). Original: `ScriptedProp_Child_DelayThenResume_076100+$10`.
pub fn delay_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62 + 10);
    frame(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n as i16 <= 0, 36) {
        m.write_u8(t + L::WAITED, 1);
        let r = m.read_u32(t + L::RESUME);
        set_handler(m, t, r);
    }
    check_parent(m, t)
}

/// Leans out: with the building damaged waits once first (`WAITED`). Returns
/// `None` if it has jumped to the wait.
fn peek(m: &mut impl Machine, t: u32, scripts: [u32; 2], resume: u32, next_loop: u32) -> Option<Flow> {
    m.spend(60);
    idle_sprite(m, t);
    let hurt = !healthy(m, t);
    let script = if !branch(m, hurt) {
        m.spend(42);
        scripts[0]
    } else {
        m.write_u32(t + L::RESUME, resume);
        m.spend(28);
        let wait = m.read_u8(t + L::WAITED) == 0;
        if branch(m, wait) {
            return None;
        }
        m.spend(32);
        scripts[1]
    };
    m.spend(28);
    anim::start(m, t, script);
    set_handler(m, t, next_loop);
    Some(Flow::Return)
}

/// Loop of leaning out: when the animation ends, and without a counter, aims.
fn peek_loop(m: &mut impl Machine, t: u32, aim: u32) -> Flow {
    m.spend(34 + 10);
    frame(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 12) {
        let go = m.read_u16(t + L::TIMER) == 0;
        when(m, t, go, aim);
    }
    check_parent(m, t)
}

/// Leans out on side A. Original: `ScriptedProp_Tower_Idle_076138`.
pub fn peek_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    match peek(m, t, L::S_PEEK_A, L::PEEK_A, L::PEEK_A_LOOP) {
        Some(_) => peek_a_loop(m),
        None => delay(m),
    }
}

/// Loop of [`peek_a`]. Original: `ScriptedProp_Tower_Idle_076138+$42`.
pub fn peek_a_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    peek_loop(m, t, L::AIM_A)
}

/// Leans out on side B. Original: `ScriptedProp_TowerB_Idle_07622c`.
pub fn peek_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    match peek(m, t, L::S_PEEK_B, L::PEEK_B, L::PEEK_B_LOOP) {
        Some(_) => peek_b_loop(m),
        None => delay(m),
    }
}

/// Loop of [`peek_b`]. Original: `ScriptedProp_TowerB_Idle_07622c+$44`.
pub fn peek_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    peek_loop(m, t, L::AIM_B)
}

/// Aims: with a player inside the box (near) hides (`Some(false)`); otherwise,
/// decides how many grenades to throw (`Some(true)`). `None` if it has jumped
/// to the wait.
fn aim(m: &mut impl Machine, t: u32, resume: u32, shots: u32) -> Option<bool> {
    m.spend(60);
    idle_sprite(m, t);
    let hurt = !healthy(m, t);
    let bbox = if !branch(m, hurt) {
        m.spend(26);
        L::AIM_BOX_HEALTHY
    } else {
        m.write_u32(t + L::RESUME, resume);
        m.spend(28);
        let wait = m.read_u8(t + L::WAITED) == 0;
        if branch(m, wait) {
            return None;
        }
        m.spend(16);
        L::AIM_BOX_HURT
    };
    m.spend(16);
    let near = pickup::player_in_box(m, t, bbox).is_some();
    if branch(m, near) {
        return Some(false);
    }
    m.spend(48);
    let n = soldier::by_difficulty(m, t, shots);
    m.write_u16(t + L::COUNT, n);
    Some(true)
}

/// Aims from side A. Original: `ScriptedProp_Tower_Aim_07619a`.
pub fn aim_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    match aim(m, t, L::AIM_A, L::SHOTS_A) {
        None => delay(m),
        Some(false) => retreat_a(m),
        Some(true) => throw_a(m),
    }
}

/// Aims from side B. Original: `ScriptedProp_TowerB_Aim_076290`.
pub fn aim_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    match aim(m, t, L::AIM_B, L::SHOTS_B) {
        None => delay(m),
        Some(false) => retreat_b(m),
        Some(true) => throw_b(m),
    }
}

/// Throwing loop: at the end of each grenade, with no throws left leans out on
/// the other side; with some left and the time over, another.
fn throw_loop(m: &mut impl Machine, t: u32, again: u32, other: u32) -> Flow {
    m.spend(34 + 10);
    frame(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 12) {
        let last = m.read_u16(t + L::COUNT) == 0;
        if branch(m, last) {
            m.spend(28);
            set_handler(m, t, other);
        } else {
            m.spend(12 + 10);
            let go = m.read_u16(t + L::TIMER) == 0;
            when(m, t, go, again);
        }
    }
    check_parent(m, t)
}

/// Throws a grenade from side A. Original: `ScriptedProp_Tower_Fire_0761e6`.
pub fn throw_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(78);
    anim::start(m, t, L::S_THROW_A);
    reload(m, t);
    set_handler(m, t, L::THROW_A_LOOP);
    throw_a_loop(m)
}

/// Loop of [`throw_a`]. Original: `ScriptedProp_Tower_Fire_0761e6+$14`.
pub fn throw_a_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    throw_loop(m, t, L::THROW_A, L::PEEK_B)
}

/// Throws a grenade from side B. Original: `ScriptedProp_TowerB_Fire_0762dc`.
pub fn throw_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(78);
    anim::start(m, t, L::S_THROW_B);
    reload(m, t);
    set_handler(m, t, L::THROW_B_LOOP);
    throw_b_loop(m)
}

/// Loop of [`throw_b`]. Original: `ScriptedProp_TowerB_Fire_0762dc+$14`.
pub fn throw_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    throw_loop(m, t, L::THROW_B, L::PEEK_A)
}

/// Hides from side B. Original: `ScriptedProp_TowerB_Fire_0762dc+$46`
/// (`$076322`).
pub fn retreat_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    enter(m, t, L::S_RETREAT_B, L::RETREAT_B_LOOP);
    retreat_b_loop(m)
}

/// Loop of [`retreat_b`]. Original: `$076338`.
pub fn retreat_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    anim_then(m, t, L::HIDDEN_B)
}

/// Hidden for a few rounds (side B). Original: `ScriptedProp_Door_Open_076350`.
pub fn hidden_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    enter(m, t, L::S_HIDDEN_B, L::HIDDEN_B_LOOP);
    m.write_u16(t + L::COUNT, L::HIDE_LOOPS);
    hidden_b_loop(m)
}

/// Loop of [`hidden_b`]. Original: `ScriptedProp_Door_Open_076350+$1C`.
pub fn hidden_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    repeat_then(m, t, L::S_HIDDEN_B, L::RETURN_B)
}

/// Comes out of hiding to side A. Original: `ScriptedProp_Door_Close_07639a`.
pub fn return_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    enter(m, t, L::S_RETURN_B, L::RETURN_B_LOOP);
    return_b_loop(m)
}

/// Loop of [`return_b`]. Original: `ScriptedProp_Door_Close_07639a+$16`.
pub fn return_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    anim_then(m, t, L::PEEK_A)
}

/// Hides from side A. Original: `ScriptedProp_Door_Close_07639a+$2E`
/// (`$0763C8`).
pub fn retreat_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    enter(m, t, L::S_RETREAT_A, L::RETREAT_A_LOOP);
    retreat_a_loop(m)
}

/// Loop of [`retreat_a`]. Original: `$0763DE`.
pub fn retreat_a_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    anim_then(m, t, L::HIDDEN_A)
}

/// Hidden for a few rounds (side A). Original: `ScriptedProp_DoorB_Open_0763f6`.
pub fn hidden_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    enter(m, t, L::S_HIDDEN_A, L::HIDDEN_A_LOOP);
    m.write_u16(t + L::COUNT, L::HIDE_LOOPS);
    hidden_a_loop(m)
}

/// Loop of [`hidden_a`]. Original: `ScriptedProp_DoorB_OpenLoop_076400+$12`.
pub fn hidden_a_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    repeat_then(m, t, L::S_HIDDEN_A, L::RETURN_A)
}

/// Comes out of hiding to side B. Original: `ScriptedProp_DoorB_Close_076440`.
pub fn return_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    enter(m, t, L::S_RETURN_A, L::RETURN_A_LOOP);
    return_a_loop(m)
}

/// Loop of [`return_a`]. Original: `ScriptedProp_DoorB_Close_076440+$16`.
pub fn return_a_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    anim_then(m, t, L::PEEK_B)
}

/// Collapses with the building: when the animation ends, rubble and explosion.
/// Original: `ScriptedProp_Child_Collapse_07646e`.
pub fn collapse(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    idle_sprite(m, t);
    let f = m.read_u8(t + L::FLAGS_13) | L::DEAD;
    m.write_u8(t + L::FLAGS_13, f);
    anim::start(m, t, L::S_COLLAPSE);
    set_handler(m, t, L::COLLAPSE_LOOP);
    collapse_loop(m)
}

/// Loop of [`collapse`]. Original: `ScriptedProp_Child_Collapse_07646e+$1C`.
pub fn collapse_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    frame(m, t);
    let done = anim::step(m, t);
    if !taken(m, done, 56) {
        m.spend(16);
        return Flow::Return;
    }
    spawner::install(m, t, L::COLLAPSE_DEBRIS);
    video::release_task_entries(m, t);
    explosion::start(m, 5)
}

/// Upper part: follows the soldier (at the height of his hand) with his graphic
/// and posture; goes with him. Original: `ScriptedProp_Flag_Follow_0764b0`.
pub fn overlay(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = parent(m, t);
    let dead = m.read_u8(p + L::FLAGS_13) & L::DEAD != 0;
    if taken(m, dead, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(128 + 8);
    let x = m.read_u16(p + L::X);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(p + L::Y).wrapping_add(m.read_u16(p + L::HAND_DY));
    m.write_u16(t + L::Y, y);
    let a = m.read_u16(p + L::ATTR);
    m.write_u16(t + L::ATTR, a);
    let pose = m.read_u32(p + L::POSE);
    m.write_u32(t + L::OVERLAY_POSE, pose);
    let g = m.read_u16(p + L::GFX_ID);
    let old = m.read_u16(t + L::GFX_ID);
    if taken(m, g != old, 56) {
        m.write_u16(t + L::GFX_ID, g);
        video::release_task_entries(m, t);
        let g = m.read_u16(t + L::GFX_ID);
        anim::alloc_entry(m, t, g);
    }
    turret::draw(m, t);
    Flow::Return
}

/// Tests `t`'s attack list `list` once and leaves it empty.
fn hit_once(m: &mut impl Memory, t: u32, list: u32) {
    m.write_u32(t + L::ATTACKS, list);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    m.write_u32(t + L::ATTACKS, L::NO_ATTACKS);
}

/// Script call: releases a flame and tests its hit. Returns the flame.
/// Original: `ScriptedProp_Cb_SpawnFlame_07650e`.
pub fn spawn_flame(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(112);
    let f = tasks::spawn(m, L::FLAME, t);
    hit_once(m, t, L::FLAME_ATTACKS);
    f
}

/// Script call: releases smoke above and tests its hit. Original:
/// `ScriptedProp_Cb_SpawnSmoke_076536`.
pub fn spawn_smoke(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(176);
    let s = tasks::spawn(m, L::SMOKE, t);
    let x = m.read_u16(t + L::X);
    let y = m.read_u16(t + L::Y).wrapping_sub(L::SMOKE_DY);
    m.write_u16(s + L::X, x);
    m.write_u16(s + L::Y, y);
    hit_once(m, t, L::SMOKE_ATTACKS);
    s
}

/// Flame stuck to the soldier. Original: `ScriptedProp_Flame_Run_076766`.
pub fn flame(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    anim::alloc_entry(m, t, L::FLAME_GFX);
    m.write_u16(t + L::ATTR, 0);
    m.write_u8(t + L::BYTE_20, 0);
    anim::start(m, t, L::FLAME_SCRIPT);
    m.write_u32(t + L::ATTACKS, L::FLAME_HIT_ATTACKS);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::FLAME_LOOP);
    flame_loop(m)
}

/// Loop of [`flame`]: goes when its animation ends or the soldier dies; if its
/// script asks for it (`+$20`), changes the soldier's. Original:
/// `ScriptedProp_Flame_Run_076766+$32`.
pub fn flame_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    let p = parent(m, t);
    let x = m.read_u16(p + L::X).wrapping_sub(L::FLAME_DX);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(p + L::Y).wrapping_sub(L::FLAME_DY);
    m.write_u16(t + L::Y, y);
    let dead = m.read_u8(p + L::FLAGS_13) & L::DEAD != 0;
    if taken(m, dead, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    let done = anim::step(m, t);
    if taken(m, done, 8) {
        return tasks::finish(m);
    }
    m.spend(12 + 16);
    let go = m.read_u8(t + L::BYTE_20) != 0;
    if taken(m, go, 86) {
        m.write_u8(t + L::BYTE_20, 0);
        let p = parent(m, t);
        anim::start(m, p, L::FLAME_OWNER_SCRIPT);
    }
    Flow::Return
}

/// Smoke that rises to the left. Original: `ScriptedProp_Smoke_Rise_0767f4`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(208);
    anim::start(m, t, L::SMOKE_SCRIPT);
    anim::alloc_entry(m, t, L::SMOKE_GFX);
    let f = m.read_u8(t + L::FLAGS_12) | L::FLAGS_12_SMOKE;
    m.write_u8(t + L::FLAGS_12, f);
    m.write_u32(t + L::ATTACKS, L::SMOKE_HIT_ATTACKS);
    slug::clear_flags13(m, t);
    let v = soldier::by_difficulty(m, t, L::SMOKE_SPEED);
    m.write_u16(t + L::VEL_X, v.wrapping_neg());
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::SMOKE_LOOP);
    smoke_loop(m)
}

/// Loop of [`smoke`]: advances, hits and leaves by the left. Original:
/// `ScriptedProp_Smoke_Rise_0767f4+$44`.
pub fn smoke_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    move_probe(m, t);
    hits::run_attack_list(m, t);
    let out = m.read_u16(t + L::X).wrapping_add(L::SMOKE_CULL_DX) >= L::SMOKE_CULL_X;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Step with collision from the position in `d3`/`d4` (`$027CEE`).
pub fn move_probe(m: &mut impl Machine, t: u32) {
    let mut r = m.regs();
    r.a[5] = C::SCRATCH_BASE;
    m.set_regs(r);
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}
