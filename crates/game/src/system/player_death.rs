//! Death of the player. By how they died (`+$58`) and whether on the ground or
//! in the air, a table picks the state: jumps back and falls, collapses in
//! smoke, falls into the water with a splash, bleeds… When the animation (or
//! the time) ends they disappear and their task is emptied; off the bottom of
//! the screen, falling into the void does the same at once.
//!
//! Original: `PlayerHandlerA/B` (`$033572`/`$033578`,
//! `asm/player/dispatch_033572.s`), `Player_Death_*`/`Player_DeathPit`
//! (`$0375D2`–`$037C72`, `asm/player/air_death_crouch_036632.s`),
//! `PlayerDeathFx_*` (`$039148`–`$039232`), `Player_SpawnBloodFx_033358`, the
//! blood `$03D842` and `Entity_NegIfFacing_05dca4`.

use super::{anim, collision, manual_icons, motion, platforms, player, player_air, player_ground, rng, slug, sound, tasks, video};
use crate::cycles::{branch, BRA, JSR, RTS};
use crate::layout::{player_death as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(16 + 12);
    m.write_u32(t + T::HANDLER, h);
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    m.spend(16 * bits.count_ones());
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn clear_vel(m: &mut impl Memory, t: u32) {
    m.spend(12 + 12);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, 0);
}

/// Takes one from counter `+$90`: has it reached 0? (With its `subi` and
/// `bne`.)
fn tick(m: &mut impl Memory, t: u32) -> bool {
    let n = m.read_u8(t + L::TIMER).wrapping_sub(1);
    m.write_u8(t + L::TIMER, n);
    m.spend(16);
    !branch(m, n != 0)
}

