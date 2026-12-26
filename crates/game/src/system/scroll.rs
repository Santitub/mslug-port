//! Scene scrolling: the machine that every frame runs the scroll script
//! (`scene::SCRIPT_PC`), moves the main camera within its limits, measures the
//! mission progress, smooths the camera vertically and drags the four layer
//! cameras (with their column repainting in the vblank). Also includes the
//! query of the first layer's collision map. Original:
//! `SceneScriptVM_Frame_0437DA`, `SceneScript_EdgeArrivalTest_043CE2`,
//! `Scroll_ClampToRange_043E3A`, `Camera_ResetSmoothing_0434EA`,
//! `Camera_SmoothingIntegrate_0434F8`, `CameraApplyAll4_043D86` / `$043DAA`,
//! `Buffer_ClearBlock1024L_043EDA`, `CollMap_RowToLocalY_043EEC`,
//! `CollMap_TestPoint_043F02`, `$04CAC4`, `$04CB88`, `$051B1C`, `$051B38`,
//! `$051B3E`, `$051B80`, `$051ECE`, `TransformCommit_MMIO_051F30`, `$051F94`.

use super::{irq, layer, scene, sound, sprite, video};
use crate::cycles::{branch, dbra, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, JSR, RTS};
use crate::layout::{focus as F, hw, scene as SC, scroll as L, sprites as S, system as Y};
use crate::mem::{Machine, Memory};

fn read_i16(m: &mut impl Memory, a: u32) -> i16 {
    m.read_u16(a) as i16
}

/// One frame of the scroll script. `vel` are the X and Y speeds (16.16)
/// requested by the caller (unless some are fixed in `SEED_VEL`).
pub fn frame(m: &mut impl Machine, vel: (u32, u32)) {
    let seeded = m.read_u16(L::SEED_LATCH) != 0;
    m.spend(16 + if seeded { BN + 20 + 20 } else { BT } + 20);
    let vel = if seeded {
        (m.read_u32(L::SEED_VEL[0]), m.read_u32(L::SEED_VEL[1]))
    } else {
        vel
    };
    let mut r = m.regs();
    r.d[0] = vel.0;
    r.d[1] = vel.1;
    for t in L::TICKS {
        m.spend(JSR);
        m.call_original(t, &mut r);
    }
    m.set_regs(r);
    run_script(m);
    end_frame(m, vel);
}

/// Runs script commands until the one that closes the frame.
fn run_script(m: &mut impl Machine) {
    loop {
        if m.halted() {
            return;
        }
        let pc = m.read_u32(L::PC);
        let op = m.read_u16(pc);
        // $04380C: reading the command and jumping to its code.
        m.spend(20 + 8 + 4 + 4 + 8 + op_cycles(op) - op_tail(op));
        let next = match op {
            L::OP_END_FRAME => return,
            L::OP_WAIT => {
                // Script code: returns d0.b != 0 while it must wait; otherwise,
                // leaves in a1 where the script goes on.
                let r = embedded(m, pc + 2).unwrap_or_else(|| {
                    call(m, pc + 2, |r| {
                        r.a[0] = pc;
                        r.a[1] = pc;
                    })
                });
                m.spend(4);
                if branch(m, r.d[0] as u8 != 0) {
                    return;
                }
                m.spend(20 + BRA);
                r.a[1]
            }
            L::OP_CALL_JUMP => {
                embedded(m, pc + 2)
                    .unwrap_or_else(|| {
                        call(m, pc + 2, |r| {
                            r.a[0] = pc;
                            r.a[1] = pc;
                        })
                    })
                    .a[0]
            }
            L::OP_CALL_ARGS => {
                m.write_u32(L::PC, pc + 14);
                let f = m.read_u32(pc + 2);
                call(m, f, |r| {
                    r.a[0] = pc + 6;
                    r.a[1] = f;
                });
                continue;
            }
            L::OP_SPRITE_LIST => {
                let end = video::load_high_entries(m, pc + 2);
                m.spend(op_tail(op));
                end + 2
            }
            _ => {
                let len = op_len(op);
                m.write_u32(L::PC, pc + len);
                simple_op(m, op, pc);
                // The tile-clearing one spends it before checking the
                // collision.
                if op != L::OP_CLEAR_TILES {
                    m.spend(op_tail(op));
                }
                continue;
            }
        };
        m.write_u32(L::PC, next);
    }
}

/// Scene scripts carry small 68000 routines embedded after commands `OP_WAIT` /
/// `OP_CALL_JUMP`. They all follow one of these patterns, which are run here
/// without going through the original code:
///
/// - wait: `cmpi.{b,w} #v,(abs).l ; s<cc> d0 ; lea next(pc),a1 ; rts` (d0.b =
///   $FF while it must keep waiting);
/// - jump: `move.{b,l} #v,(abs).l ; lea next(pc),a0 ; rts`.
///
/// Returns `None` if the code matches no pattern.
fn embedded(m: &mut impl Machine, at: u32) -> Option<crate::mem::Regs> {
    let mut r = m.regs();
    let op = m.read_u16(at);
    let rest = match op {
        L::EMB_CMPI_B | L::EMB_CMPI_W => {
            let v = m.read_u16(at + 2);
            let addr = m.read_u32(at + 4);
            let (x, v) = if op == L::EMB_CMPI_B {
                (u16::from(m.read_u8(addr)), v & 0xFF)
            } else {
                (m.read_u16(addr), v)
            };
            let set = match m.read_u16(at + 8) {
                L::EMB_SCS => x < v,
                L::EMB_SHI => x > v,
                L::EMB_SNE => x != v,
                L::EMB_SEQ => x == v,
                _ => return None,
            };
            r.d[0] = (r.d[0] & !0xFF) | if set { 0xFF } else { 0 };
            r.carry = x < v;
            at + 10
        }
        L::EMB_MOVE_B => {
            let v = m.read_u16(at + 2) as u8;
            let addr = m.read_u32(at + 4);
            m.write_u8(addr, v);
            at + 8
        }
        L::EMB_MOVE_L => {
            let v = m.read_u32(at + 2);
            let addr = m.read_u32(at + 6);
            m.write_u32(addr, v);
            r.carry = false;
            at + 10
        }
        _ => return None,
    };
    let lea = m.read_u16(rest);
    if m.read_u16(rest + 4) != L::EMB_RTS {
        return None;
    }
    let target = (rest + 2).wrapping_add(m.read_u16(rest + 2) as i16 as u32);
    match lea {
        L::EMB_LEA_A1 if matches!(op, L::EMB_CMPI_B | L::EMB_CMPI_W) => r.a[1] = target,
        L::EMB_LEA_A0 if matches!(op, L::EMB_MOVE_B | L::EMB_MOVE_L) => r.a[0] = target,
        _ => return None,
    }
    m.set_regs(r);
    m.spend(match op {
        L::EMB_CMPI_B | L::EMB_CMPI_W => 20 + 4,
        L::EMB_MOVE_L => 20,
        _ => 16,
    } + 16 + RTS);
    Some(r)
}

