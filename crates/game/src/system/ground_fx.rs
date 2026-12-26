//! Ground effect under an entity's feet (dust, splashes): a child task that
//! follows its owner and looks at the material of the cell it stands on (the
//! map's two high bits). On landing it plays an impact animation; while walking
//! on a material with an effect, animates it by the direction of movement; on
//! take-off leaves a loose copy that ends by itself.
//!
//! Only in scenes 0 and 9; in the others it is removed when created.
//!
//! Original: `MuzzleFx_InitA_077686` … `MuzzleFx_InitE_07773e`,
//! `MuzzleFx_SceneGate_077640`, `MuzzleFx_SndByScene_077670`,
//! `MuzzleFx_Track_0778a2`, `MuzzleFx_WaitAim_0778fc`, `MuzzleFx_Flash_077912`,
//! `MuzzleFx_Attach_07776c`, `MuzzleFx_Detached_077a16`, the shot impacts
//! (`MuzzleFx_ShotA_077a96` … `MuzzleFx_ShotD_077ac6`,
//! `MuzzleFx_Shot_Run_077ad6`, `MuzzleFx_Shot_Fire_077b68`),
//! `MuzzleFx_SetFlipByDir_077bae`, `MuzzleFx_ReadParentAim_077bc6`,
//! `MuzzleFx_ClampGroundY_077c28`, `Entity_TestSolidAtFeet_027fac`
//! (`asm/props/fx_explosions_platforms_crew_076000.s`).

use super::{anim, boss_part, collision, items, platforms, rng, slope, tasks};
use crate::cycles::branch;
use crate::layout::{ground_fx as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

/// Leftovers of `d3`/`d4` with which the original tests the mask if it does not
/// look at the map.
fn leftover(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// Does entity `t` stand on firm ground? Looks at the solid mask of the cell
/// under its feet (and that the tile type does not forbid it). Returns whether
/// it does and the raw cell (with the material bits). Original:
/// `Entity_TestSolidAtFeet_027fac` (C = no pisa; `d7`).
pub fn solid_at_feet(m: &mut impl Memory, t: u32, at: (u16, u16)) -> (bool, u8) {
    use crate::cycles::{branch, JSR, RTS};
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y).wrapping_sub(1));
    m.spend(12 + 12 + 4 + JSR);
    let tile = collision::lookup_tile(m, t, x, y);
    let (col, row) = tile.frac.unwrap_or(at);
    m.spend(JSR);
    let solid = slope::solid_bit_d5(m, tile.record, x, col, row);
    slope::spend_mask_bit(m, solid);
    let on = !branch(m, !solid) && {
        let no_stand = m.read_u8(tile.record + L::T_NO_STAND) != 0;
        m.spend(16);
        !branch(m, no_stand)
    };
    m.spend(20 + RTS);
    (on, tile.raw)
}

/// Material under the owner: stores it (`MATERIAL`, and the cell in `CELL` if
/// standing) and whether it is airborne (`IN_AIR`). Returns whether it is
/// airborne. Original: `MuzzleFx_ReadParentAim_077bc6` (C).
fn read_ground(m: &mut impl Machine, t: u32) -> bool {
    let o = owner(m, t);
    let at = leftover(m);
    let (on, raw) = solid_at_feet(m, o, at);
    m.spend(72 + if on { 88 } else { 76 });
    branch(m, on);
    m.write_u8(t + L::MATERIAL, raw & L::MATERIAL_BITS);
    if on {
        m.write_u8(t + L::CELL, raw);
    }
    m.write_u8(t + L::IN_AIR, u8::from(!on));
    !on
}

fn material(m: &mut impl Memory, t: u32) -> u8 {
    m.read_u8(t + L::MATERIAL)
}

