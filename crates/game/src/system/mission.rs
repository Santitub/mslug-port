//! Mission task (`script::MISSION_TASK`): loads the scene, moves the camera
//! following the players and creates the enemies of the mission's spawn table
//! as the camera advances. Original: `Attract_State0_Handler_0967FE` …
//! `Attract_State7_Handler_09698A`, `$0969C2`, `$096A0E`, `$096B7E`, `$05DCCE`,
//! `$04498E`.

use super::{hud, scene, scroll, tasks};
use crate::cycles::{branch, dbra, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR, RTS};
use crate::layout::{mission as M, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Start of mission `k` (0–5, 7): loads its scene and goes to the loop.
pub fn start(m: &mut impl Machine, k: u8) -> Flow {
    let t = m.task_register();
    m.write_u8(t + M::INDEX, k);
    // `Attract_StateN`: index, `jsr SceneLoader_Main_043568`, and the rest up
    // to the loop (the load counts its own time). 7 has no spawns: it does not
    // reset the cursor.
    m.spend(4 + 12 + JSR);
    scene::load(m, k);
    m.spend(16 + if k != M::NO_SPAWNS { 12 } else { 0 } + 16 + 12);
    m.write_u8(M::SCRIPTED_PAD, 0);
    let spawns = k != M::NO_SPAWNS;
    if spawns {
        m.write_u16(t + M::CURSOR, 0);
    }
    m.write_u32(t + T::HANDLER, M::RUN[usize::from(k)]);
    run(m)
}

/// Mission loop: camera, spawns (except in mission 7) and debug aids. Original:
/// the loop of each `Attract_StateN`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let spawns = m.read_u8(t + M::INDEX) != M::NO_SPAWNS;
    m.spend(JSR);
    let (a, b) = scroll::focus(m);
    m.spend(JSR);
    scroll::follow(m, a, b);
    if spawns {
        m.spend(JSR);
        spawn_due(m, t, M::CAMERA_X);
    }
    m.spend(JSR);
    debug_hud(m);
    m.spend(JSR);
    debug_picks(m, t);
    m.write_u8(M::EDGE_ENABLE, 1);
    m.spend(16 + RTS);
    Flow::Return
}

/// Spawn table of mission `k` (at most 7). Original: `$096B7E`.
pub fn spawn_table(m: &mut impl Memory, k: u8) -> u32 {
    // Signed `ble`, like the original.
    m.spend(8 + if (k as i8) <= M::LAST_TABLE as i8 { BT } else { BN + 4 } + 8 + 10 + 16 + 18 + RTS);
    let k = u32::from(k.min(M::LAST_TABLE));
    m.read_u32(M::SPAWN_TABLES + k * 4)
}

/// Creates all the spawns whose X is within `SPAWN_AHEAD` of the left edge of
/// camera `camera`. Original: `$0969C2` (main camera), `$096A0E` (`CAMERA_B`).
pub fn spawn_due(m: &mut impl Machine, t: u32, camera: u32) {
    loop {
        if m.halted() {
            return;
        }
        // The original looks up the table again on every pass.
        let k = m.read_u8(t + M::INDEX);
        let table = spawn_table(m, k);
        m.spend(12 + JSR + 4 + 12 + 18);
        let e = table + u32::from(m.read_u16(t + M::CURSOR));
        let end = m.read_u16(e) == M::END;
        if branch(m, end) {
            m.spend(RTS);
            return;
        }
        let x = m.read_u16(e + M::ENTRY_X);
        let edge = m.read_u16(camera).wrapping_add(M::SPAWN_AHEAD);
        m.spend(14 + 20 + 4 + 8 + 4 + 8);
        if branch(m, (x.wrapping_sub(edge) as i16) >= 0) {
            m.spend(RTS);
            return;
        }
        m.spend(4 + 8 + 8 + JSR + 16 + BRA);
        spawn(m, e);
        let c = m.read_u16(t + M::CURSOR).wrapping_add(M::ENTRY_LEN);
        m.write_u16(t + M::CURSOR, c);
    }
}

/// Creates spawn `e`: type 2 = fixed task under `ENEMY_PARENT`; otherwise,
/// child of `SPAWN_PARENT`. The new task remembers its entry in `+$3C`.
/// Original: `$05DCCE` (and `$04498E`).
pub fn spawn(m: &mut impl Machine, e: u32) -> u32 {
    let routine = m.read_u32(e + M::ENTRY_ROUTINE);
    let fixed = m.read_u8(e) == M::KIND_FIXED;
    // The fixed one goes through `$04498E`.
    m.spend(20 + 12 + if fixed { BT + 16 + JSR + 14 + 20 + JSR + 16 + 12 + RTS } else { BN + 20 + 16 + JSR + BRA } + 20 + 16 + RTS);
    let c = if fixed {
        let c = tasks::spawn(m, routine, M::ENEMY_PARENT);
        let f = m.read_u8(c + T::FLAGS);
        m.write_u8(c + T::FLAGS, f | M::FIXED_FLAG);
        c
    } else {
        tasks::spawn(m, routine, M::SPAWN_PARENT)
    };
    m.write_u32(c + M::ENTRY_PTR, e);
    c
}