/// Cycles of each script command: its entry in the jump table, its
/// instructions, the `jsr`s it makes and the return to `$04380C`. What it calls
/// and the data-dependent branches are counted separately.
fn op_cycles(op: u16) -> u32 {
    // `lea n(a1),a0 ; move.l a0,SCRIPT_PC` ... `bra $04380C`.
    const NEXT: u32 = 16 + 20 + BRA;
    // `publish_bases`: three `move.w (abs).l,(abs).l`.
    const BASES: u32 = 3 * 28;
    // New position: parameters to the high half and the three copies.
    const POSITION: u32 = 12 + 12 + 4 * 4 + 3 * 20;
    let body = match op {
        L::OP_BIND_PATH => NEXT + 16 + 28 + 16 + 16 + 16 + 12 + 12 + 16 + JSR,
        L::OP_SET_FIELDS => NEXT + 16 + 20 + 20 + 20,
        L::OP_END_FRAME => 0,
        L::OP_WARP => NEXT + POSITION + 16 + 16 + 16 + 16 + BASES + BSR,
        L::OP_SET_TILE => NEXT + 12 + 12 + 16 + JSR,
        L::OP_DETACH => NEXT + 16 + 16 + JSR + JSR,
        L::OP_WAIT => JSR,
        L::OP_SHOW | L::OP_HIDE => NEXT + 16 + JSR,
        L::OP_PROBE_SHOW => NEXT + 16 + BSR + JSR,
        L::OP_SPRITE_LIST => 16 + JSR + 8 + 20 + BRA,
        L::OP_CLEAR_TILES => 16 + 20 + 16 + JSR + 16,
        L::OP_LSPC_MODE => NEXT + 24,
        L::OP_CALL_ARGS => NEXT + 16 + 16 + JSR,
        L::OP_SPAWN => NEXT + 16 + 14 + JSR + 12 + 12,
        L::OP_LIMITS => NEXT + 5 * 24,
        L::OP_PAIR => NEXT + 2 * 24,
        L::OP_TILE_TABLE => NEXT + 16 + 16 + JSR,
        L::OP_AXIS => NEXT + 12 + 16 + BASES,
        L::OP_SOUND => NEXT + 12 + JSR,
        L::OP_CALL_JUMP => JSR + 20 + BRA,
        L::OP_SET_POS => NEXT + POSITION + BASES + 16 + 16 + BSR,
        // The last one of the table: the jump falls inside, without `bra`.
        L::OP_SET_PROGRESS => return NEXT + 24 + BASES,
        _ => 0,
    };
    BRA + body
}

/// The part of [`op_cycles`] that comes after touching the video.
fn op_tail(op: u16) -> u32 {
    match op {
        L::OP_DETACH | L::OP_PROBE_SHOW => JSR + BRA,
        L::OP_HIDE => BRA,
        L::OP_SPRITE_LIST => 8 + 20 + BRA,
        L::OP_CLEAR_TILES => 16,
        _ => 0,
    }
}

/// Size of the fixed-length commands.
fn op_len(op: u16) -> u32 {
    match op {
        L::OP_BIND_PATH => 22,
        L::OP_SET_FIELDS | L::OP_LIMITS => 12,
        L::OP_TILE_TABLE => 10,
        L::OP_SET_TILE => 8,
        L::OP_WARP | L::OP_DETACH | L::OP_SHOW | L::OP_HIDE | L::OP_PROBE_SHOW | L::OP_CLEAR_TILES
        | L::OP_SPAWN | L::OP_PAIR | L::OP_SET_POS => 6,
        L::OP_LSPC_MODE | L::OP_AXIS | L::OP_SOUND | L::OP_SET_PROGRESS => 4,
        _ => panic!("unknown scroll command {op:#x}"),
    }
}

/// Commands that only read their parameters (the PC already points at the next
/// one).
fn simple_op(m: &mut impl Machine, op: u16, pc: u32) {
    match op {
        L::OP_BIND_PATH => {
            let cam = m.read_u32(pc + 2);
            let src = m.read_u32(pc + 0xE);
            m.write_u32(cam + L::C_COLLMAP_SRC, src);
            let x = m.read_u16(L::POS_X).wrapping_sub(m.read_u16(pc + 0x12));
            let y = m
                .read_u16(L::POS_Y)
                .wrapping_add(m.read_u16(L::SMOOTH_ACC))
                .wrapping_sub(m.read_u16(pc + 0x14));
            bind_path(m, cam, pc + 6, x, y);
        }
        L::OP_SET_FIELDS => {
            let cam = m.read_u32(pc + 2);
            let mode = m.read_u8(pc + 6);
            m.write_u8(cam + L::C_SCROLL_MODE, mode);
            for i in 0..2 {
                let v = m.read_u16(pc + 8 + 2 * i);
                m.write_u16(cam + L::C_SCALE[i as usize], v);
            }
        }
        L::OP_WARP => {
            m.write_u8(L::AXIS, L::AXIS_X_FORWARD);
            m.write_u16(L::PROGRESS, 0);
            set_position(m, pc);
            m.write_u16(L::DELTA_X, 0);
            m.write_u16(L::DELTA_Y, 0);
            publish_bases(m);
            reset_smoothing(m);
        }
        L::OP_SET_POS => {
            set_position(m, pc);
            publish_bases(m);
            m.write_u16(L::DELTA_X, 0);
            m.write_u16(L::DELTA_Y, 0);
            reset_smoothing(m);
        }
        L::OP_SET_TILE => {
            let cam = m.read_u32(pc + 2);
            let (attr, row) = (m.read_u8(pc + 6), m.read_u8(pc + 7));
            set_tile(m, cam, attr, u16::from(row));
        }
        L::OP_DETACH => {
            let cam = m.read_u32(pc + 2);
            m.write_u32(cam + L::C_PATH, 0);
            scene::hide_layer_sprites(m, cam);
            commit(m, cam);
        }
        L::OP_SHOW => {
            let cam = m.read_u32(pc + 2);
            show(m, cam);
        }
        L::OP_HIDE => {
            let cam = m.read_u32(pc + 2);
            scene::hide_layer_sprites(m, cam);
        }
        L::OP_PROBE_SHOW => {
            let cam = m.read_u32(pc + 2);
            layer::refresh_all(m, cam);
            show(m, cam);
        }
        L::OP_CLEAR_TILES => {
            let cam = m.read_u32(pc + 2);
            scene::clear_layer_tiles(m, cam);
            m.spend(op_tail(op));
            let coll = m.read_u32(cam + L::C_COLLMAP_SRC) != 0;
            m.spend(if coll { BN + BSR + BRA } else { BT });
            if coll {
                clear_collmap(m, cam);
            }
        }
        L::OP_LSPC_MODE => {
            let v = m.read_u8(pc + 2);
            m.write_u8(Y::LSPC_MODE_SHADOW, v);
        }
        L::OP_SPAWN => {
            // The original writes the routine in the first long of the new
            // block.
            let handler = m.read_u32(pc + 2);
            let parent = m.task_register();
            let t = super::tasks::spawn(m, handler, parent);
            m.write_u32(t, handler);
        }
        L::OP_LIMITS => {
            for (i, a) in [L::MIN_X, L::MIN_Y, L::MAX_X, L::MAX_Y, L::SLOPE].into_iter().enumerate() {
                let v = m.read_u16(pc + 2 + 2 * i as u32);
                m.write_u16(a, v);
            }
        }
        L::OP_PAIR => {
            for i in 0..2 {
                let v = m.read_u16(pc + 2 + 2 * i as u32);
                m.write_u16(L::PAIR[i], v);
            }
        }
        L::OP_TILE_TABLE => {
            let cam = m.read_u32(pc + 2);
            let table = m.read_u32(pc + 6);
            set_tile_table(m, cam, table);
        }
        L::OP_AXIS => {
            let v = m.read_u8(pc + 2);
            m.write_u8(L::AXIS, v);
            publish_bases(m);
        }
        L::OP_SOUND => {
            let code = m.read_u16(pc + 2);
            sound::play_always(m, code);
        }
        L::OP_SET_PROGRESS => {
            let v = m.read_u16(pc + 2);
            m.write_u16(L::PROGRESS, v);
            publish_bases(m);
        }
        _ => unreachable!(),
    }
}