fn child(m: &mut impl Memory, t: u32, handler: u32) -> u32 {
    // The `lea`s of the blood and the smoke are long.
    m.spend(if matches!(handler, L::BLOOD_TASK | L::SMOKE_TASK) { 20 } else { 16 } + JSR + JSR);
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Death state by `+$58` in table `table` (0 = on the ground, 1 = in the air).
/// Original: `PlayerStateDispatch_033572`.
pub fn dispatch(m: &mut impl Machine, table: usize) -> Flow {
    let t = m.task_register();
    let mut kind = m.read_u8(t + L::KIND);
    m.spend(4 + BRA + 76);
    if !branch(m, kind < L::KIND_LIMIT) {
        m.spend(4);
        kind = L::KIND_CLAMP;
    }
    m.spend(36);
    let h = m.read_u32(L::TABLES[table] + u32::from(kind) * 4);
    Flow::Goto(h)
}

/// Horizontal speed `v` (reversed if facing left) in `+$28`. Original:
/// `Entity_NegIfFacing_05dca4`.
pub fn set_vx_facing(m: &mut impl Memory, t: u32, v: u16) -> u16 {
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    m.spend(16);
    let c = if branch(m, !left) { 0 } else { 4 };
    m.spend(c + 12 + RTS);
    let v = if left { v.wrapping_neg() } else { v };
    m.write_u16(t + L::VEL_X, v);
    v
}

/// Starts script `script` (with its header) and stops the movement.
fn start_script(m: &mut impl Memory, t: u32, script: u32) {
    m.spend(108);
    m.write_u8(t + L::BYTE_70, 0);
    let head = m.read_u32(script.wrapping_sub(4));
    m.write_u32(t + L::SCRIPT_HEAD, head);
    m.write_u8(t + L::BYTE_21, 0xFF);
    anim::start(m, t, script);
}

/// Common to nearly all the deaths: clears the state and starts `script`.
fn die(m: &mut impl Memory, t: u32, script: u32) {
    m.spend(12 + 12);
    m.write_u16(t + L::FIELD_7C, 0);
    m.write_u16(t + L::FIELD_7E, 0);
    set_bits(m, t + L::STATUS, L::STATUS_CLEAR, false);
    set_bits(m, t + L::FLAGS_13, L::DYING, true);
    start_script(m, t, script);
    m.spend(JSR);
    manual_icons::stop_motion(m, t);
}

/// Jump backwards.
fn jump_back(m: &mut impl Memory, t: u32) {
    // With another copy of the speed already set.
    m.spend(4 + JSR + 4 * 12);
    set_vx_facing(m, t, L::FALL_VEL_X);
    m.write_u16(t + L::VEL_Y, L::FALL_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::FALL_ACC_Y);
    m.write_u16(t + L::ACC_X, 0);
}

/// Advances the animation: has it ended? (With the `bcc` that branches if not.)
fn finished(m: &mut impl Machine, t: u32) -> bool {
    m.spend(JSR);
    let done = player::anim_done(m, t);
    !branch(m, !done)
}

/// Disappears when the animation ends or, otherwise, the time.
fn end_or_tick(m: &mut impl Machine, t: u32) {
    m.spend(JSR);
    let done = player::anim_done(m, t);
    if branch(m, done) || tick(m, t) {
        set_handler(m, t, L::DESPAWN);
        m.spend(BRA);
    }
}

/// Off the screen, falls into the void. Original:
/// `Player_Death_GroundTest_03761e`.
pub fn pit_check(m: &mut impl Machine, t: u32) {
    player_air::pit_check(m, t);
    m.spend(RTS);
}

fn scream(m: &mut impl Memory, t: u32) {
    let p2 = t != L::P1;
    m.spend(6);
    branch(m, p2);
    m.spend(4 + JSR);
    sound::play(m, L::SCREAM[usize::from(p2)]);
    if !p2 {
        m.spend(BRA);
    }
}

/// Landed? (`$027BC8`).
fn land(m: &mut impl Machine, t: u32) -> bool {
    let row = m.regs().d[4] as u16;
    m.spend(JSR);
    let landed = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    !branch(m, !landed)
}

/// In the water scene, if they fall into the water, they drown.
fn water_check(m: &mut impl Machine, t: u32) {
    let dry = m.read_u8(L::SCENE) != L::WATER_SCENE;
    m.spend(20);
    if branch(m, dry) {
        return;
    }
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.spend(32);
    if branch(m, (y as i16) >= L::WATER_Y) {
        return;
    }
    m.spend(24);
    let tile = collision::lookup_tile(m, t, x, y);
    if let Some((c, r)) = tile.frac {
        let mut regs = m.regs();
        regs.d[3] = (regs.d[3] & 0xFFFF_0000) | u32::from(c);
        regs.d[4] = (regs.d[4] & 0xFFFF_0000) | u32::from(r);
        m.set_regs(regs);
    }
    if !branch(m, tile.raw != L::WATER_TILE) {
        m.spend(JSR);
        player_air::publish_state(m, t);
    }
}

/// Death in smoke: scream and disappearing. Original: `Player_Death_0375d2`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    m.write_u8(t + L::BYTE_6C, 0xFF);
    child(m, t, L::SMOKE_TASK);
    m.spend(4 + JSR);
    sound::play(m, L::SMOKE_SOUND);
    start_script(m, t, L::SCRIPT_SMOKE);
    set_handler(m, t, L::SCREAM_NEXT);
    pit_check(m, t);
    Flow::Return
}

/// Screams and goes on to disappear. Original: `Player_Death_PlayMusic_03765a`.
pub fn scream_next(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_handler(m, t, L::DESPAWN);
    scream(m, t);
    m.spend(BRA);
    pit_check(m, t);
    Flow::Return
}