/// Material without an effect (normal ground or that of bits `$C0`)?
fn plain(m: &mut impl Memory, t: u32) -> bool {
    let mat = material(m, t);
    m.spend(16);
    branch(m, mat == L::PLAIN) || {
        m.spend(16);
        branch(m, mat == L::PLAIN_C0)
    }
}

/// "Deep" cell of material `$80` (another variant of the animation).
fn deep_cell(m: &mut impl Memory, t: u32) -> bool {
    let c = m.read_u8(t + L::CELL);
    m.spend(16);
    let deep = branch(m, c == L::DEEP_A) || {
        m.spend(16);
        !branch(m, c != L::DEEP_B)
    };
    m.spend(if deep { 4 } else { 0 });
    deep
}

/// Sprite flip by material. Original: `MuzzleFx_SetFlipByDir_077bae`.
fn set_flip(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + T::FLAGS);
    let flip = material(m, t) != L::MATERIAL_80;
    m.spend(32 + 16);
    if !branch(m, flip) {
        m.spend(16);
    }
    m.write_u8(t + T::FLAGS, if flip { f | L::FLIP } else { f & !L::FLIP });
}

/// On material `$40` (water) the effect stays on the surface. Original:
/// `MuzzleFx_ClampGroundY_077c28`.
fn clamp_to_surface(m: &mut impl Memory, t: u32) {
    let mat = material(m, t);
    m.spend(16 + 16);
    if branch(m, mat != L::MATERIAL_40) {
        return;
    }
    let scene = m.read_u8(L::SCENE);
    m.spend(28);
    let low = branch(m, scene == L::LOW_WATER_SCENES[0]) || {
        m.spend(20);
        !branch(m, scene != L::LOW_WATER_SCENES[1])
    };
    m.spend(28 + if low { 4 } else { 0 });
    let level = if low { L::LOW_WATER } else { L::WATER };
    let (_, y) = anim::world_to_screen(m, 0, level);
    m.write_u16(t + L::Y, y);
}

fn save_pos(m: &mut impl Memory, t: u32) {
    m.spend(56);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.write_u16(t + L::PREV_X, x);
    m.write_u16(t + L::PREV_Y, y);
}

fn follow(m: &mut impl Memory, t: u32) {
    let o = owner(m, t);
    let (x, y) = (m.read_u16(o + L::X), m.read_u16(o + L::Y));
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
}

/// Starts script `k` of the task's table stored in `table` (`NO_SCRIPT` =
/// none).
fn start_from(m: &mut impl Memory, t: u32, table: u32, k: u16) {
    let s = m.read_u32(table.wrapping_add(u32::from(k) * 4));
    if !branch(m, s == L::NO_SCRIPT) {
        m.spend(16);
        anim::start(m, t, s);
    }
}

/// If the owner is being removed, so is this one. Original: `$0007B2`.
fn tail(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(16 + 16);
    let gone = boss_part::parent_finishing(m, t);
    if !branch(m, !gone) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::FINISH);
    }
    Flow::Return
}

/// Is it a scene with ground effects? (counts up to the `rts` or the removal).
/// Original: `MuzzleFx_SceneGate_077640`.
fn scene_allowed(m: &mut impl Memory) -> bool {
    let scene = m.read_u8(L::SCENE);
    m.spend(20);
    let ok = branch(m, scene == L::SCENES[0]) || {
        m.spend(20);
        branch(m, scene == L::SCENES[1])
    };
    m.spend(if ok { 60 } else { 8 });
    ok
}

/// Sprites of the effect (different in scene 5) and its layer. Original:
/// `MuzzleFx_SndByScene_077670`.
fn gfx(m: &mut impl Memory) -> u16 {
    let scene = m.read_u8(L::SCENE);
    m.spend(24 + 16);
    if branch(m, scene != L::ALT_GFX_SCENE) {
        return L::GFX;
    }
    m.spend(4);
    L::ALT_GFX
}