/// Calls original code (or the script's) with the current registers adjusted by
/// `set`; returns the registers afterwards.
fn call(m: &mut impl Machine, routine: u32, set: impl FnOnce(&mut crate::mem::Regs)) -> crate::mem::Regs {
    let mut r = m.regs();
    set(&mut r);
    m.call_original(routine, &mut r);
    m.set_regs(r);
    r
}

/// Position (integer X, Y in `pc+2`, `pc+4`) of the main camera.
fn set_position(m: &mut impl Memory, pc: u32) {
    let x = u32::from(m.read_u16(pc + 2)) << 16;
    let y = u32::from(m.read_u16(pc + 4)) << 16;
    m.write_u32(L::POS_X, x);
    m.write_u32(L::POS_Y_SMOOTH, y);
    m.write_u32(L::POS_Y, y);
}

/// Progress is measured again from here.
fn publish_bases(m: &mut impl Memory) {
    for (to, from) in [(L::BASE_PROGRESS, L::PROGRESS), (L::BASE_X, L::POS_X), (L::BASE_Y, L::POS_Y)] {
        let v = m.read_u16(from);
        m.write_u16(to, v);
    }
}

/// Box enclosing the active players: returns ((x, y) of the second, (x, y) of
/// the first), as longs; if one lacks a value the other's is used (negative =
/// nobody). Original: `$0967C0`.
pub fn focus(m: &mut impl Memory) -> ((u32, u32), (u32, u32)) {
    m.spend(20 + JSR + 4 + 4 + 20 + JSR);
    let (mut x2, mut y2) = player_point(m, F::PLAYERS[0]);
    let (mut x0, mut y0) = player_point(m, F::PLAYERS[1]);
    let mut fill = |v: &mut u32, other: u32| {
        m.spend(4);
        if !branch(m, *v as i32 >= 0) {
            m.spend(4);
            *v = other;
        }
    };
    fill(&mut x0, x2);
    fill(&mut x2, x0);
    fill(&mut y0, y2);
    fill(&mut y2, y0);
    m.spend(RTS);
    ((x0, y0), (x2, y2))
}

/// Position of a player (longs; `0xFFFFFFFF` if not playing or if their Y does
/// not count). Original: `$05E2D8`.
pub fn player_point(m: &mut impl Memory, t: u32) -> (u32, u32) {
    m.spend(4 + 4);
    let state = m.read_u32(t);
    for inactive in F::INACTIVE {
        m.spend(16);
        if branch(m, state == inactive) {
            m.spend(RTS);
            return (u32::MAX, u32::MAX);
        }
    }
    // Mission 3 has its own copy of the same code, without the final `bra`.
    m.spend(20);
    let mission3 = m.read_u8(SC::MISSION_KEY) == 3;
    branch(m, mission3);
    m.spend(4 + 12 + 16);
    let x = u32::from(m.read_u16(t + F::X));
    let has_y = m.read_u8(t + F::FLAGS) & F::HAS_Y != 0;
    let y = if !branch(m, !has_y) {
        m.spend(4 + 12 + if mission3 { 0 } else { BRA });
        u32::from(m.read_u16(t + F::Y))
    } else {
        u32::MAX
    };
    m.spend(RTS);
    (x, y)
}

/// The camera follows the players' box (`a` = d0/d1, `b` = d2/d3, as left by
/// [`focus`]) and runs the scroll script's frame. Original:
/// `Geom_Proj_Clamp_0436DE`.
pub fn follow(m: &mut impl Machine, a: (u32, u32), b: (u32, u32)) {
    let off = m.read_u8(L::EDGE_OFF) != 0;
    m.spend(16);
    // The three reasons for not following anyone, in order.
    let still = branch(m, off)
        || {
            m.spend(4);
            branch(m, (a.0 as i32) < 0)
        }
        || {
            m.spend(4);
            !branch(m, (a.1 as i32) >= 0)
        };
    let vel = if still {
        m.spend(4 + 4 + BRA);
        (0, 0)
    } else {
        m.spend(5 * 4);
        let mut order = |p: u16, q: u16| {
            m.spend(4);
            if branch(m, q >= p) {
                (p, q)
            } else {
                m.spend(6);
                (q, p)
            }
        };
        let (x0, x1) = order(a.0 as u16, b.0 as u16);
        // Upward screen Y.
        let (y0, y1) = order(F::SCREEN_H.wrapping_sub(a.1 as u16), F::SCREEN_H.wrapping_sub(b.1 as u16));
        m.spend(16 + 4 + 4 + BSR + 6 + 4 + 16 + 16 + 4 + 4 + BSR + 6 + BRA);
        let center_x = m.read_u16(L::PAIR[0]);
        let vx = follow_axis(m, x0, x1, center_x, F::WINDOW_X);
        let center_y = m.read_u16(L::PAIR[1]).wrapping_sub(m.read_u16(L::SMOOTH_ACC));
        let vy = follow_axis(m, y0, y1, center_y, F::WINDOW_Y);
        (vx, vy)
    };
    frame(m, vel);
}