/// Nearly always, in smoke; otherwise, collapses with another effect. Original:
/// `Player_Death_Alt_037684`.
pub fn alt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR + 8);
    let smoky = rng::next(m).0 as u8 & L::ALT_ODDS != 0;
    if branch(m, smoky) {
        return smoke(m);
    }
    m.spend(12);
    m.write_u8(t + L::BYTE_6C, 0xFF);
    child(m, t, L::FX_ALT);
    let s = child(m, t, L::SMOKE_TASK);
    m.spend(12 + 16);
    m.write_u16(s + L::ATTR, L::SMOKE_ATTR);
    let y = m.read_u16(s + L::Y).wrapping_add(L::SMOKE_DY);
    m.write_u16(s + L::Y, y);
    m.spend(4 + JSR);
    sound::play(m, L::SMOKE_SOUND);
    die(m, t, L::SCRIPT_ALT);
    set_handler(m, t, L::ALT_LOOP);
    alt_loop(m)
}

/// Original: `Player_Death_Alt_037684+$A0`.
pub fn alt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    player::frame_common(m, t);
    m.spend(JSR);
    platforms::move_with_scene(m, t);
    if finished(m, t) {
        set_handler(m, t, L::DESPAWN);
    }
    pit_check(m, t);
    Flow::Return
}

/// Jumps backwards and falls. Original: `Player_Death_Fall_037778`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    die(m, t, L::SCRIPT_FALL);
    jump_back(m, t);
    set_handler(m, t, L::FALL_LOOP);
    fall_loop(m)
}

fn falling(m: &mut impl Machine, landed: u32) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::AIR, L::FALLING, true);
    m.spend(JSR);
    player::frame_common(m, t);
    if land(m, t) {
        set_handler(m, t, landed);
    }
    water_check(m, t);
    m.spend(JSR);
    player::anim_done(m, t);
    pit_check(m, t);
    Flow::Return
}

/// Original: `Player_Death_Fall_037778+$74`.
pub fn fall_loop(m: &mut impl Machine) -> Flow {
    falling(m, L::FALL_LANDED)
}

fn lying(m: &mut impl Machine, script: u32, next: u32) -> Flow {
    let t = m.task_register();
    clear_vel(m, t);
    start_script(m, t, script);
    m.spend(JSR);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, next);
    lying_loop(m)
}

fn lying_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    player::frame_common(m, t);
    m.spend(JSR);
    player_ground::move_ground(m, t);
    if finished(m, t) {
        set_handler(m, t, L::DESPAWN);
    }
    m.spend(RTS);
    Flow::Return
}

/// Lying on the ground. Original: `Player_Death_FallLanded_037874`.
pub fn fall_landed(m: &mut impl Machine) -> Flow {
    lying(m, L::SCRIPT_FALL_LANDED, L::FALL_LANDED_LOOP)
}

/// Original: `Player_Death_FallLanded_037874+$38`.
pub fn fall_landed_loop(m: &mut impl Machine) -> Flow {
    lying_loop(m)
}

/// Like [`fall`] with splash and ripple. Original:
/// `Player_Death_FallSpawnFx_0378c6`.
pub fn splash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    child(m, t, L::FX_RIPPLE);
    child(m, t, L::FX_SPLASH);
    die(m, t, L::SCRIPT_SPLASH);
    jump_back(m, t);
    set_handler(m, t, L::SPLASH_LOOP);
    splash_loop(m)
}

/// Original: `Player_Death_FallSpawnFx_0378c6+$94`.
pub fn splash_loop(m: &mut impl Machine) -> Flow {
    falling(m, L::SPLASH_LANDED)
}

/// Original: `Player_Death_FallLandedB_0379e2`.
pub fn splash_landed(m: &mut impl Machine) -> Flow {
    lying(m, L::SCRIPT_SPLASH_LANDED, L::SPLASH_LANDED_LOOP)
}

/// Original: `Player_Death_FallLandedB_0379e2+$38`.
pub fn splash_landed_loop(m: &mut impl Machine) -> Flow {
    lying_loop(m)
}

/// [`generic`] in front of everything. Original:
/// `Player_Death_PrioE000_037a34`.
pub fn front(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + BRA);
    m.write_u16(t + L::ATTR, L::ATTR_FRONT);
    generic(m)
}

