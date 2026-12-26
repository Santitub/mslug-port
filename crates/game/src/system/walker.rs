//! Walker (walking robot, template 42) and its shrapnel.
//!
//! The walker waits still until a player comes near from the left (or it is
//! woken with `WAKE`), advances and fires bursts with pauses by difficulty; in
//! modes 1 and 2 it advances directly until a player is in sight. Every frame
//! it checks whether it was hit (sound), has died (animates the fall), has lost
//! the ground (bursts into 16 pieces of shrapnel) or is out of view. Its
//! scripts call the helpers that release sparks, shrapnel, smoke and pieces.
//!
//! The pieces it releases (rubble, sheets, plates) leave at a random speed by
//! its facing, hit the ground and stay or burst; the damaging shrapnel
//! (`Frag_Debris`) counts its hits and, on falling, leaves a flame launcher.
//!
//! Original: `Walker_Tmpl42_06d654` … `Walker_SpawnSmokeCycle_06e4cc`
//! (`asm/enemies/soldiers/bazooka_rocketvehicle_walker_06a000.s`). The bouncing
//! shrapnel (`Frag_Scatter*`) is in [`super::shrapnel`].

use super::{anim, collision, contact, explosion, fort, hits, items, manual_icons, motion, pickup, platforms, player_ground, rng, scroll, shrapnel, slug, soldier, sound, spawner, tasks, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{walker as L, task as T, PLAYER_ENTITY};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// `jsr Entity_SetAttr` + `andi.w #$FFE3` / `ori.w #bits` of `ATTR`.
fn layer(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | bits);
}

fn dec16(m: &mut impl Memory, a: u32) -> i16 {
    let v = m.read_u16(a).wrapping_sub(1);
    m.write_u16(a, v);
    v as i16
}

/// Takes 1 from count `a`: has it reached 0? (the branch and, if so, `cost`).
fn taken_below(m: &mut impl Memory, a: u32, cost: u32) -> bool {
    let over = dec16(m, a) <= 0;
    taken(m, over, cost)
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn set_bit(m: &mut impl Memory, a: u32, bit: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | bit);
}

fn clear_bit(m: &mut impl Memory, a: u32, bit: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v & !bit);
}

fn struck(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FLAGS2) & L::STRUCK != 0
}