/// `v` in BCD (8 digits; if it does not fit, `$99999999`). Original:
/// `Decimal_Clamp99999999_05D8F2` (with `$05D904` and `$05D920`).
pub fn to_bcd(v: u32) -> u32 {
    if v >= 99_999_999 {
        return 0x9999_9999;
    }
    let (mut v, mut out, mut shift) = (v, 0u32, 0);
    while v != 0 {
        out |= (v % 10) << shift;
        v /= 10;
        shift += 4;
    }
    out
}

/// Time of [`to_bcd`] for a word: for each digit, a bit-by-bit division by ten
/// (32 passes).
fn spend_bcd(m: &mut impl Memory, v: u32) {
    m.spend(8 + BT + 8 + 20);
    let (mut v, mut shift) = (v, 0);
    while !branch(m, v == 0) {
        m.spend(4 + 38 + 6 + 2 * shift + 8 + BN + 4 + BN + 4 + dbra(32) + RTS);
        let mut rest = 0;
        for k in (0..32).rev() {
            rest = rest << 1 | (v >> k & 1);
            m.spend(16);
            if !branch(m, rest < 10) {
                m.spend(8);
                rest -= 10;
            }
        }
        v /= 10;
        shift += 4;
    }
    m.spend(4);
}

/// With bit 0 of `DEBUG`: scene and camera variables on the fix layer.
/// Original: `Debug_DrawHUDVars_096A80`.
pub fn debug_hud(m: &mut impl Memory) {
    if m.read_u8(M::DEBUG) & M::DEBUG_HUD == 0 {
        m.spend(20 + BT + RTS);
        return;
    }
    m.spend(20 + BN);
    for (at, var) in M::DEBUG_HUD_WORDS {
        m.spend(36);
        let v = m.read_u16(var);
        hud::put_hex4(m, at, v);
    }
    for (at, var) in M::DEBUG_HUD_CAMERA {
        m.spend(44);
        let v = m.read_u16(var);
        hud::put_hex4(m, at, v);
    }
    for (at, var) in M::DEBUG_HUD_DEC {
        m.spend(52);
        let v = u32::from(m.read_u16(var));
        spend_bcd(m, v);
        let v = to_bcd(v);
        m.spend(16);
        hud::put_hex4(m, at, v as u16);
    }
    m.spend(44);
    let (at, var) = M::DEBUG_HUD_BYTE;
    let v = u16::from(m.read_u8(var));
    hud::put_hex4(m, at, v);
    m.spend(RTS);
}

/// Debug shortcuts (bits 2 and 7 of `DEBUG`): with pad 2 in the combination,
/// launches the screen sweep. Original: `DebugTriggers_TwoBits_096B24`.
pub fn debug_picks(m: &mut impl Memory, t: u32) {
    m.spend(RTS);
    for (bit, routine) in M::DEBUG_PICKS {
        if m.read_u8(M::DEBUG) & bit == 0 {
            m.spend(20 + BT);
            continue;
        }
        m.spend(20 + BN + JSR + 38 + 18);
        let button = m.read_u8(M::DEBUG_PAD) & M::DEBUG_PAD_BUTTON != 0;
        branch(m, button);
        m.spend(20 + RTS);
        if branch(m, !button) {
            continue;
        }
        m.spend(JSR + 38 + 26);
        let dir = m.read_u8(M::DEBUG_PAD) & 0x0F == M::DEBUG_PAD_DIR;
        branch(m, dir);
        m.spend(20 + RTS);
        if !branch(m, !dir) {
            m.spend(36);
            tasks::spawn(m, routine, t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::to_bcd;

    #[test]
    fn bcd() {
        assert_eq!(to_bcd(0), 0);
        assert_eq!(to_bcd(0xFFFF), 0x6_5535);
        assert_eq!(to_bcd(1234), 0x1234);
        assert_eq!(to_bcd(99_999_998), 0x9999_9998);
        assert_eq!(to_bcd(99_999_999), 0x9999_9999);
        assert_eq!(to_bcd(u32::MAX), 0x9999_9999);
    }
}