/// Jumps backwards and disappears when the animation or the time ends.
/// Original: `Player_Death_Generic_037a3e`.
pub fn generic(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    die(m, t, L::SCRIPT_GENERIC);
    m.spend(12);
    m.write_u8(t + L::TIMER, L::TIMER_INIT);
    jump_back(m, t);
    set_handler(m, t, L::GENERIC_LOOP);
    generic_loop(m)
}

/// Original: `Player_Death_Generic_037a3e+$7A`.
pub fn generic_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::AIR, L::FALLING, true);
    m.spend(JSR);
    player::frame_common(m, t);
    if land(m, t) {
        clear_vel(m, t);
    }
    end_or_tick(m, t);
    m.spend(RTS);
    Flow::Return
}

/// Blood and [`timed`]. Original: `Player_Death_Blood_037af2`.
pub fn blood(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    spawn_blood(m, t);
    m.spend(4 + JSR);
    sound::play(m, L::BLOOD_SOUND);
    timed(m)
}

/// Collapses in place. Original: `Player_Death_Timed_037b00`.
pub fn timed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    die(m, t, L::SCRIPT_TIMED);
    m.spend(12);
    m.write_u8(t + L::TIMER, L::TIMER_INIT);
    set_handler(m, t, L::TIMED_LOOP);
    timed_loop(m)
}

/// Original: `Player_Death_Timed_037b00+$5A`.
pub fn timed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    player::frame_common(m, t);
    m.spend(JSR);
    let stopped = player_ground::move_ground(m, t);
    if !branch(m, !stopped) {
        clear_vel(m, t);
    }
    end_or_tick(m, t);
    m.spend(RTS);
    Flow::Return
}

/// The player's task is emptied (and its children go).
fn release(m: &mut impl Memory, t: u32) {
    // The `lea` of the empty routine is long.
    m.spend(JSR + JSR + 4 + 4 + JSR);
    tasks::kill_children(m, t);
    set_bits(m, t + L::FLAGS_5B, L::ACTIVE_5B, false);
    video::release_task_entries(m, t);
    set_handler(m, t, L::FREE);
    tasks::reset_in_place(m, t);
}

/// Falling into the void. Original: `Player_DeathPit_037b8e`.
pub fn pit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dying = m.read_u8(t + L::FLAGS_13) & L::DYING != 0;
    m.spend(16);
    if !branch(m, dying) {
        scream(m, t);
    }
    set_bits(m, t + L::FLAGS_13, L::DYING, true);
    m.write_u16(t + L::FIELD_7C, 0);
    m.write_u16(t + L::FIELD_7E, 0);
    m.spend(3 * 12 + 32);
    m.write_u8(t + L::TIMER, L::PIT_TIMER);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    set_handler(m, t, L::PIT_LOOP);
    pit_loop(m)
}

/// Original: `Player_DeathPit_037b8e+$52`.
pub fn pit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    m.spend(JSR);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    if tick(m, t) {
        m.spend(JSR);
        manual_icons::stop_motion(m, t);
        release(m, t);
    }
    m.spend(RTS);
    Flow::Return
}

/// Disappears after a while. Original: `Player_Death_Despawn_037c1a`.
pub fn despawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR + 2 * 12 + 32);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::FIELD_7C, 0);
    m.write_u16(t + L::FIELD_7E, 0);
    m.spend(12);
    m.write_u8(t + L::TIMER, L::TIMER_INIT);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    set_handler(m, t, L::DESPAWN_LOOP);
    despawn_loop(m)
}

/// Original: `Player_Death_Despawn_037c1a+$26`.
pub fn despawn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    platforms::move_with_scene(m, t);
    if tick(m, t) {
        release(m, t);
    }
    m.spend(RTS);
    Flow::Return
}

// --- efectos