/// Child with routine `h` at `t`'s position.
fn child(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    let c = tasks::spawn(m, h, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// `d0` with the sign of `t`'s facing (negated if facing left). Original:
/// `$06E20C` (C = negated).
pub fn facing(m: &mut impl Memory, t: u32, d0: u16) -> u16 {
    m.spend(16);
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    let cost = if branch(m, !left) { 36 } else { 40 };
    m.spend(cost);
    if left { d0.wrapping_neg() } else { d0 }
}

// --- The walker ---------------------------------------------------------

/// Setup of template 42 with look variant (`a`, `b`) and mode: 0 waits for
/// someone to come near, 1 and 2 advance. Original: `Walker_Tmpl42_06d654` and
/// its 8 sibling entries.
pub fn template(m: &mut impl Machine, a: u8, b: u8, mode: u16) -> Flow {
    let t = m.task_register();
    m.spend(if b != 0 { 24 } else { 34 } + 38);
    m.write_u8(t + L::VARIANT_A, a);
    m.write_u8(t + L::VARIANT_B, b);
    init(m, t);
    m.write_u16(t + L::MODE, mode);
    if mode == 0 { wait(m) } else { advance(m) }
}

/// Ground, graphics, health by difficulty, boxes, range, layer, look and the
/// child shadow. Original: `Walker_Init_06d6ee`.
pub fn init(m: &mut impl Machine, t: u32) {
    m.spend(216 + 98 + 96);
    collision::snap_to_ground(m, t);
    manual_icons::stop_motion(m, t);
    shrapnel::alloc_gfx(m, t);
    m.write_u16(t + L::SPRITE_W, 8);
    slug::add_timer(m, t);
    let hp = soldier::by_difficulty(m, t, L::HP_TABLE);
    m.write_u16(t + L::HP, hp);
    m.write_u16(t + L::HP_INIT, hp);
    m.write_u32(t + L::HITBOX, L::HITBOX_INIT);
    m.write_u32(t + L::CONTACT_BOX, L::CONTACT_INIT);
    m.write_u8(t + L::BUSY, 0);
    m.write_u16(t + L::WAKE, 0);
    let mut r = m.read_u8(t + L::RANGE_PARAM);
    if taken(m, r == 0, 4) {
        r = L::RANGE_DEFAULT;
    }
    m.write_u16(t + L::RANGE, u16::from(r) << 4);
    layer(m, t, L::ATTR_A, L::LAYER);
    let go = m.read_u8(t + L::ALT_LAYER) != 0;
    if taken(m, go, 52) {
        layer(m, t, L::ATTR_B, L::LAYER);
    }
    set_variant_cells(m, t);
    let c = child(m, t, L::SHADOW);
    m.write_u16(c + L::CHILD_98, 0);
}

/// Cells of its look variant (if any). Original:
/// `Walker_SetSpriteByFlags7E7F_06e484`.
pub fn set_variant_cells(m: &mut impl Memory, t: u32) {
    m.spend(12 + 16);
    let plain = m.read_u8(t + L::VARIANT_A) == 0;
    if branch(m, plain) {
        return;
    }
    let b = usize::from(m.read_u8(t + L::VARIANT_B) != 0);
    m.spend(32 + 16);
    taken(m, b != 0, 20);
    scroll::blit_cells(m, t, L::VARIANT_CELLS[b]);
}

/// Waits still. Original: `Walker_Init_06d6ee+$B4`.
pub fn wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::WAKE, 0);
    anim::start(m, t, L::S_WAIT);
    set_handler(m, t, L::H_WAIT);
    wait_run(m)
}

/// Starts advancing if a player is within `$60` on its left (before its range)
/// or if woken. Original: `Walker_Init_06d6ee+$CA`.
pub fn wait_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let x = m.read_u16(t + L::X);
    let before = (x as i16) < m.read_u16(t + L::RANGE) as i16;
    if taken(m, before, 16) {
        let near = pickup::nearest_player_x(m, t);
        branch(m, near.is_none());
        if let Some(p) = near {
            m.spend(32);
            let d = x.wrapping_sub(m.read_u16(p + L::X)) as i16;
            when(m, t, d <= L::SIGHT_DX, L::H_APPROACH);
        }
    }
    m.spend(12);
    let go = m.read_u16(t + L::WAKE) != 0;
    when(m, t, go, L::H_APPROACH);
    m.spend(10);
    tail(m, t)
}

/// Advances until the script ends and fires once. Original:
/// `Walker_Approach_06d808`.
pub fn approach(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_APPROACH);
    set_handler(m, t, L::H_APPROACH_RUN);
    approach_run(m)
}

/// Original: `Walker_Approach_06d808+$12`.
pub fn approach_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::H_ONCE);
    m.spend(10);
    tail(m, t)
}

/// Advances (modes 1 and 2) until a player is in sight before its range.
/// Original: `Walker_Approach_06d808+$32`.
pub fn advance(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_ADVANCE);
    set_handler(m, t, L::H_ADVANCE_RUN);
    advance_run(m)
}

/// Original: `Walker_Approach_06d808+$44`.
pub fn advance_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let before = (m.read_u16(t + L::X) as i16) < m.read_u16(t + L::RANGE) as i16;
    if taken(m, before, 36) {
        let go = pickup::player_in_box(m, t, L::SIGHT_BOX).is_some();
        when(m, t, go, L::H_ONCE);
    }
    m.spend(10);
    tail(m, t)
}