/// Setup of variant `k` (its four script tables) and on to tracking. Original:
/// `MuzzleFx_InitA_077686` … `MuzzleFx_InitE_07773e`.
pub fn start(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(16);
    if !scene_allowed(m) {
        // The original removes itself from inside the subroutine that checks
        // the scene (with its return address still on the stack).
        let sp = m.stack_pointer().wrapping_sub(4);
        m.set_stack_pointer(sp);
        m.write_u32(sp, L::START_RETURN[k]);
        return tasks::finish(m);
    }
    m.spend(118 - 16);
    let g = gfx(m);
    anim::alloc_entry(m, t, g);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    for (f, v) in L::TABLE_FIELDS.into_iter().zip(L::VARIANTS[k]) {
        m.write_u32(t + f, v);
    }
    m.write_u32(t + T::HANDLER, L::TRACK);
    track(m)
}

/// Follows the owner in the air until it lands. Original:
/// `MuzzleFx_Track_0778a2`.
pub fn track(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    save_pos(m, t);
    follow(m, t);
    let air = read_ground(m, t);
    if branch(m, !air) {
        m.spend(44);
        set_flip(m, t);
        m.write_u32(t + T::HANDLER, L::LAND);
    } else {
        let mat = material(m, t);
        m.spend(16);
        let stay = branch(m, mat == L::MATERIAL_40) || {
            m.spend(16);
            branch(m, mat == L::MATERIAL_80)
        };
        if !stay {
            m.spend(38);
            m.write_u32(t + T::HANDLER, L::WAIT);
        }
    }
    tail(m, t)
}

/// Waits (without following) for the owner to land. Original:
/// `MuzzleFx_WaitAim_0778fc`.
pub fn wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 8);
    let air = read_ground(m, t);
    if !branch(m, air) {
        m.spend(44);
        set_flip(m, t);
        m.write_u32(t + T::HANDLER, L::LAND);
    }
    tail(m, t)
}

/// Landing: starts the impact animation. Original: `MuzzleFx_Flash_077912`.
pub fn land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 50 + 28);
    read_ground(m, t);
    let mat = material(m, t);
    let k = u16::from(!branch(m, mat != L::MATERIAL_80) && deep_cell(m, t));
    let table = m.read_u32(t + L::LAND_SCRIPTS);
    start_from(m, t, table, k);
    m.write_u32(t + T::HANDLER, L::LAND_RUN);
    land_run(m)
}

/// During the impact: if the owner takes off again, leaves a loose copy and
/// goes back to tracking; at the end, goes on to walking. Original:
/// `MuzzleFx_Flash_077912+0x46`.
pub fn land_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    save_pos(m, t);
    follow(m, t);
    let air = read_ground(m, t);
    if !branch(m, !air) {
        m.spend(88 - 16);
        clamp_to_surface(m, t);
        m.write_u32(t + T::HANDLER, L::TRACK);
        read_ground(m, t);
        if !plain(m, t) {
            m.spend(136);
            let c = detach(m, t);
            let o = owner(m, t);
            let g = m.read_u16(o + L::GRAVITY);
            m.write_u16(c + L::GRAVITY, g);
            let cell = m.read_u16(t + L::CELL);
            m.write_u16(c + L::CELL, cell);
            let flip = m.read_u8(t + T::FLAGS) & L::FLIP;
            if !branch(m, flip == 0) {
                m.spend(26);
            }
            let f = m.read_u8(c + T::FLAGS) & !L::FLIP;
            m.write_u8(c + T::FLAGS, f | flip);
        }
    } else if !plain(m, t) {
        m.spend(48);
        clamp_to_surface(m, t);
        set_flip(m, t);
        let done = anim::step(m, t);
        if !branch(m, !done) {
            m.spend(28);
            m.write_u32(t + T::HANDLER, L::WALK);
        }
    }
    tail(m, t)
}

