//! Mission 5 gate and airship.
//!
//! The gate waits for the camera to arrive, reattaches the background layer and
//! pushes the camera (`PUSH_OFFSET`) while the airship advances; when released,
//! the push goes back to zero.
//!
//! The airship (a nose, three sections and, in each section, a light, a hull
//! and a hatch) is placed in the world and moves left while there is push. Its
//! decks are platforms (`platforms::record`). Each section opens its hatch from
//! time to time, going through states 1 (open), 2 (opened, set by the hatch), 3
//! (close) and 4 (closed); when the scene unloads, the hatch lowers and leaves.
//!
//! Original: `S5Gate_*` and `S5Airship_*` (`$0682D0`–`$068B64`,
//! `asm/enemies/soldiers/barrel_paratrooper_shield_tank_066000.s`) and
//! `Camera0_RelinkAndWrapScroll_06896A`.

use super::{anim, collision, layer, platforms, prisoner, rng, scroll, soldier, sound, tasks};
use crate::layout::{airship as L, task as T};
use crate::mem::{Flow, Machine, Memory};
use L::h as H;

use super::tasks::when;
use crate::cycles::{branch, taken};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn spawn_here(m: &mut impl Memory, t: u32, handler: u32) -> u32 {
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

fn layer_bits(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | bits);
}

fn add_u16(m: &mut impl Memory, a: u32, d: u16) -> u16 {
    let v = m.read_u16(a).wrapping_add(d);
    m.write_u16(a, v);
    v
}

fn x(m: &mut impl Memory, t: u32) -> i16 {
    m.read_u16(t + L::X) as i16
}

fn camera_x(m: &mut impl Memory) -> i16 {
    m.read_u16(L::CAMERA_X) as i16
}

fn frame_tick(m: &mut impl Memory, mask: u8) -> bool {
    m.read_u8(L::FRAME_COUNTER) & mask == 0
}

fn scene_loaded(m: &mut impl Memory) -> bool {
    m.read_u8(L::SCENE_LOADED) != 0
}

// --- Door -----------------------------------------------------------------

/// Once the camera reaches `TRIGGER_X` − 8, reattaches the background layer to
/// its path. Original: `S5Airship_CameraHook_0689e6` (C = attached).
pub fn camera_hook(m: &mut impl Memory, t: u32) -> bool {
    m.spend(32);
    let trigger = m.read_u16(t + L::TRIGGER_X).wrapping_sub(8) as i16;
    let early = trigger > camera_x(m);
    if branch(m, early) {
        m.spend(36);
        return false;
    }
    m.spend(160);
    let cam = L::LAYER_CAM;
    m.write_u32(cam + L::LAYER_LONG78, L::LAYER_SRC);
    let lx = m.read_u16(L::CAMERA_X).wrapping_sub(m.read_u16(t + L::TRIGGER_X)).wrapping_add(L::LAYER_DX);
    let ly = m.read_u16(L::CAMERA_Y).wrapping_add(L::LAYER_DY);
    scroll::bind_path(m, cam, L::LAYER_PATH, lx, ly);
    m.spend(36);
    layer::refresh_all(m, cam);
    m.spend(80);
    scroll::set_tile(m, cam, L::LAYER_TILE, 0);
    true
}

/// Like [`camera_hook`], and also wraps the camera (− $140). Original:
/// `Camera0_RelinkAndWrapScroll_06896A` (C = attached).
pub fn relink(m: &mut impl Memory, t: u32) -> bool {
    if !camera_hook(m, t) {
        return false;
    }
    // The original's inline copy only adds the subtraction from the camera.
    m.spend(20);
    add_u16(m, L::CAMERA_X, L::WRAP.wrapping_neg());
    true
}

/// Original: `S5Gate_Init_0682d0`.
pub fn gate(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    let n = soldier::by_difficulty(m, t, L::T_POWS);
    m.write_u16(t + L::POWS, n);
    m.write_u16(t + L::TRIGGER_X, L::GATE_X[0]);
    set_handler(m, t, H::GATE_LOOP);
    gate_loop(m)
}