/// Pause between bursts (by difficulty). Original: `Walker_AttackPause_06d884`.
pub fn pause(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let n = soldier::by_difficulty(m, t, L::PAUSE_TABLE);
    m.write_u16(t + L::TIMER, n);
    anim::start(m, t, L::S_PAUSE);
    set_handler(m, t, L::H_PAUSE_RUN);
    pause_run(m)
}

/// When the pause ends, another burst in modes 0 and 2 or with a player in
/// sight. Original: `Walker_AttackPause_06d884+$22`.
pub fn pause_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let over = dec16(m, t + L::TIMER) <= 0;
    if taken(m, over, 16) {
        let mode = m.read_u16(t + L::MODE);
        when(m, t, mode == 0, L::H_BURST);
        m.spend(16);
        when(m, t, mode == 2, L::H_BURST);
        m.spend(36);
        // The original checks the box in modes 0 and 2 too.
        let go = pickup::player_in_box(m, t, L::SIGHT_BOX).is_some();
        when(m, t, go, L::H_BURST);
    }
    m.spend(10);
    tail(m, t)
}

/// A single shot. Original: `Walker_AttackOnce_06d900`.
pub fn once(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    m.write_u16(t + L::SHOTS, 1);
    anim::start(m, t, L::S_ONCE);
    shoot(m, t)
}

/// Burst of shots by difficulty. Original: `Walker_AttackBurst_06d916`.
pub fn burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let n = soldier::by_difficulty(m, t, L::SHOTS_TABLE);
    m.write_u16(t + L::SHOTS, n);
    attack(m)
}

/// Next shot of the burst. Original: `Walker_Attack_06d926`.
pub fn attack(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    anim::start(m, t, L::S_ATTACK);
    shoot(m, t)
}

fn shoot(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(76);
    let n = soldier::by_difficulty(m, t, L::SHOT_GAP_TABLE);
    m.write_u16(t + L::TIMER, n);
    set_handler(m, t, L::H_ATTACK_RUN);
    attack_run(m)
}

/// Each time the script ends counts the wait; when that ends, another shot and,
/// without shots left, the pause. Original: `Walker_Attack_06d926+$22`.
pub fn attack_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 28) && taken_below(m, t + L::TIMER, 56) {
        set_handler(m, t, L::H_ATTACK);
        let go = dec16(m, t + L::SHOTS) <= 0;
        when(m, t, go, L::H_PAUSE);
    }
    tail(m, t)
}

/// End of every frame: alarm, hit (sound), death, ground and view. Original:
/// `Walker_Attack_06d926+$60`.
fn tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    clear_alarm(m, t);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 52) {
        clear_bit(m, t + L::FLAGS2, L::HIT);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::H_DIE);
    lost_floor_or_view(m, t)
}

fn lost_floor_or_view(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(12);
    let check = m.read_u8(t + L::FLOOR_CHECK) != 0;
    if taken(m, check, 16) {
        let go = collision::probe_floor_regs(m);
        when(m, t, go, L::H_EXPLODE);
    }
    m.spend(40);
    let go = items::out_of_view(m, t, Some(L::MARGINS));
    when(m, t, go, L::H_GONE);
    m.spend(16);
    Flow::Return
}

/// Clears the global alarm if it carries it. Original:
/// `Walker_ClearFlag10E39A_06e394`.
pub fn clear_alarm(m: &mut impl Memory, t: u32) {
    m.spend(12 + 16);
    let go = m.read_u8(t + L::ALARM) != 0;
    if taken(m, go, 16) {
        m.write_u8(L::ALARM_FLAG, 0);
    }
}

/// Dies: no longer solid, stops and animates the fall. Original:
/// `Walker_Die_06d9ec`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    clear_bit(m, t + L::FLAGS, L::SOLID);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::S_DIE);
    set_handler(m, t, L::H_DIE_RUN);
    die_run(m)
}

/// Original: `Walker_Die_06d9ec+$1E`.
pub fn die_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    lost_floor_or_view(m, t)
}