/// Loose copy of the effect at the current position.
fn detach(m: &mut impl Machine, t: u32) -> u32 {
    let (c, _) = tasks::spawn_last(m, L::DETACHED, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Original: `MuzzleFx_Attach_07776c`.
pub fn walk_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::WALK_IDX, L::NO_IDX);
    m.write_u32(t + T::HANDLER, L::WALK_RUN);
    walk(m)
}

/// Walking: the animation depends on whether the owner is still or going to one
/// side (and, on material `$80`, on the cell and on a stretch of the map); if
/// it takes off, leaves a loose copy and goes back to tracking. Original:
/// `MuzzleFx_Attach_07776c+0xC`.
pub fn walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    save_pos(m, t);
    read_ground(m, t);
    follow(m, t);
    clamp_to_surface(m, t);
    let o = owner(m, t);
    let vx = m.read_u16(o + L::VEL_X) as i16;
    let mut k = 0;
    if !branch(m, vx == 0) {
        m.spend(16);
        k = L::IDX_RIGHT;
        if !branch(m, vx > 0) {
            m.spend(4);
            k = L::IDX_LEFT;
        }
    }
    let mat = material(m, t);
    m.spend(16);
    if !branch(m, mat != L::MATERIAL_80) {
        if deep_cell(m, t) {
            k += L::IDX_DEEP;
        }
        let x = m.read_u16(t + L::X).wrapping_add(m.read_u16(L::CAMERA_X));
        // With the body of `$0440BC` (screen → world).
        m.spend(92 + 60);
        if !branch(m, x < L::SHALLOW_FROM) {
            m.spend(8);
            if !branch(m, x >= L::SHALLOW_TO) {
                m.spend(4);
                k += 1;
            }
        }
    }
    let old = m.read_u16(t + L::WALK_IDX);
    m.spend(12);
    if !branch(m, k == old) {
        m.spend(62);
        m.write_u16(t + L::WALK_IDX, k);
        let table = m.read_u32(t + L::WALK_SCRIPTS);
        start_from(m, t, table, k);
    }
    if !plain(m, t) {
        let air = m.read_u8(t + L::IN_AIR) == 1;
        m.spend(16);
        if !branch(m, air) {
            m.spend(114);
            set_flip(m, t);
            let k = u32::from(m.read_u16(t + L::WALK_IDX));
            let s = m.read_u32(L::WALK_FRAMES + k * 4);
            m.write_u32(t + L::FRAMES, s);
            anim::step(m, t);
        } else {
            m.write_u32(t + T::HANDLER, L::TRACK);
            m.spend(152);
            let c = detach(m, t);
            let cell = m.read_u16(t + L::CELL);
            m.write_u16(c + L::CELL, cell);
            let flip = m.read_u8(t + T::FLAGS) & L::FLIP;
            let f = m.read_u8(c + T::FLAGS);
            m.write_u8(c + T::FLAGS, f | flip);
        }
    }
    tail(m, t)
}

/// Shot impact `k` (A…D): checks the scene, stores the script table and looks
/// at where it landed. Original: `MuzzleFx_ShotA_077a96` …
/// `MuzzleFx_ShotD_077ac6`.
pub fn shot(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(16);
    if !scene_allowed(m) {
        // As in `start`: removed from inside the scene subroutine.
        let sp = m.stack_pointer().wrapping_sub(4);
        m.set_stack_pointer(sp);
        m.write_u32(sp, L::SHOT_START_RETURN[k]);
        return tasks::finish(m);
    }
    m.spend(40 - 16);
    let g = gfx(m);
    anim::alloc_entry(m, t, g);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    m.write_u32(t + L::DETACH_SCRIPTS, L::SHOT_SCRIPTS[k]);
    shot_run(m)
}