/// Original: `S5Gate_Init_0682d0+$1C`.
pub fn gate_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let near = camera_x(m) >= L::GATE_LEVEL_X;
    if taken(m, near, 16) {
        m.write_u8(L::LEVEL, L::GATE_LEVEL);
    }
    m.spend(16);
    let go = camera_hook(m, t);
    m.spend(16);
    when(m, t, go, H::GATE_WAIT);
    Flow::Return
}

/// Original: `S5Gate_WaitScroll_068310`.
pub fn gate_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    m.write_u8(L::LEVEL, L::GATE_LEVEL);
    m.write_u16(t + L::TRIGGER_X, L::GATE_X[1]);
    set_handler(m, t, H::GATE_WAIT_LOOP);
    gate_wait_loop(m)
}

/// Original: `S5Gate_WaitScroll_068310+$14`.
pub fn gate_wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let go = camera_x(m) >= L::GATE_X[1] as i16;
    when(m, t, go, H::GATE_BEGIN);
    m.spend(16);
    let go = relink(m, t);
    when(m, t, go, H::GATE_BEGIN);
    m.spend(16);
    Flow::Return
}

/// Original: `S5Gate_Begin_068346`.
pub fn gate_begin(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(144);
    sound::play(m, L::GATE_SOUND);
    let p = owner(m, t);
    m.write_u8(p + L::OPENED, 1);
    m.write_u16(L::PUSH, 1);
    m.write_u32(L::PUSH_OFFSET, 0);
    m.write_u32(L::PUSH_OFFSET_B, 0);
    m.write_u16(t + L::TRIGGER_X, L::GATE_X[1]);
    set_handler(m, t, H::GATE_PUSH);
    gate_push(m)
}

/// Original: `S5Gate_Begin_068346+$34`.
pub fn gate_push(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let v = m.read_u32(L::PUSH_OFFSET).wrapping_add(L::PUSH_STEP);
    m.write_u32(L::PUSH_OFFSET, v);
    let go = v as i32 >= L::PUSH_MAX as i32;
    when(m, t, go, H::GATE_HOLD);
    m.spend(16);
    relink(m, t);
    m.spend(16);
    Flow::Return
}

/// Original: `S5Gate_HoldOffset_06839e`.
pub fn gate_hold(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    m.write_u32(L::PUSH_OFFSET, L::PUSH_MAX);
    set_handler(m, t, H::GATE_HOLD_LOOP);
    gate_hold_loop(m)
}

/// Original: `JsrPcThunk_0683ae`.
pub fn gate_hold_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    relink(m, t);
    m.spend(16);
    Flow::Return
}

/// Original: `S5Gate_Release_0683b4`.
pub fn gate_release(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, H::GATE_RELEASE_LOOP);
    gate_release_loop(m)
}

/// Original: `S5Gate_Release_0683b4+$06`.
pub fn gate_release_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let v = m.read_u32(L::PUSH_OFFSET).wrapping_sub(L::PUSH_BACK);
    m.write_u32(L::PUSH_OFFSET, v);
    if branch(m, v as i32 > 0) {
        m.spend(16);
        relink(m, t);
        m.spend(16);
        return Flow::Return;
    }
    m.spend(56);
    m.write_u32(L::PUSH_OFFSET, 0);
    m.write_u32(L::PUSH_OFFSET_B, 0);
    relink(m, t);
    m.spend(8);
    tasks::finish(m)
}

// --- Dirigible --------------------------------------------------------------------

/// Original: `S5Airship_IsActive_068af4` (C).
pub fn is_active(m: &mut impl Memory) -> bool {
    // Both exits are an `ori`/`andi` to `ccr` and the `rts`.
    m.spend(16 + 36);
    let push = m.read_u16(L::PUSH) != 0;
    if !taken(m, push, 20) {
        return false;
    }
    let moved = m.read_u32(L::PUSH_OFFSET) != 0;
    taken(m, moved, 0)
}

/// Placed at its parent plus its offset. Original:
/// `S5Airship_FollowParent_068a70`.
pub fn follow(m: &mut impl Machine, t: u32) {
    m.spend(104);
    prisoner::follow_parent(m, t);
    for (f, o) in [L::X, L::Y, L::ATTR].into_iter().zip(L::OFFSET) {
        let d = m.read_u16(t + o);
        add_u16(m, t + f, d);
    }
}