/// Bursts: sound, explosion, 16 pieces of shrapnel, and is removed. Original:
/// `Walker_Explode_06da4c`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    sound::play(m, L::EXPLODE_SOUND);
    let c = child(m, t, L::BLAST);
    m.write_u16(c + L::ATTR, L::BLAST_ATTR);
    spawn_shrapnel(m, t, L::SHRAPNEL, L::SHRAPNEL_COUNT);
    tasks::finish(m)
}

/// `n` pieces of shrapnel with routine `h` and `t`'s type. Returns the last
/// one. Original: `Entity_SpawnLoop16_06E412` / `$06E4A8`.
pub fn spawn_shrapnel(m: &mut impl Memory, t: u32, h: u32, n: u16) -> u32 {
    let mut c = 0;
    m.spend(4 + 16);
    for i in 1..=n {
        m.spend(90);
        branch(m, i < n);
        c = child(m, t, h);
        let k = m.read_u8(t + L::KIND);
        m.write_u8(c + L::KIND, k);
    }
    c
}

// --- Helpers called by its scripts ---------------------------------------

/// Spark and damaging shrapnel in front of the cannon (the shrapnel inherits
/// the mode, the smoke and whether it is a casing). Returns the shrapnel.
/// Original: `Walker_SpawnSparkAndDebris_06e3a4`.
pub fn spark_and_debris(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(312);
    sound::play(m, L::SPARK_SOUND);
    let c = child(m, t, L::H_SPARK);
    m.write_u16(c + L::ATTR, L::DEBRIS_ATTR);
    let dx = facing(m, t, L::SPARK_DX);
    add16(m, c + L::X, dx);
    add16(m, c + L::Y, L::SPARK_DY);
    let d = child(m, t, L::H_DEBRIS_B);
    let shell = m.read_u8(t + L::SHELL_PARAM);
    m.write_u8(d + L::SHELL, shell);
    let mode = m.read_u16(t + L::MODE);
    m.write_u16(d + L::MODE, mode);
    let s = m.read_u8(t + L::SMOKE);
    m.write_u8(d + L::SMOKE, s);
    m.write_u16(d + L::ATTR, L::DEBRIS_ATTR);
    let dx = facing(m, t, L::DEBRIS_DX);
    add16(m, d + L::X, dx);
    add16(m, d + L::Y, L::DEBRIS_DY);
    d
}

/// Explosion slightly lower. Original: `Spawn_ExplosionAbove_06e436`.
pub fn blast_below(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(96);
    let c = child(m, t, L::BLAST);
    m.write_u16(c + L::ATTR, L::BLAST_ATTR);
    add16(m, c + L::Y, L::BLAST_ABOVE_DY);
    c
}

/// Effect `$07801E`. Original: `Spawn_Fx7801E_06e456`.
pub fn fx_7801e(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(80);
    let c = child(m, t, L::FX_7801E);
    m.write_u16(c + L::ATTR, L::FX_7801E_ATTR);
    c
}

/// Launcher `$2D40A2`. Original: `$06E470`.
pub fn spawner_470(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(64);
    let c = spawner::install(m, t, L::SPAWNER_470);
    m.write_u16(c + L::ATTR, L::BLAST_ATTR);
    c
}

/// Smoke behind them all (with `t`'s), one step further back, and advances the
/// smoke phase (0..2) of `t`'s sprite. Returns the smoke. Original:
/// `Walker_SpawnSmokeCycle_06e4cc`.
pub fn smoke_cycle(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(112 + 66);
    let (c, _) = tasks::spawn_last(m, L::H_SMOKE, t);
    anim::copy_sprite_pos(m, t, c);
    let s = m.read_u8(t + L::SMOKE);
    m.write_u8(c + L::SMOKE, s);
    add16(m, c + L::ATTR, 0xFFFF);
    let mut k = (m.read_u8(t + L::SMOKE_PHASE).wrapping_add(1) & 3) as u16;
    if taken(m, k >= 3, 4) {
        k = 0;
    }
    m.write_u8(t + L::SMOKE_PHASE, k as u8);
    let e = m.read_u16(t + L::FIRST_ENTRY + u32::from(k) * 2);
    m.write_u16(t + L::SPRITE_ENTRY, e);
    c
}