/// Speed (16.16) of an axis: if the centre of box `lo..hi` is more than one
/// pixel from `center`, 1.5 times the deviation without either end leaving
/// `window`, in 1/16 and capped. Original: `$04374C`.
fn follow_axis(m: &mut impl Memory, lo: u16, hi: u16, center: u16, window: (u16, u16)) -> u32 {
    let fx = |v: u16| (u32::from(v) << 16) as i32;
    let (lo, hi, center) = (fx(lo), fx(hi), fx(center));
    let d = (lo.wrapping_add(hi) >> 1).wrapping_sub(center).wrapping_add(0x1_0000);
    m.spend(10 * 4 + 4 + 4 + 8 + 4 + 8 + 8);
    if branch(m, (d as u32) < 0x2_0000) {
        m.spend(4 + RTS);
        return 0;
    }
    let d = d.wrapping_sub(0x1_0000);
    let room_lo = lo.wrapping_sub(fx(window.0));
    let room_hi = hi.wrapping_sub(fx(window.1));
    let mut v = d.wrapping_add(d >> 1);
    m.spend(8 + 4 + 4 + 14 + 8 + 12);
    if !branch(m, v < 0) {
        m.spend(4);
        if !branch(m, room_lo >= 0) {
            m.spend(4 + BRA);
            v = 0;
        } else {
            m.spend(4);
            if !branch(m, v <= room_lo) {
                m.spend(4);
                v = room_lo;
            }
        }
        m.spend(BRA);
    } else {
        m.spend(4);
        if !branch(m, room_hi <= 0) {
            m.spend(4 + BRA);
            v = 0;
        } else {
            m.spend(4);
            if !branch(m, v >= room_hi) {
                m.spend(4);
                v = room_hi;
            }
        }
    }
    let v = v >> 4;
    let over = |c: bool| if c { BN + 4 } else { BT };
    m.spend(14 + 4 + 4 + over(v > F::SPEED_LIMIT) + 4 + 4 + over(v < -F::SPEED_LIMIT) + 4 + RTS);
    v.clamp(-F::SPEED_LIMIT, F::SPEED_LIMIT) as u32
}

/// Closes the frame: moves the main camera, measures the progress, smooths Y
/// and drags the layers.
fn end_frame(m: &mut impl Machine, vel: (u32, u32)) {
    // $043BC6–$043CDE, without the parts that depend on slope, axis and
    // progress.
    m.spend(12 + 20 + 16 + 16 + BSR + 16 + 20 + 12 + 20 + 16 + 16 + 16);
    m.spend(BSR + 16 + 20 + 16 + 16 + 16 + BSR + 20 + 20 + 20 + 16 + 16 + JSR + BRA);
    let (pos, min_x, max_x) = (m.read_u32(L::POS_X), m.read_u16(L::MIN_X), m.read_u16(L::MAX_X));
    let (dx, x) = clamp_step(m, vel.0, pos, min_x, max_x);
    m.write_u16(L::DELTA_X, dx);
    m.write_u32(L::POS_X, x);

    let (mut vy, mut min_y, mut max_y) = (vel.1, m.read_u16(L::MIN_Y), m.read_u16(L::MAX_Y));
    let slope = read_i16(m, L::SLOPE);
    if !branch(m, slope == 0) {
        m.spend(if slope > 0 { BN + 16 + 4 + BRA } else { BT + 16 });
        m.spend(4 + 4 + 16 + 16 + 70 + 22 + 4 + 4);
        // Diagonal stretch: Y follows X and the window shifts.
        let dx = m.read_u16(L::DELTA_X);
        let dy = if slope > 0 { dx.wrapping_neg() } else { dx };
        vy = u32::from(dy) << 16;
        let left = m.read_u16(L::MAX_X).wrapping_sub(m.read_u16(L::POS_X)) as i16;
        let adj = ((i32::from(left) * i32::from(slope)) >> 8) as u16;
        min_y = min_y.wrapping_add(adj);
        max_y = max_y.wrapping_add(adj);
    }
    let pos = m.read_u32(L::POS_Y);
    let (dy, y) = clamp_step(m, vy, pos, min_y, max_y);
    m.write_u16(L::DELTA_Y, dy);
    m.write_u32(L::POS_Y, y);

    let x = m.read_u16(L::POS_X);
    let y = m.read_u16(L::POS_Y);
    let axis = m.read_u8(L::AXIS);
    // `cmpi.b ; bne` for each axis, and its subtraction.
    const SUB: u32 = 16 + 16;
    m.spend(match axis {
        L::AXIS_Y_FORWARD => 8 + BN + SUB + BRA,
        L::AXIS_Y_BACK => 8 + BT + 8 + BN + SUB + BRA,
        L::AXIS_X_BACK => 2 * (8 + BT) + 8 + BN + SUB + BRA,
        _ => 3 * (8 + BT) + SUB,
    });
    let advance = match axis {
        L::AXIS_Y_FORWARD => y.wrapping_sub(m.read_u16(L::BASE_Y)),
        L::AXIS_Y_BACK => m.read_u16(L::BASE_Y).wrapping_sub(y),
        L::AXIS_X_BACK => m.read_u16(L::BASE_X).wrapping_sub(x),
        _ => x.wrapping_sub(m.read_u16(L::BASE_X)),
    };
    let progress = advance.wrapping_add(m.read_u16(L::BASE_PROGRESS));
    let best = m.read_u16(L::PROGRESS);
    if !branch(m, progress <= best) {
        m.spend(16);
        m.write_u16(L::PROGRESS, progress);
    }

    smoothing_step(m);
    let smooth = m.read_u32(L::SMOOTH_ACC).wrapping_add(m.read_u32(L::POS_Y));
    m.write_u32(L::POS_Y_SMOOTH, smooth);
    let dy = m.read_u16(L::DELTA_Y).wrapping_add(m.read_u16(L::SMOOTH_DELTA));
    m.write_u16(L::DELTA_Y, dy);
    mission_mark_frame(m);
    apply_all(m);
}

