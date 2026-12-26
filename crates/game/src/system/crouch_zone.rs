//! Crouch zones: pairs of sensors (one per player) left next to a piece of
//! scenery; while the player faces the same way as the sensor and is inside its
//! box, they force a crouch (bit 0 of `+$88`). If created in the air they fall
//! to the ground; removed out of view. Original:
//! `asm/player/arm_weapon_fx_0388f0.s` (`DuckTrigger_SpawnPairRight_038f12`,
//! `DuckTrigger_SpawnPairLeft_038f48`, `DuckTrigger_P1Right_039010`,
//! `DuckTrigger_P1Left_039030`, `DuckTrigger_P2Right_039050`,
//! `DuckTrigger_P2Left_039070`, `DuckTrigger_Fall_0390e0`,
//! `DuckTrigger_Ground_0390f0`).

use crate::cycles::{branch, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JMP_ABS, RTS};
use super::{anim, collision, items, manual_icons, motion, pickup, platforms, slug, tasks};
use crate::layout::{crouch_zone as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Creates both players' sensors (`pair`) with the task's parameter and is
/// removed.
fn spawn_pair(m: &mut impl Machine, pair: [u32; 2]) -> Flow {
    let t = m.task_register();
    m.spend(144);
    for h in pair {
        let c = tasks::spawn(m, h, t);
        anim::copy_sprite_pos(m, t, c);
        let p = m.read_u8(t + L::PARAM);
        m.write_u8(c + L::PARAM, p);
    }
    tasks::finish(m)
}

/// Pair facing right. Original: `DuckTrigger_SpawnPairRight_038f12+2` (the
/// entry `$038F12` only copies `d0` to `d3` first).
pub fn pair_right(m: &mut impl Machine) -> Flow {
    spawn_pair(m, L::PAIR_RIGHT)
}

/// Pair facing left. Original: `DuckTrigger_SpawnPairLeft_038f48`.
pub fn pair_left(m: &mut impl Machine) -> Flow {
    spawn_pair(m, L::PAIR_LEFT)
}

/// Sensor of player `player` (0/1), facing left if `left`. Original:
/// `DuckTrigger_P1Right_039010` and following (all four entries share
/// `DuckTrigger_P2Left_039070+$20`).
pub fn sensor(m: &mut impl Machine, player: usize, left: bool) -> Flow {
    let t = m.task_register();
    m.spend(98 + 112);
    m.write_u32(t + L::TEMPLATE, L::S_TEMPLATE);
    let f = m.read_u8(t + L::FLIP);
    m.write_u8(t + L::FLIP, if left { f | 1 } else { f & !1 });
    m.write_u32(t + L::TARGET, L::PLAYERS[player]);
    m.write_u32(t + L::BOX, L::OVERLAP_BOX);
    anim::alloc_entry(m, t, if left { L::GFX_LEFT } else { L::GFX_RIGHT });
    anim::start(m, t, L::S_SENSOR);
    manual_icons::stop_motion(m, t);
    let in_air = m.read_u8(t + L::PARAM) == 1;
    let mut placed = branch(m, !in_air);
    if !placed {
        m.spend(16);
        let landed = collision::snap_to_ground(m, t);
        placed = branch(m, landed);
    }
    if !placed {
        m.spend(62);
        let y = m.read_u16(t + L::Y);
        m.write_u16(t + L::Y, y.wrapping_add(L::FALL_DY));
        m.write_u16(t + L::VEL_Y, L::FALL_VY);
        set_handler(m, t, L::FALL);
        return fall(m);
    }
    m.spend(38);
    set_handler(m, t, L::GROUND);
    ground(m)
}

/// Falls to the ground (with the row the original leaves in `d4`). Original:
/// `DuckTrigger_Fall_0390e0`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let row = m.regs().d[4] as u16;
    m.spend(16);
    let landed = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    if !branch(m, !landed) {
        m.spend(28);
        set_handler(m, t, L::GROUND);
    }
    ground(m)
}

/// Moves with the scene; removed out of view; if its player faces the same way
/// and is inside the box, makes them crouch. Original:
/// `DuckTrigger_Ground_0390f0`.
pub fn ground(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    if items::out_of_view(m, t, Some(L::VIEW_BOX)) {
        m.spend(BN + JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(BT + 52);
    let p = m.read_u32(t + L::TARGET);
    let same_side = (m.read_u8(t + L::FLIP) ^ m.read_u8(p + L::FLIP)) & 1 == 0;
    if !branch(m, !same_side) {
        m.spend(32);
        let b = m.read_u32(t + L::BOX);
        let inside = pickup::in_box(m, t, p, b);
        if !branch(m, !inside) {
            m.spend(32);
            let f = m.read_u8(p + L::FORCE_CROUCH);
            m.write_u8(p + L::FORCE_CROUCH, f | 1);
        }
    }
    m.spend(RTS);
    Flow::Return
}