/// Graphic of the scream (another with `SMOKE`). Original: `$06E37C`.
pub fn cry_gfx(m: &mut impl Memory, t: u32) {
    m.spend(16 + 32);
    let smoke = m.read_u8(t + L::SMOKE) != 0;
    let g = L::CRY_GFX[usize::from(taken(m, smoke, 4))];
    anim::alloc_entry(m, t, g);
}

/// Piece `h` facing by `d0` (bit 0), with the look of `LINK`. Original:
/// `$06E224` / `$06E24A` / `$06E270` / `$06E296`.
pub fn piece(m: &mut impl Memory, t: u32, h: u32, d0: u8) -> u32 {
    m.spend(140);
    let c = child(m, t, h);
    m.write_u8(c + L::FACING, d0 & 1);
    copy_link(m, t, c);
    c
}

/// Copies to `c` the position and look of `t`'s entity `LINK`. Original:
/// `$06E2BC`.
pub fn copy_link(m: &mut impl Memory, t: u32, c: u32) {
    m.spend(248);
    let a = m.read_u32(t + L::LINK);
    for f in [L::X, L::Y, L::ATTR, L::LINK_COPY_30] {
        let v = m.read_u16(a + f);
        m.write_u16(c + f, v);
    }
    for f in [L::LINK_COPY_B, L::LINK_COPY_46, L::LINK_COPY_47] {
        let v = m.read_u8(a + f);
        m.write_u8(c + f, v);
    }
    for f in [L::LINK_COPY_3C, L::LINK_COPY_40] {
        let v = m.read_u32(a + f);
        m.write_u32(c + f, v);
    }
    // The original copies `+$30` twice.
    let v = m.read_u16(a + L::LINK_COPY_30);
    m.write_u16(c + L::LINK_COPY_30, v);
}

/// Speed of the damaging shrapnel: table by level (4 in mode 2) and row by the
/// distance to the nearest player. Original: `Walker_PickBurstVel_06e176`.
pub fn pick_burst_vel(m: &mut impl Memory, t: u32) {
    m.spend(60);
    let mut k = soldier::by_difficulty(m, t, L::BURST_TABLE) & 3;
    let go = m.read_u16(t + L::MODE) == 2;
    if taken(m, go, 4) {
        k = L::BURST_ALT;
    }
    m.spend(96);
    let table = m.read_u32(L::BURST_VELS + u32::from(k) * 4);
    m.write_u32(t + L::VEL_TABLE, table);
    // Without a player in the box, the nearest one (or 2P if there is none).
    let inside = pickup::player_in_box(m, t, L::SIGHT_BOX);
    taken(m, inside.is_none(), 16);
    let p = match inside {
        Some(p) => p,
        None => pickup::nearest_player_x(m, t).unwrap_or(PLAYER_ENTITY[1]),
    };
    let mut d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X));
    m.spend(32);
    if taken(m, d as i16 <= L::SIGHT_DX, 4) {
        d = L::SIGHT_DX as u16;
    }
    let row = d.wrapping_sub(L::SIGHT_DX as u16) >> 4;
    m.spend(30);
    taken(m, row >= 3, 4);
    let row = row.min(3);
    m.spend(112 + 16);
    let a = table.wrapping_add(u32::from(row) * 6);
    for (i, f) in [L::VEL_X, L::ACC_Y, L::VEL_Y].into_iter().enumerate() {
        let v = m.read_u16(a + i as u32 * 2);
        m.write_u16(t + f, v);
    }
    let go = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, go, 12) {
        let v = m.read_u16(t + L::VEL_X);
        m.write_u16(t + L::VEL_X, v.wrapping_neg());
    }
}