/// A capped scroll step: advances `pos` (16.16) by `vel` without passing
/// `min`/`max` (integers; `max` includes its last subpixel). Returns the
/// integer displacement and the new position. Original:
/// `Scroll_ClampToRange_043E3A`.
pub fn clamp_step(m: &mut impl Memory, vel: u32, pos: u32, min: u16, max: u16) -> (u16, u32) {
    let stuck = saturated(vel, pos, min, max);
    m.spend(5 * 4);
    if !branch(m, vel == 0) {
        m.spend(if (vel as i32) < 0 { BT } else { BN } + 4);
        branch(m, stuck);
    }
    if stuck {
        m.spend(4 + RTS);
        return (0, pos);
    }
    let forward = (vel as i32) > 0;
    let limit = if forward { (u32::from(max) << 16) | 0xFFFF } else { u32::from(min) << 16 };
    m.spend(if forward { 4 + BRA } else { 0 } + 4 + 8);
    let mut new = pos.wrapping_add(vel);
    if !branch(m, limit == u32::MAX) {
        m.spend(5 * 4);
        if !branch(m, ((limit.wrapping_sub(new) ^ limit.wrapping_sub(pos)) as i32) >= 0) {
            m.spend(4);
            new = limit;
        }
    }
    m.spend(5 * 4 + RTS);
    (((new >> 16) as u16).wrapping_sub((pos >> 16) as u16), new)
}

/// Nothing to move? (speed 0, or already at the limit it is heading to).
pub fn saturated(vel: u32, pos: u32, min: u16, max: u16) -> bool {
    match (vel as i32).signum() {
        0 => true,
        1 => ((u32::from(max) << 16) | 0xFFFF) < pos,
        _ => (u32::from(min) << 16) >= pos,
    }
}

/// Vertical smoothing to zero. Original: `Camera_ResetSmoothing_0434EA`.
pub fn reset_smoothing(m: &mut impl Memory) {
    m.spend(20 + 20 + RTS);
    m.write_u32(L::SMOOTH_ACC, 0);
    m.write_u32(L::SMOOTH_VEL, 0);
}

/// One step of the vertical smoothing (damped spring with a cap). Returns the
/// integer step (also in `SMOOTH_DELTA`). Original:
/// `Camera_SmoothingIntegrate_0434F8`.
pub fn smoothing_step(m: &mut impl Memory) -> u16 {
    let acc = m.read_u32(L::SMOOTH_ACC) as i32;
    let vel = m.read_u32(L::SMOOTH_VEL) as i32;
    m.spend(20 + 4 + 20 + 4 + 8);
    // `asr` if the speed is high in either direction.
    let fast = branch(m, vel >= L::SMOOTH_DAMP) || {
        m.spend(8);
        !branch(m, vel > -L::SMOOTH_DAMP)
    };
    let damp = if fast {
        m.spend(12);
        vel >> 3
    } else {
        vel
    };
    let vel = vel.wrapping_sub(damp.wrapping_add(acc));
    m.write_u32(L::SMOOTH_VEL, vel as u32);
    let new = vel.wrapping_add(acc);
    m.spend(4 + 4 + 20 + 4 + 8);
    m.spend(if new > L::SMOOTH_LIMIT {
        BN + 4 + BRA
    } else if new > -L::SMOOTH_LIMIT {
        BT + 8 + BT
    } else {
        BT + 8 + BN + 4
    });
    m.spend(20 + 4 * 4 + 16 + RTS);
    let new = new.clamp(-L::SMOOTH_LIMIT, L::SMOOTH_LIMIT);
    m.write_u32(L::SMOOTH_ACC, new as u32);
    let d = ((new >> 16) as u16).wrapping_sub((acc >> 16) as u16);
    m.write_u16(L::SMOOTH_DELTA, d);
    d
}

/// Has the scroll reached the edge it is heading to? (also yes if the test is
/// disabled). Original: `SceneScript_EdgeArrivalTest_043CE2`.
pub fn edge_reached(m: &mut impl Memory) -> bool {
    // Both endings set or clear the carry.
    const END: u32 = 20 + RTS;
    let off = m.read_u8(L::EDGE_OFF) != 0;
    m.spend(16);
    if branch(m, off) {
        m.spend(END);
        return true;
    }
    let disabled = m.read_u8(L::EDGE_ENABLE) == 0;
    m.spend(16);
    if branch(m, disabled) {
        m.spend(END);
        return true;
    }
    let (pos, limit, test) = match m.read_u8(L::AXIS) {
        L::AXIS_Y_FORWARD => (L::POS_Y, L::MAX_Y, 8 + BN),
        L::AXIS_Y_BACK => (L::POS_Y, L::MIN_Y, 8 + BT + 8 + BN),
        L::AXIS_X_BACK => (L::POS_X, L::MIN_X, 2 * (8 + BT) + 8 + BN),
        _ => (L::POS_X, L::MAX_X, 3 * (8 + BT)),
    };
    let reached = m.read_u16(pos) == m.read_u16(limit);
    // The last axis falls straight into the "no" ending; the others jump.
    let to_no = if (pos, limit) == (L::POS_X, L::MAX_X) { 0 } else { BRA };
    m.spend(16 + test + 16 + 16 + if reached { BT } else { BN + to_no } + END);
    reached
}

/// Drags the four layer cameras. Original: `CameraApplyAll4_043D86`.
pub fn apply_all(m: &mut impl Machine) {
    // The fourth is not called: it falls into `$043DAA`.
    for (k, cam) in SC::CAMERAS.into_iter().enumerate() {
        m.spend(20 + if k < 3 { BSR } else { 0 });
        apply(m, cam);
    }
}

/// Moves a layer by the frame's displacement and its scale (8.8), tells its
/// route and prepares the repainting. Original: `$043DAA`.
pub fn apply(m: &mut impl Machine, cam: u32) {
    if m.read_u32(cam + L::C_PATH) == 0 {
        m.spend(16 + BT + RTS);
        return;
    }
    m.spend(16 + BN + 16 + 16 + 78 + 22 + 78 + 22 + JSR);
    let dx = i32::from(read_i16(m, L::DELTA_X)) * i32::from(read_i16(m, cam + L::C_SCALE[0]));
    let dy = i32::from(read_i16(m, L::DELTA_Y)) * i32::from(read_i16(m, cam + L::C_SCALE[1]));
    let (dx, dy) = move_layer(m, cam, (dx << 8) as u32, (dy << 8) as u32);
    let _ = (dx, dy);
    // Layer mode: bit 0 = paints the incoming columns, bit 1 = the rows.
    let mode = m.read_u8(cam + L::C_SCROLL_MODE);
    m.spend(16);
    if !branch(m, mode & 1 == 0) {
        m.spend(BSR);
        layer::scroll_x_all(m, cam);
    }
    m.spend(16);
    if !branch(m, mode & 2 == 0) {
        m.spend(BSR);
        layer::scroll_y_all(m, cam);
    }
    m.spend(JSR);
    commit(m, cam);
    m.spend(RTS);
}