/// Where the shot landed: on water or material `$80` it stays (and goes on to
/// the animation); on other ground it is removed. Original:
/// `MuzzleFx_Shot_Run_077ad6`.
pub fn shot_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    save_pos(m, t);
    follow(m, t);
    let in_air = read_ground(m, t);
    let mat = material(m, t);
    branch(m, in_air);
    // In the air it tests material `$80` first; on the ground, `$40`.
    let order = if in_air { [L::MATERIAL_80, L::MATERIAL_40] } else { [L::MATERIAL_40, L::MATERIAL_80] };
    m.spend(16);
    let hit = branch(m, mat == order[0]) || {
        m.spend(16);
        // The second branch of the air path is `bne` (the other way round).
        let same = mat == order[1];
        branch(m, same != in_air);
        same
    };
    if hit {
        m.spend(80);
        if mat == L::MATERIAL_40 {
            m.spend(16);
            clamp_to_surface(m, t);
        }
        m.write_u32(t + T::HANDLER, L::SHOT_FIRE);
        let o = owner(m, t);
        let g = m.read_u16(o + L::GRAVITY);
        m.write_u16(t + L::GRAVITY, g);
        set_flip(m, t);
    } else if !in_air {
        m.spend(38);
        // In the air over another material it stays in the same routine.
        m.write_u32(t + T::HANDLER, L::FINISH);
    }
    m.spend(20);
    let gone = items::out_of_view_seen(m, t, None);
    if !branch(m, !gone) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::FINISH);
    }
    tail(m, t)
}

/// Impact animation (with table A, scattered at random in X), then goes on as a
/// loose copy. Original: `MuzzleFx_Shot_Fire_077b68`.
pub fn shot_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let scripts = m.read_u32(t + L::DETACH_SCRIPTS);
    let mat = material(m, t);
    m.spend(20 + 4 + 26);
    let jitter = !branch(m, scripts != L::SHOT_SCRIPTS[0]) && {
        m.spend(16);
        !branch(m, mat == L::MATERIAL_80)
    };
    if jitter {
        m.spend(40);
        let (r, _) = rng::next(m);
        let dx = ((r & L::SHOT_JITTER_MASK) as i16).wrapping_add(L::SHOT_JITTER_MIN);
        let x = m.read_u16(t + L::X).wrapping_add(dx as u16);
        m.write_u16(t + L::X, x);
    }
    let k = u16::from(deep_cell(m, t));
    let table = m.read_u32(t + L::DETACH_SCRIPTS);
    detached_with(m, t, table, k)
}

/// Loose copy: the take-off animation (from its parent's table) until it ends
/// or leaves the view. Original: `MuzzleFx_Detached_077a16`.
pub fn detached(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let cell = m.read_u8(t + L::CELL);
    m.spend(20 + 32);
    // Cell `$82` goes straight to the first animation.
    let deep = !branch(m, cell == L::DEEP_A) && {
        m.spend(16);
        !branch(m, cell != L::DEEP_B)
    };
    m.spend(if deep { 4 } else { 0 });
    let k = u16::from(deep);
    let o = owner(m, t);
    let table = m.read_u32(o + L::DETACH_SCRIPTS);
    detached_with(m, t, table, k)
}

/// Animation `k` of `table` and the loop of the loose copy. Original:
/// `MuzzleFx_Detached_077a16__L077a36`.
fn detached_with(m: &mut impl Machine, t: u32, table: u32, k: u16) -> Flow {
    m.spend(34 + 72);
    start_from(m, t, table, k);
    let g = gfx(m);
    anim::alloc_entry(m, t, g);
    let a = m.read_u16(t + L::ATTR).wrapping_add(1);
    m.write_u16(t + L::ATTR, a);
    m.write_u32(t + T::HANDLER, L::DETACHED_RUN);
    detached_run(m)
}

/// Original: `MuzzleFx_Detached_077a16+0x4A`.
pub fn detached_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::FINISH);
    }
    m.spend(20 + 16);
    let gone = items::out_of_view_seen(m, t, None);
    if !branch(m, !gone) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::FINISH);
    }
    Flow::Return
}