/// Graphics of the damaging shrapnel (three) and its first sprite. Original:
/// `Frag_PlaySnd157To159_06e356`.
pub fn debris_gfx(m: &mut impl Memory, t: u32) {
    m.spend(96);
    for g in L::DEBRIS_GFX {
        anim::alloc_entry(m, t, g);
    }
    let e = m.read_u16(t + L::FIRST_ENTRY);
    m.write_u16(t + L::SPRITE_ENTRY, e);
}

/// The parent's sprite. Original: `$06E34A`.
pub fn parent_sprite(m: &mut impl Memory, t: u32) {
    m.spend(52);
    let p = m.read_u32(t + T::OWNER);
    let e = m.read_u16(p + L::SPRITE_ENTRY);
    m.write_u16(t + L::SPRITE_ENTRY, e);
}

/// Counts one frame; after 4, attacks. Original: `$06E2FE` (C = not yet).
pub fn count_hits(m: &mut impl Memory, t: u32) -> bool {
    m.spend(28);
    add16(m, t + L::TIMER, 1);
    let early = m.read_u16(t + L::TIMER) as i16 <= L::HITS_FREE;
    if branch(m, early) {
        m.spend(36);
        return true;
    }
    m.spend(52);
    hits::run_attack_list(m, t);
    false
}

// --- Shrapnel and pieces -------------------------------------------------

/// Bursts in fire. Original: `Frag_ExplodeB_06da9e`.
pub fn explode_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    layer(m, t, L::ATTR_A, L::FX_LAYER);
    m.write_u32(t + L::HITBOX, L::NO_BOX);
    explosion::start(m, 5)
}

/// Releases its sprites and bursts (`bits` of layer).
fn explode_with(m: &mut impl Machine, bits: u16) -> Flow {
    let t = m.task_register();
    m.spend(92);
    video::release_task_entries(m, t);
    layer(m, t, L::ATTR_A, bits);
    m.write_u32(t + L::HITBOX, L::NO_BOX);
    explosion::start(m, 8)
}

/// Original: `Frag_ExplodeC_06dac2`.
pub fn explode_c(m: &mut impl Machine) -> Flow {
    explode_with(m, L::FX_LAYER)
}

/// Original: `Frag_Shell_06daec`.
pub fn shell(m: &mut impl Machine) -> Flow {
    explode_with(m, 0)
}

/// The damaging shrapnel has fallen: if it is a casing, bursts; otherwise,
/// leaves a flame launcher and burns two frames. Original:
/// `Frag_Shell_06daec+$2A`.
pub fn landed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let shell_case = m.read_u8(t + L::SHELL) != 0;
    if branch(m, shell_case) {
        return shell(m);
    }
    m.spend(264);
    video::release_task_entries(m, t);
    layer(m, t, L::ATTR_A, L::FX_LAYER);
    sound::play(m, L::LANDED_SOUND);
    let c = spawner::install(m, t, L::LANDED_SPAWNER);
    m.write_u16(c + L::ATTR, L::LANDED_SPAWNER_ATTR);
    anim::alloc_entry(m, t, L::LANDED_GFX);
    m.write_u16(t + L::TIMER, 2);
    m.write_u32(t + L::ATTACKS, L::LANDED_ATTACKS);
    slug::clear_flags13(m, t);
    anim::start(m, t, L::LANDED_SCRIPT);
    set_handler(m, t, L::H_LANDED_RUN);
    landed_run(m)
}

/// Original: `Frag_Shell_06daec+$98`.
pub fn landed_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::H_FRAG_GONE);
    m.spend(60);
    hits::run_attack_list(m, t);
    // The original does a `btst #1,$13` here whose result it ignores.
    if taken_below(m, t + L::TIMER, 16) {
        m.write_u32(t + L::ATTACKS, L::NO_BOX);
    }
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::H_FRAG_GONE);
    m.spend(16);
    Flow::Return
}