/// Like [`follow`], with the grandparent's Y. Original:
/// `S5Airship_FollowGrandparent_068a90`.
pub fn follow_grandparent(m: &mut impl Machine, t: u32) {
    m.spend(132);
    let p = prisoner::follow_parent(m, t);
    let dx = m.read_u16(t + L::OFFSET[0]);
    add_u16(m, t + L::X, dx);
    let g = owner(m, p);
    let y = m.read_u16(g + L::Y).wrapping_add(m.read_u16(t + L::OFFSET[1]));
    m.write_u16(t + L::Y, y);
    let da = m.read_u16(t + L::OFFSET[2]);
    add_u16(m, t + L::ATTR, da);
}

/// Animates only while on screen (X ≤ $1A0). Original:
/// `S5Airship_PastRightEdge_068ab8`.
pub fn animate(m: &mut impl Machine, t: u32) {
    m.spend(16);
    let past = x(m, t) > L::EDGE_X;
    let past = branch(m, past);
    m.spend(if past { 36 } else { 32 });
    if !past {
        anim::step(m, t);
    }
}

/// While pushing, shakes one pixel up at random (3 out of 4). Original:
/// `S5Airship_Jitter_068ad0`.
pub fn jitter(m: &mut impl Machine, t: u32) {
    m.spend(16);
    let active = is_active(m);
    if !branch(m, active) {
        m.spend(16);
        return;
    }
    m.spend(28 + 28);
    let r = rng::next_regs(m);
    let dy = if taken(m, r & 3 == 0, 4) { 0 } else { 0xFFFF };
    m.write_u16(t + L::OFFSET[1], dy);
}

/// While pushing, sets bit 6 of `+$13`; moves with the scenery. Original:
/// `S5Airship_ActiveFlag_068a5a`.
pub fn active_flag(m: &mut impl Memory, t: u32) {
    m.spend(48);
    let active = is_active(m);
    if taken(m, active, 16) {
        let f = m.read_u8(t + L::FLAGS_13);
        m.write_u8(t + L::FLAGS_13, f | 1 << 6);
    }
    platforms::move_with_scene(m, t);
}

fn deck(m: &mut impl Memory, t: u32, (dx, dy, w): (u16, u16, u16), jitter: u16) {
    let px = m.read_u16(t + L::X).wrapping_sub(dx);
    let py = jitter.wrapping_add(m.read_u16(t + L::Y)).wrapping_add(dy);
    platforms::record(m, t, px, py, w);
}

/// Hatch deck. Original: `S5Airship_ShadowA_068b14`.
pub fn deck_a(m: &mut impl Memory, t: u32) {
    m.spend(128);
    layer_bits(m, t, L::DECK_A_ATTR, 0x08);
    deck(m, t, L::DECK_A, 0);
}

/// Original: `S5Airship_ShadowB_068b48`.
pub fn deck_b(m: &mut impl Memory, t: u32) {
    m.spend(76);
    deck(m, t, L::DECK_B, 0);
}

/// Airship deck, shaking with it. Original: `S5Airship_ShadowC_068b64`.
pub fn deck_c(m: &mut impl Machine, t: u32) {
    m.spend(92);
    let active = is_active(m);
    let j = if !branch(m, active) {
        m.spend(14);
        0
    } else {
        m.spend(28);
        let r = rng::next_regs(m);
        if taken(m, r & 3 == 0, 4) {
            0
        } else {
            0xFFFF
        }
    };
    deck(m, t, L::DECK_C, j);
}

/// Original: `S5Airship_Init_0683f0`.
pub fn ship(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(400);
    let (sx, sy) = anim::world_to_screen(m, L::SHIP_POS.0, L::SHIP_POS.1);
    m.write_u16(t + L::X, sx);
    m.write_u16(t + L::Y, sy);
    collision::snap_to_ground(m, t);
    add_u16(m, t + L::X, L::SHIP_DX);
    let c = spawn_here(m, t, H::NOSE);
    m.write_u16(c + L::OFFSET[0], 0);
    for dx in L::PART_X {
        let c = spawn_here(m, t, H::PART);
        m.write_u16(c + L::OFFSET[0], dx);
    }
    layer_bits(m, t, 0xC000, 0x08);
    set_handler(m, t, H::SHIP_LOOP);
    ship_loop(m)
}