/// Adds (dx, dy) (16.16) to the layer's position and stores the integer
/// displacement. Original: `$051B80`.
pub fn move_layer(m: &mut impl Memory, cam: u32, dx: u32, dy: u32) -> (u16, u16) {
    m.spend(16 + 4 + 16 + 4 + 4 + 4 + 8 + 16 + 4 + 16 + 4 + 4 + 4 + 12 + RTS);
    let mut out = [0u16; 2];
    for (i, d) in [dx, dy].into_iter().enumerate() {
        let old = m.read_u32(cam + L::C_POS[i]);
        let new = old.wrapping_add(d);
        m.write_u32(cam + L::C_POS[i], new);
        out[i] = ((new >> 16) as u16).wrapping_sub((old >> 16) as u16);
        m.write_u16(cam + L::C_DELTA[i], out[i]);
    }
    (out[0], out[1])
}

/// Filler tile of the layer (row and attributes). Original: `$051B1C`.
pub fn set_tile(m: &mut impl Memory, cam: u32, attr: u8, row: u16) {
    m.spend(8 + 12 + 12 + 4 + 8 + 12 + 16 + RTS);
    m.write_u8(cam + L::C_TILE_ATTR, attr & 0x3F);
    let r = row.wrapping_add(m.read_u16(cam + L::C_TILE_BASE[1])).wrapping_neg() & 0x1F;
    m.write_u8(cam + L::C_TILE_ROW, r as u8);
    m.write_u32(cam + L::C_TILE_TABLE, 0);
}

/// Tile table of the layer. Original: `$051B38`.
pub fn set_tile_table(m: &mut impl Memory, cam: u32, table: u32) {
    m.spend(16 + RTS);
    m.write_u32(cam + L::C_TILE_TABLE, table);
}

/// Ties the layer to a route: recomputes the tile base so that the position
/// becomes (x, y) without moving on screen. Original: `$051B3E`.
pub fn bind_path(m: &mut impl Memory, cam: u32, path: u32, x: u16, y: u16) {
    m.spend(16 + 2 * (12 + 4 + 14 + 12 + 8 + 12) + 4 * 12 + 4 + 4 + BRA);
    m.write_u32(cam + L::C_PATH, path);
    for (i, v) in [x, y].into_iter().enumerate() {
        let off = m.read_u16(cam + L::C_POS[i]).wrapping_sub(v) >> 4;
        let base = off.wrapping_add(m.read_u16(cam + L::C_TILE_BASE[i])) & 0x1F;
        m.write_u16(cam + L::C_TILE_BASE[i], base);
    }
    m.write_u16(cam + L::C_POS[0], x);
    m.write_u16(cam + L::C_POS[1], y);
    for a in L::C_ORIGIN_CELL {
        m.write_u16(cam + a, 0);
    }
    set_tile(m, cam, 0x20, 0);
}

/// The layer is repainted. Original: `$051ECE`.
pub fn show(m: &mut impl Memory, cam: u32) {
    m.spend(16 + RTS);
    let f = m.read_u8(cam + L::C_FLAGS);
    m.write_u8(cam + L::C_FLAGS, f | L::C_VISIBLE);
}

/// If the layer is visible, works out the columns to repaint and their screen
/// position, and leaves the repainting for the vblank. Original:
/// `TransformCommit_MMIO_051F30`.
pub fn commit(m: &mut impl Memory, cam: u32) {
    if m.read_u8(cam + L::C_FLAGS) & L::C_VISIBLE == 0 {
        m.spend(16 + BN + RTS);
        return;
    }
    // Columns and X, Y, and adding it to the vblank queue.
    m.spend(16 + BT + 12 + 12 + 14 + 4 + 4 + 14 + 4 + 8 + 12 + 8 + 8 + 12 + 4 + 20 + 12);
    m.spend(12 + 12 + 14 + 4 + 20 + 12 + 20 + 4 + 16 + JSR + 4 + 20 + RTS);
    let x = m.read_u16(cam + L::C_POS[0]).wrapping_add(m.read_u16(cam + L::C_TILE_BASE[0]) << 4);
    let first = (x >> 4).wrapping_sub(1) & (L::COLUMNS - 1);
    m.write_u16(cam + L::C_COL_FIRST, first);
    m.write_u16(cam + L::C_COL_END, (first + L::VISIBLE_COLUMNS) & (L::COLUMNS - 1));
    m.write_u16(cam + L::C_SCREEN_X, x.wrapping_neg() << 7);
    let y = m.read_u16(cam + L::C_POS[1]).wrapping_add(m.read_u16(cam + L::C_TILE_BASE[1]) << 4);
    m.write_u16(cam + L::C_SCREEN_Y, y << 7);
    irq::defer(m, L::COLUMN_WRITE, cam);
}

/// In the vblank: hides the column before the first, places the visible ones
/// (SCB3: Y, tile row and attributes; SCB4: X) and hides the one after the
/// last. Original: `$051F94` (context `cam` in a6).
pub fn write_columns(m: &mut impl Memory, cam: u32) {
    let base = S::SCB3_FIRST.wrapping_add(m.read_u16(cam + L::C_SPRITE_BASE));
    let screen_y = m.read_u16(cam + L::C_SCREEN_Y);
    let end = m.read_u16(cam + L::C_COL_END);
    let mut col = m.read_u16(cam + L::C_COL_FIRST);
    m.spend(4 + 3 * 12 + 4 + 4);
    vram_addr(m, base.wrapping_add(col));
    m.write_u16(hw::VRAM_RW, 0);
    col = (col + 1) & (L::COLUMNS - 1);
    let mut x = (col << 11).wrapping_add(m.read_u16(cam + L::C_SCREEN_X));
    m.spend(16 + 4 + 8 + 4 + 4 + 28 + 12);
    while col != end {
        let row = u16::from(m.read_u8(cam + L::C_COL_ROW + u32::from(col))) << 11;
        let attr = u16::from(m.read_u8(cam + L::C_COL_ATTR + u32::from(col)));
        let scb3 = row.wrapping_add(screen_y) | attr;
        let a = base.wrapping_add(col);
        m.spend(12 + 8 + 4 + 4);
        vram_addr(m, a);
        m.spend(14 + 28 + 4 + 14);
        m.write_u16(hw::VRAM_RW, scb3);
        m.spend(16 + 8);
        vram_addr(m, a.wrapping_add(0x200));
        m.spend(4 + 8);
        m.write_u16(hw::VRAM_RW, x);
        m.spend(16 + 8 + 10);
        x = x.wrapping_add(0x800);
        col = (col + 1) & (L::COLUMNS - 1);
    }
    m.spend(12 + 10 + 4 + 4);
    vram_addr(m, base.wrapping_add(col));
    m.write_u16(hw::VRAM_RW, 0);
    m.spend(16 + RTS);
}