/// Damaging shrapnel (casing). Original: `Frag_Debris_06dbd4`.
pub fn debris(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(22);
    m.write_u8(t + L::SHELL, 1);
    debris_start(m, t)
}

/// Damaging shrapnel with speed towards the player. Original:
/// `Frag_Debris_06dbd4+$A`.
pub fn debris_aimed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    pick_burst_vel(m, t);
    debris_start(m, t)
}

fn debris_start(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(148);
    set_bit(m, t + L::STATE_6B, L::STATE_6B_BIT);
    debris_gfx(m, t);
    layer(m, t, L::DEBRIS_ATTR, L::LAYER);
    anim::start(m, t, L::DEBRIS_SCRIPT);
    set_handler(m, t, L::H_DEBRIS_RUN);
    debris_run(m)
}

/// Flies; on touching the ground goes to [`landed`]; if an attack hits it,
/// bursts. Original: `Frag_Debris_06dbd4+$40`.
pub fn debris_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    when(m, t, go, L::H_LANDED);
    m.spend(48);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = struck(m, t);
    when(m, t, go, L::H_EXPLODE_C);
    m.spend(40);
    let go = items::out_of_view_seen(m, t, Some(L::DEBRIS_MARGINS));
    when(m, t, go, L::H_FRAG_GONE);
    m.spend(16);
    Flow::Return
}

/// Smoke that follows its parent's sprite. Original: `Frag_Smoke_06dc5e`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    debris_gfx(m, t);
    anim::start(m, t, L::SMOKE_SCRIPT);
    set_handler(m, t, L::H_SMOKE_RUN);
    smoke_run(m)
}

/// Original: `Frag_Smoke_06dc5e+$16`.
pub fn smoke_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    parent_sprite(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::H_FRAG_GONE);
    m.spend(16);
    Flow::Return
}

/// Spark of the cannon. Original: `Frag_Spark_06dc90`.
pub fn spark(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ 1);
    anim::alloc_entry(m, t, L::SPARK_GFX);
    layer(m, t, L::ATTR_A, 0);
    anim::start(m, t, L::SPARK_SCRIPT);
    set_handler(m, t, L::H_SPARK_RUN);
    spark_run(m)
}

/// Original: `Frag_Spark_06dc90+$38`.
pub fn spark_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::H_FRAG_GONE);
    m.spend(16);
    Flow::Return
}

/// Fast (`fast`) or slow rubble: random speed by side. Original: `$06DF06`
/// (fast) / `$06DF32`.
pub fn piece_fly(m: &mut impl Machine, fast: bool) -> Flow {
    let t = m.task_register();
    let (mask, bx, by) = if fast { (0xF00, 0x800, 0x800) } else { (0x700, 0x300, 0x500) };
    m.spend(if fast { 114 } else { 104 } + 232);
    let r = rng::next_regs(m);
    let vx = facing(m, t, (r & mask).wrapping_add(bx));
    m.write_u16(t + L::VEL_X, vx);
    let r = rng::next_regs(m);
    m.write_u16(t + L::VEL_Y, (r & mask).wrapping_add(by));
    set_bit(m, t + L::STATE_6B, L::STATE_6B_BIT);
    sound::play(m, L::PIECE_SOUND);
    anim::start(m, t, L::PIECE_SCRIPT);
    m.write_u32(t + L::HITBOX, L::NO_BOX);
    m.write_u32(t + L::ATTACKS, L::PIECE_ATTACKS);
    anim::alloc_entry(m, t, L::PIECE_GFX);
    m.write_u16(t + L::TIMER, 0);
    slug::clear_flags13(m, t);
    layer(m, t, L::DEBRIS_ATTR, L::LAYER);
    set_handler(m, t, L::H_PIECE_RUN);
    piece_run(m)
}