/// Moves left with the push, no further than X = $30. Original:
/// `S5Airship_Init_0683f0+$92`.
pub fn ship_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    active_flag(m, t);
    deck_c(m, t);
    let push = m.read_u16(L::PUSH) != 0;
    let right = x(m, t) > L::SHIP_MIN_X;
    if taken(m, push, 16) && taken(m, right, 12) {
        add_u16(m, t + L::X, 0xFFFF);
    }
    let end = x(m, t) <= L::SHIP_MIN_X;
    if taken(m, end, 12) {
        m.write_u16(t + L::X, L::SHIP_MIN_X as u16);
    }
    Flow::Return
}

fn plain_init(m: &mut impl Memory, t: u32) {
    m.write_u16(t + L::OFFSET[1], 0);
    m.write_u16(t + L::OFFSET[2], 0);
    anim::alloc_entry(m, t, L::GFX);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | 1 << 6);
}

/// Original: `S5Airship_Part_0684b4`.
pub fn part(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(248);
    follow(m, t);
    for h in [H::LIGHT, H::HULL, H::HATCH] {
        spawn_here(m, t, h);
    }
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::OFFSET[1], 0);
    m.write_u16(t + L::OFFSET[2], 0);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | 1 << 6);
    m.write_u16(t + L::DEPTH, L::PART_DEPTH);
    m.write_u32(t + L::HITBOX, L::PART_HITBOX);
    part_idle(m)
}

/// Common part of the section loops.
fn part_head(m: &mut impl Machine, t: u32) {
    m.spend(16);
    jitter(m, t);
    follow(m, t);
    animate(m, t);
}

/// Clears the hits and, if the scene unloads, goes to `next`.
fn part_tail(m: &mut impl Machine, t: u32, next: u32) -> Flow {
    m.spend(64);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !(1 << 3) & !1);
    let go = !scene_loaded(m);
    when(m, t, go, next);
    Flow::Return
}

/// Original: `S5Airship_PartIdle_06850e`.
pub fn part_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::STATE, 0);
    anim::start(m, t, L::S_PART);
    set_handler(m, t, H::PART_IDLE_LOOP);
    part_idle_loop(m)
}

/// Opens from time to time (while pushing and if the grandparent allows it).
/// Original: `S5Airship_PartIdle_06850e+$16`.
pub fn part_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(160);
    part_head(m, t);
    let p = owner(m, t);
    let g = owner(m, p);
    let free = m.read_u8(g + L::FLAGS_13) & 1 == 0;
    let go = taken(m, free, 16)
        && {
            let active = is_active(m);
            taken(m, active, 24)
        }
        && {
            let tick = frame_tick(m, 0x1F);
            taken(m, tick, 24)
        }
        && {
            let r = rng::next_regs(m);
            taken(m, r & 3 == 0, 28)
        };
    if go {
        set_handler(m, t, H::PART_HOLD);
    }
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !(1 << 3) & !1);
    Flow::Return
}

/// Original: `S5Airship_PartHold_06857e`.
pub fn part_hold(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::TIMER, L::HOLD_TIME);
    anim::start(m, t, L::S_PART_HOLD);
    set_handler(m, t, H::PART_HOLD_LOOP);
    part_hold_loop(m)
}

/// Original: `S5Airship_PartHold_06857e+$18`.
pub fn part_hold_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    part_head(m, t);
    let go = add_u16(m, t + L::TIMER, 0xFFFF) as i16 <= 0;
    when(m, t, go, H::PART_OPEN);
    part_tail(m, t, H::PART_CLOSE)
}

/// Original: `S5Airship_PartState1_0685d8`.
pub fn part_open(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::STATE, 1);
    set_handler(m, t, H::PART_OPEN_LOOP);
    part_open_loop(m)
}

/// Original: `S5Airship_PartState1_0685d8+$0C`.
pub fn part_open_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    part_head(m, t);
    let go = m.read_u8(t + L::STATE) != 1;
    when(m, t, go, H::PART_SWAY);
    part_tail(m, t, H::PART_CLOSE)
}