/// RAM copy of the address and `VRAM_ADDR` (16 cycles each).
fn vram_addr(m: &mut impl Memory, addr: u16) {
    m.write_u16(Y::VRAM_ADDR_SHADOW, addr);
    m.spend(16);
    m.write_u16(hw::VRAM_ADDR, addr);
    m.spend(16);
}

/// Collision map of the layer (4 KB) to 0. Original:
/// `Buffer_ClearBlock1024L_043EDA`.
pub fn clear_collmap(m: &mut impl Memory, cam: u32) {
    m.spend(16 + 4 + 0x400 * 12 + dbra(0x400) + RTS);
    for i in 0..SC::COLLMAP_LEN / 4 {
        m.write_u32(cam + L::C_COLLMAP + 4 * i, 0);
    }
}

/// Clears the collision camera's collision map and sets its position to 0.
/// Original: `Coord_ResetAndClearBuf_044036`.
pub fn reset_coll_camera(m: &mut impl Memory) {
    let c = L::COLL_CAMERA;
    m.spend(74);
    clear_collmap(m, c);
    m.write_u16(c, 0);
    m.write_u16(c + 2, 0);
}

/// Cell row → local Y (inverted axis). Original: `CollMap_RowToLocalY_043EEC`.
pub fn row_to_local_y(m: &mut impl Memory, row: u16) -> u16 {
    m.spend(82);
    let c = L::COLL_CAMERA;
    (row.wrapping_add(m.read_u16(c + L::C_TILE_BASE[1])) << 4)
        .wrapping_sub(m.read_u16(c + L::COLL_ORIGIN[1]))
        .wrapping_neg()
}

/// Result of [`test_point`]: whether the cell is solid and the remainder within
/// the 8×8 cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellHit {
    pub solid: bool,
    pub frac: (u16, u16),
    pub cell: u8,
}

/// Does point (x, y) (Y upwards) fall in a solid cell of the collision map? The
/// 8×8 cells go in pairs of columns of 64 rows. Original:
/// `CollMap_TestPoint_043F02`.
pub fn test_point(m: &mut impl Memory, x: u16, y: u16) -> CellHit {
    let c = L::COLL_CAMERA;
    let x = x
        .wrapping_add(m.read_u16(c + L::COLL_ORIGIN[0]))
        .wrapping_add(m.read_u16(c + L::C_TILE_BASE[0]) << 4);
    let y = m
        .read_u16(c + L::COLL_ORIGIN[1])
        .wrapping_sub(y)
        .wrapping_add(m.read_u16(c + L::C_TILE_BASE[1]) << 4);
    let idx = ((x & 0x1F0) << 3) + ((y & 0x1F8) >> 2) + ((x >> 3) & 1);
    let cell = m.read_u8(c + L::C_COLLMAP + u32::from(idx));
    m.spend(232 + if cell != 0 { BT } else { BN } + 20 + RTS);
    m.note_d0_d1(Some((idx & 0xFF00 | u16::from(cell), 0xFFFF)), Some(((y & 0x1F8) >> 2, 0xFFFF)));
    CellHit { solid: cell != 0, frac: (x & 7, y & 7), cell }
}

/// Writes `v` to the collision map cell under point (x, y) (Y upwards): the
/// same one [`test_point`] looks at. Original: `$043F5E`.
pub fn set_cell(m: &mut impl Memory, x: u16, y: u16, v: u8) {
    m.spend(248);
    let c = L::COLL_CAMERA;
    let x = x
        .wrapping_add(m.read_u16(c + L::COLL_ORIGIN[0]))
        .wrapping_add(m.read_u16(c + L::C_TILE_BASE[0]) << 4);
    let y = m
        .read_u16(c + L::COLL_ORIGIN[1])
        .wrapping_sub(y)
        .wrapping_add(m.read_u16(c + L::C_TILE_BASE[1]) << 4);
    let idx = ((x & 0x1F0) << 3) + ((y & 0x1F8) >> 2) + ((x >> 3) & 1);
    m.write_u8(c + L::C_COLLMAP + u32::from(idx), v);
}

/// Stamps on the collision map entity `t`'s cell block `list`: header {dx, dy,
/// columns, rows} and one byte per cell, by columns from top to bottom. Columns
/// outside the extended visible area use up no bytes. Original:
/// `Sprite_MultiBlitClippedX` (`$043FAC`).
pub fn blit_cells(m: &mut impl Memory, t: u32, list: u32) {
    let mut x = m.read_u16(t + L::ENTITY_POS[0]).wrapping_add(m.read_u16(list));
    let y = m.read_u16(t + L::ENTITY_POS[1]).wrapping_add(m.read_u16(list + 2));
    let mut cols = m.read_u16(list + 4);
    let rows = m.read_u16(list + 6);
    let mut p = list + 8;
    // Both mirror checks jump to the next instruction.
    let flip = if m.read_u8(t + 0x3A) & 1 == 0 { BT } else { BN };
    m.spend(48 + flip + 48);
    loop {
        let (mut yy, mut n) = (y, rows);
        m.spend(20);
        loop {
            let xs = x as i16;
            m.spend(8);
            if !branch(m, xs < L::CELL_CLIP.0) {
                m.spend(8);
                if !branch(m, xs > L::CELL_CLIP.1) {
                    let v = m.read_u8(p);
                    p += 1;
                    m.spend(64);
                    set_cell(m, x, yy, v);
                }
            }
            yy = yy.wrapping_sub(8);
            n = n.wrapping_sub(1);
            m.spend(8);
            if !branch(m, n != 0) {
                break;
            }
        }
        x = x.wrapping_add(8);
        cols = cols.wrapping_sub(1);
        m.spend(40 + flip + 4);
        if !branch(m, cols != 0) {
            break;
        }
    }
    m.spend(RTS);
}