/// Follows the player (with their tint `+$5C`); C = the animation has ended.
fn follow(m: &mut impl Machine, t: u32) -> bool {
    m.spend(JSR + 12 + 12 + 8 + 12 + 12);
    let (attr, x, y) = slug::owner_pos(m, t);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    let tint = m.read_u16(t + L::TINT);
    m.write_u16(t + L::ATTR, (attr & L::ATTR_KEEP) | tint);
    m.spend(JSR);
    anim::step(m, t)
}

/// Splash: while the player falls. Original: `PlayerDeathFx_Splash_039148`.
pub fn fx_splash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    anim::alloc_entry(m, t, L::FX_GFX);
    m.spend(20 + JSR);
    anim::start(m, t, L::FX_SCRIPT_SPLASH);
    m.spend(12);
    m.write_u16(t + L::TINT, 0);
    set_handler(m, t, L::FX_SPLASH_LOOP);
    fx_splash_loop(m)
}

/// Original: `PlayerDeathFx_Splash_039148+$22`.
pub fn fx_splash_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let done = follow(m, t);
    if !branch(m, !done) {
        set_handler(m, t, L::FX_FADE);
    }
    let o = m.read_u32(t + T::OWNER);
    m.spend(32);
    let falling = m.read_u8(o + L::AIR) & L::FALLING != 0;
    if !branch(m, falling) {
        set_handler(m, t, L::FX_FADE);
    }
    m.spend(RTS);
    Flow::Return
}

/// Goes out and ends. Original: `PlayerDeathFx_Loop_0391aa`.
pub fn fx_fade(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20 + JSR);
    anim::start(m, t, L::FX_SCRIPT_FADE);
    m.spend(12);
    m.write_u16(t + L::TINT, 0);
    set_handler(m, t, L::FX_FOLLOW);
    fx_follow(m)
}

/// Original: `PlayerDeathFx_Loop_0391aa+$18`.
pub fn fx_follow(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let done = follow(m, t);
    if !branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(RTS);
    Flow::Return
}

/// Ripple. Original: `PlayerDeathFx_Ripple_0391ee`.
pub fn fx_ripple(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    anim::alloc_entry(m, t, L::FX_GFX);
    m.spend(20 + JSR);
    anim::start(m, t, L::FX_SCRIPT_RIPPLE);
    m.spend(12);
    m.write_u16(t + L::TINT, L::FX_RIPPLE_TINT);
    set_handler(m, t, L::FX_RIPPLE_LOOP);
    m.spend(8);
    fx_follow(m)
}

/// Original: `PlayerDeathFx_Alt_039214`.
pub fn fx_alt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    anim::alloc_entry(m, t, L::FX_ALT_GFX);
    m.spend(20 + JSR);
    anim::start(m, t, L::FX_SCRIPT_ALT);
    set_handler(m, t, L::FX_ALT_LOOP);
    m.spend(8);
    fx_follow(m)
}

/// Blood, if setting `BLOOD` is on. Original: `Player_SpawnBloodFx_033358`.
pub fn spawn_blood(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let clean = m.read_u8(L::BLOOD_DIP) == 0;
    if !branch(m, clean) {
        child(m, t, L::BLOOD_TASK);
    }
    m.spend(RTS);
}

/// Blood stain: stays on the scenery. Original: `$03D842`.
pub fn blood_fx(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + JSR + BRA + 88);
    anim::start(m, t, L::BLOOD_SCRIPT);
    anim::alloc_entry(m, t, L::BLOOD_GFX);
    anim::set_attr(m, t, L::BLOOD_ATTR);
    let a = m.read_u16(t + L::ATTR);
    let a = ((a & L::ATTR_KEEP) | L::BLOOD_ATTR_SET).wrapping_add(L::BLOOD_ATTR_ADD);
    m.write_u16(t + L::ATTR, a);
    set_handler(m, t, L::BLOOD_LOOP);
    blood_fx_loop(m)
}

/// Original: `$03D87C`.
pub fn blood_fx_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    platforms::move_with_scene(m, t);
    m.spend(JSR);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(RTS);
    Flow::Return
}