/// Original: `S5Airship_PartSway_068622`.
pub fn part_sway(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_PART_SWAY);
    set_handler(m, t, H::PART_SWAY_LOOP);
    part_sway_loop(m)
}

/// Original: `S5Airship_PartSway_068622+$12`.
pub fn part_sway_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    part_head(m, t);
    let tick = frame_tick(m, 0x1F);
    if taken(m, tick, 24) && {
        let r = rng::next_regs(m);
        taken(m, r & 7 == 0, 28)
    } {
        set_handler(m, t, H::PART_CLOSE);
    }
    part_tail(m, t, H::PART_IDLE)
}

/// Original: `S5Airship_PartState3_068684`.
pub fn part_close(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::STATE, 3);
    set_handler(m, t, H::PART_CLOSE_LOOP);
    part_close_loop(m)
}

/// Original: `S5Airship_PartState3_068684+$0C`.
pub fn part_close_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    part_head(m, t);
    let go = m.read_u8(t + L::STATE) != 3;
    when(m, t, go, H::PART_IDLE);
    part_tail(m, t, H::PART_IDLE)
}

/// Original: `S5Airship_Light_0686ce`.
pub fn light(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    plain_init(m, t);
    light_blink(m)
}

/// Original: `S5Airship_LightBlink_0686e6`.
pub fn light_blink(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_LIGHT[0]);
    set_handler(m, t, H::LIGHT_LOOP);
    light_loop(m)
}

fn light_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(48);
    follow_grandparent(m, t);
    animate(m, t);
    Flow::Return
}

/// Turns on while pushing. Original: `S5Airship_LightBlink_0686e6+$12`.
pub fn light_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let active = is_active(m);
    if branch(m, !active) {
        return light_tail(m, t);
    }
    m.spend(64);
    anim::start(m, t, L::S_LIGHT[1]);
    set_handler(m, t, H::LIGHT_ON_LOOP);
    light_on_loop(m)
}

/// Blinks again without push. Original: `S5Airship_LightBlink_0686e6+$2C`.
pub fn light_on_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = !is_active(m);
    when(m, t, go, H::LIGHT_BLINK);
    light_tail(m, t)
}

/// Original: `S5Airship_Hull_06872a`.
pub fn hull(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    plain_init(m, t);
    anim::start(m, t, L::S_HULL);
    set_handler(m, t, H::HULL_LOOP);
    hull_loop(m)
}

/// Original: `S5Airship_Hull_06872a+$2A`.
pub fn hull_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    follow(m, t);
    animate(m, t);
    Flow::Return
}

/// Original: `S5Airship_Nose_06875e`.
pub fn nose(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    plain_init(m, t);
    anim::start(m, t, L::S_NOSE);
    set_handler(m, t, H::NOSE_LOOP);
    nose_loop(m)
}

/// Stamps its collision once when it enters the screen. Original:
/// `S5Airship_Nose_06875e+$2A`.
pub fn nose_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let near = x(m, t) <= L::NOSE_X;
    if taken(m, near, 80) {
        platforms::move_with_scene(m, t);
        scroll::blit_cells(m, t, L::NOSE_CELLS);
        set_handler(m, t, H::NOSE_FOLLOW);
    }
    hull_loop(m)
}

// --- Hatch ----------------------------------------------------------------

/// If the scene unloads, the hatch lowers and leaves. Original:
/// `S5Airship_SealCheck_06894a`.
fn seal_check(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(32);
    let go = !scene_loaded(m);
    when(m, t, go, H::HATCH_FINAL);
    Flow::Return
}

fn hatch_head(m: &mut impl Machine, t: u32) {
    follow(m, t);
    deck_a(m, t);
    animate(m, t);
}

fn hatch_script(m: &mut impl Memory, t: u32, table: u32) {
    let k = u32::from(m.read_u16(t + L::FRAME_K) << 2);
    let s = m.read_u32(table + k);
    let has = s != L::NO_SCRIPT;
    if taken(m, has, 16) {
        anim::start(m, t, s);
    }
}