/// Flies until it hits something (becomes ground dust); attacks after 4 frames.
/// Original: `$06DFB6`.
pub fn piece_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    if taken(m, go, 32) {
        set_handler(m, t, L::H_GROUND_BURST);
    }
    m.spend(48);
    anim::step(m, t);
    count_hits(m, t);
    let go = struck(m, t);
    if taken(m, go, 32) {
        set_handler(m, t, L::H_GROUND_BURST);
    }
    m.spend(10);
    gone_if_out(m, t)
}

fn gone_if_out(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::H_FRAG_GONE);
    m.spend(16);
    Flow::Return
}

/// Sheet that falls to the ground (on the same frame) and then slides.
/// Original: `$06DFE8`.
pub fn slab(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128 + 172);
    set_bit(m, t + L::STATE_6B, L::STATE_6B_BIT);
    sound::play(m, L::SLAB_SOUND);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ 1);
    m.write_u32(t + L::ATTACKS, L::SLAB_ATTACKS);
    anim::alloc_entry(m, t, L::SLAB_GFX);
    add16(m, t + L::Y, 0x10);
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::VEL_Y, L::SLAB_VEL_Y);
    // The original repeats the step (backwards `bcc.b`) until on ground.
    let row = m.regs().d[4] as u16;
    loop {
        m.spend(16);
        let landed = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
        if !branch(m, !landed) {
            break;
        }
    }
    manual_icons::stop_motion(m, t);
    let vx = facing(m, t, L::SLAB_VEL_X);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::TIMER, 0);
    slug::clear_flags13(m, t);
    layer(m, t, L::DEBRIS_ATTR, L::LAYER);
    set_handler(m, t, L::H_SLAB_RUN);
    Flow::Return
}

/// Slides along the ground; after `$32` frames or when hit, settles. Original:
/// `$06E062`.
pub fn slab_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    player_ground::move_ground(m, t);
    anim::step(m, t);
    count_hits(m, t);
    let go = m.read_u16(t + L::TIMER) as i16 >= L::SLAB_SETTLE;
    if taken(m, go, 32) {
        set_handler(m, t, L::H_SETTLE);
    }
    m.spend(16);
    let go = struck(m, t);
    if taken(m, go, 32) {
        set_handler(m, t, L::H_SETTLE);
    }
    m.spend(10);
    gone_if_out(m, t)
}

/// Plate with one of four random speeds. Original: `$06E09A`.
pub fn plate(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(328);
    set_bit(m, t + L::STATE_6B, L::STATE_6B_BIT);
    sound::play(m, L::SLAB_SOUND);
    m.write_u32(t + L::ATTACKS, L::PLATE_ATTACKS);
    anim::alloc_entry(m, t, L::PLATE_GFX);
    let k = u32::from(rng::next_regs(m) & 3) * 6;
    let a = L::PLATE_VELS + k;
    let ay = m.read_u16(a + 2);
    m.write_u16(t + L::ACC_Y, ay);
    let vy = m.read_u16(a + 4);
    m.write_u16(t + L::VEL_Y, vy);
    let vx = m.read_u16(a);
    let vx = facing(m, t, vx);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::TIMER, 0);
    slug::clear_flags13(m, t);
    layer(m, t, L::DEBRIS_ATTR, L::LAYER);
    set_handler(m, t, L::H_PLATE_RUN);
    plate_run(m)
}

/// Flies; on touching ground settles and, if hit, bursts. Original: `$06E114`.
pub fn plate_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    if taken(m, go, 32) {
        set_handler(m, t, L::H_SETTLE);
    }
    m.spend(48);
    anim::step(m, t);
    count_hits(m, t);
    let go = struck(m, t);
    when(m, t, go, L::H_EXPLODE_B);
    m.spend(40);
    let go = items::out_of_view_seen(m, t, Some(L::PLATE_MARGINS));
    when(m, t, go, L::H_FRAG_GONE);
    m.spend(16);
    Flow::Return
}