/// Debug marker of the current mission: moves to the next one when the progress
/// reaches it and returns its screen position and data. Original: `$04CAC4`.
pub fn mission_mark(m: &mut impl Memory) -> Mark {
    let mut p = m.read_u32(SC::MISSION_PTR);
    m.spend(20 + 6);
    if (p as i32) < 0 {
        m.spend(BN + 4 * 4 + 3 * 4 + BRA + RTS);
        return Mark { pos: (0x50, 0x1F8), d2: 0, d3: 0x10, bytes: [0; 3] };
    }
    m.spend(BT + 16 + 12);
    let passed = m.read_u16(L::PROGRESS) >= m.read_u16(p + L::MARK_PROGRESS);
    if !branch(m, !passed) {
        m.spend(8 + 20);
        p += L::MARK_SIZE;
        m.write_u32(SC::MISSION_PTR, p);
    }
    let rel = L::MARK_REL.map(|a| m.read_u8(p + a) != 0);
    m.spend(2 * (12 + 12) + 4 + 8 + 5 * 12 + RTS);
    for r in rel {
        m.spend(if r { BN + 16 } else { BT });
    }
    let mut x = m.read_u16(p + L::MARK_POS[0]);
    if rel[0] {
        x = x.wrapping_sub(m.read_u16(L::POS_X));
    }
    let mut y = m.read_u16(p + L::MARK_POS[1]);
    if rel[1] {
        y = y.wrapping_sub(m.read_u16(L::POS_Y_SMOOTH));
    }
    Mark {
        pos: (x, y.wrapping_neg().wrapping_add(L::MARK_Y_BASE)),
        d2: m.read_u16(p + 8),
        d3: m.read_u16(p + 0xA),
        bytes: [m.read_u8(p + 0xC), m.read_u8(p + 0xD), m.read_u8(p + 0xE)],
    }
}

/// What [`mission_mark`] returns (the original's registers d0–d6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub pos: (u16, u16),
    pub d2: u16,
    pub d3: u16,
    pub bytes: [u8; 3],
}

/// Mission marker of the frame; with debugging on, draws it. Original:
/// `$04CB88`.
pub fn mission_mark_frame(m: &mut impl Machine) {
    let mark = mission_mark(m);
    let draw = m.read_u8(L::DEBUG) & L::DEBUG_MARK != 0;
    m.spend(JSR + 20 + if draw { BN + 7 * 4 + 20 + JSR } else { BT } + RTS);
    if !draw {
        return;
    }
    let req = sprite::Request {
        pos: (u32::from(mark.pos.0) << 16) | u32::from(mark.pos.1),
        key: L::MARK_KEY,
        palette: 0,
        shrink_v: 0xFF,
        shrink_h: 0xFF,
        flip: 0,
        gfx: L::MARK_GFX,
    };
    let task = m.task_register();
    sprite::dispatch(m, task, req, true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::{TestMachine, TestRam};

    #[test]
    fn clamp_step_stops_at_limits() {
        let mut m = TestRam::default();
        // Advances freely.
        assert_eq!(clamp_step(&mut m, 0x1_8000, 0x10_0000, 0, 0x20), (1, 0x11_8000));
        // Crosses the maximum: stays at its last subpixel.
        assert_eq!(clamp_step(&mut m, 0x5_0000, 0x1E_0000, 0, 0x20), (2, 0x20_FFFF));
        // Already at the minimum and going back: nothing.
        assert_eq!(clamp_step(&mut m, 0xFFFF_0000, 0x10_0000, 0x10, 0x20), (0, 0x10_0000));
        assert_eq!(clamp_step(&mut m, 0, 0x10_0000, 0, 0x20), (0, 0x10_0000));
        // Goes back and crosses the minimum.
        assert_eq!(clamp_step(&mut m, 0xFFFC_0000, 0x12_0000, 0x10, 0x20), (0xFFFE, 0x10_0000));
    }

    #[test]
    fn smoothing_spring_is_clamped() {
        let mut m = TestRam::default();
        m.write_u32(L::SMOOTH_ACC, 0);
        m.write_u32(L::SMOOTH_VEL, 0x10_0000);
        smoothing_step(&mut m);
        assert_eq!(m.read_u32(L::SMOOTH_ACC) as i32, L::SMOOTH_LIMIT);
        assert_eq!(m.read_u16(L::SMOOTH_DELTA), 8);
    }

    #[test]
    fn script_runs_until_end_of_frame() {
        let mut m = TestMachine::default();
        let pc = 0x10_2000;
        // $0F limits, $16 progress = 5, $02 end.
        let words = [0x0F, 0, 0, 0x100, 0x100, 0, 0x16, 5, 0x02];
        for (i, w) in words.iter().enumerate() {
            m.write_u16(pc + 2 * i as u32, *w);
        }
        m.write_u32(L::PC, pc);
        frame(&mut m, (0x2_0000, 0));
        assert_eq!(m.read_u32(L::PC), pc + 16);
        assert_eq!(m.read_u16(L::MAX_X), 0x100);
        assert_eq!(m.read_u16(L::DELTA_X), 2);
        assert_eq!(m.read_u16(L::POS_X), 2);
        // X axis backwards (0): the progress does not grow.
        assert_eq!(m.read_u16(L::PROGRESS), 5);
        assert_eq!(&m.calls[..4], &L::TICKS);
    }

    #[test]
    fn collision_point_index() {
        let mut m = TestRam::default();
        let c = L::COLL_CAMERA;
        m.write_u16(c + L::COLL_ORIGIN[1], 0x100);
        m.write_u8(c + L::C_COLLMAP + 0x80 + 4 + 1, 1);
        let hit = test_point(&mut m, 0x18, 0xF0);
        assert!(hit.solid);
        assert_eq!(hit.frac, (0, 0));
        assert!(!test_point(&mut m, 0x10, 0xF0).solid);
    }
}

/// Fixed task `$1008A0`: clears every frame the camera X limit published by
/// whoever locks it (bosses). Original: `Task_Clear106F42_05ea96`.
pub fn clear_lock_x_start(m: &mut impl crate::mem::Machine) -> crate::mem::Flow {
    let t = m.task_register();
    m.write_u32(t + crate::layout::task::HANDLER, L::CLEAR_LOCK_X_RUN);
    m.spend(28);
    clear_lock_x(m)
}

/// Original: `$05EA9C`.
pub fn clear_lock_x(m: &mut impl crate::mem::Machine) -> crate::mem::Flow {
    m.write_u16(L::CAMERA_LOCK_X, 0);
    m.spend(16 + RTS);
    crate::mem::Flow::Return
}

/// Starts (`on`) or stops the fixed task that clears the camera X limit.
/// Original: `$05EA6E` (only if `a5` is valid) / `$05EA86`.
pub fn set_lock_x_clearer(m: &mut impl Memory, on: bool) {
    let h = if on { L::CLEAR_LOCK_X } else { crate::layout::routine::IDLE };
    m.spend(if on { 6 + BN + 32 + RTS } else { 48 });
    m.write_u32(L::LOCK_X_TASK, h);
}