/// Original: `S5Airship_Hatch_0687b4`.
pub fn hatch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    m.write_u16(t + L::FRAME_K, 0);
    m.write_u16(t + L::OFFSET[2], 0xFFFF);
    anim::alloc_entry(m, t, L::GFX);
    hatch_closed(m)
}

/// Original: `S5Airship_HatchClosed_0687c8`.
pub fn hatch_closed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::OFFSET[1], L::HATCH_DY[0]);
    anim::start(m, t, L::S_HATCH);
    set_handler(m, t, H::HATCH_CLOSED_LOOP);
    hatch_closed_loop(m)
}

/// Original: `S5Airship_HatchClosed_0687c8+$18`.
pub fn hatch_closed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(90);
    hatch_head(m, t);
    let p = owner(m, t);
    let go = m.read_u8(p + L::STATE) == 1;
    when(m, t, go, H::HATCH_OPEN);
    seal_check(m, t)
}

/// Original: `S5Airship_HatchOpen_068804`.
pub fn hatch_open(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::HATCH_SOUND);
    anim::start(m, t, L::S_HATCH);
    set_handler(m, t, H::HATCH_OPEN_LOOP);
    hatch_open_loop(m)
}

/// Goes down to `HATCH_DY[1]`. Original: `S5Airship_HatchOpen_068804+$1C`.
pub fn hatch_open_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    hatch_head(m, t);
    let go = add_u16(m, t + L::OFFSET[1], 1) == L::HATCH_DY[1];
    when(m, t, go, H::HATCH_ANIM);
    seal_check(m, t)
}

/// Open: flags the section (state 2) and animates according to `+$3B`.
/// Original: `S5Airship_HatchAnim_068844`.
pub fn hatch_anim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(138);
    let p = owner(m, t);
    m.write_u8(p + L::STATE, 2);
    add_u16(m, t + L::OFFSET[1], 0xFFFF);
    let k = u16::from(m.read_u8(t + L::SPIN) & 0xF);
    m.write_u16(t + L::FRAME_K, k);
    hatch_script(m, t, L::HATCH_OPEN);
    set_handler(m, t, H::HATCH_ANIM_LOOP);
    hatch_anim_loop(m)
}

/// Original: `S5Airship_HatchAnim_068844+$3C`.
pub fn hatch_anim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(90);
    hatch_head(m, t);
    let p = owner(m, t);
    let go = m.read_u8(p + L::STATE) == 3;
    when(m, t, go, H::HATCH_CLOSE);
    seal_check(m, t)
}

/// Original: `S5Airship_HatchClose_0688a4`.
pub fn hatch_close(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(78);
    hatch_script(m, t, L::HATCH_CLOSE);
    set_handler(m, t, H::HATCH_CLOSE_LOOP);
    hatch_close_loop(m)
}

/// Rises and, once closed, flags the section (state 4). Original:
/// `S5Airship_HatchClose_0688a4+$26`.
pub fn hatch_close_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    hatch_head(m, t);
    let shut = add_u16(m, t + L::OFFSET[1], 0xFFFF) == L::HATCH_DY[0];
    if taken(m, shut, 56) {
        let p = owner(m, t);
        m.write_u8(p + L::STATE, 4);
        set_handler(m, t, H::HATCH_CLOSED);
    }
    seal_check(m, t)
}

/// Original: `S5Airship_HatchFinal_0688f8`.
pub fn hatch_final(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(78);
    hatch_script(m, t, L::HATCH_CLOSE);
    set_handler(m, t, H::HATCH_FINAL_LOOP);
    hatch_final_loop(m)
}

/// Rises to −8 (no deck above 0) and leaves. Original:
/// `S5Airship_HatchFinal_0688f8+$26`.
pub fn hatch_final_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    follow(m, t);
    let below = m.read_u16(t + L::OFFSET[1]) as i16 >= 0;
    if taken(m, below, 16) {
        deck_a(m, t);
    }
    animate(m, t);
    let go = add_u16(m, t + L::OFFSET[1], 0xFFFF) as i16 <= L::HATCH_GONE;
    when(m, t, go, H::GONE);
    Flow::Return
}

/// Original: `Jsr5B6ThenJmpScheduler_06895c`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}
