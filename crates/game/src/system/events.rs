//! Mission events: each scene has a list of commands in ROM (spawns, pauses,
//! waits, random branches...) that run as the scroll advances
//! (`CAMERA_PROGRESS`).
//!
//! The list cursor is a ROM address; [`exec`] runs the command there and
//! [`skip`] skips it. Both return where the list goes on; `None` = the end
//! command (`OP_END`), which removes the task running it.
//! Original: `MissionDriver_Init_0442E6` … `Spawn_FromStream_0448A6`
//! (`asm/mission/event_vm_04422a.s`).

use super::{rng, tasks};
use crate::cycles::{branch, dbra, BRA, BRANCH_TAKEN as BT, BSR, JMP_ABS, JSR, RTS};
use crate::layout::{events as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Starts the events of the current scene (without a scene it stops with its
/// children). Creates the two support tasks and goes to the loop. Original:
/// `MissionDriver_Init_0442E6`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let scene = m.read_u8(L::SCENE);
    m.spend(4 + 16);
    if !branch(m, scene & 0x80 == 0) {
        m.spend(JSR);
        tasks::kill_children(m, t);
        m.write_u32(t + T::HANDLER, L::IDLE);
        m.spend(20 + 12 + RTS);
        return Flow::Return;
    }
    let mut list = m.read_u32(L::STREAMS + u32::from(scene) * 4);
    m.spend(4 + 4 + 16 + 18 + 8);
    if !branch(m, list != L::ARCADE_STREAM.0) {
        let slots = m.read_u8(L::BIOS_SLOTS);
        m.spend(16);
        if !branch(m, slots == 0) {
            list = L::ARCADE_STREAM.1;
            m.spend(4);
        }
    }
    m.write_u32(t + L::CURSOR, list);
    m.write_u8(L::HELPER_FLAG, 0);
    m.spend(16 + 14 + 20 + JSR + HELPER_CLEAR);
    for h in L::HELPERS {
        m.spend(20 + JSR);
        tasks::spawn(m, h, L::HELPER_PARENT);
    }
    m.write_u8(t + L::PAUSED, 0);
    m.write_u16(t + L::WAIT, 0);
    m.write_u16(t + L::THRESHOLD, 0);
    m.write_u32(t + T::HANDLER, L::RUN);
    m.spend(12 + 12 + 12 + 12 + 16 + 12);
    run(m)
}

/// Loop of every frame: not paused, runs the commands whose threshold the
/// scroll has passed; paused, counts the wait frames of the current command and
/// runs it at the end. Original: `MissionDriver_Loop_044368`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let mut p = m.read_u32(t + L::CURSOR);
    m.spend(16);
    let done = |m: &mut _| {
        Memory::spend(m, RTS);
        Flow::Return
    };
    loop {
        let paused = m.read_u8(t + L::PAUSED) != 0;
        m.spend(16);
        if !branch(m, paused) {
            let at = m.read_u16(p + L::OP_PARAM);
            m.spend(12 + 8);
            m.note_d0_d1(Some((at, 0xFFFF)), None);
            if branch(m, at == L::NO_THRESHOLD) {
                return done(m);
            }
            m.write_u16(t + L::THRESHOLD, at);
            let progress = m.read_u16(L::CAMERA_PROGRESS);
            m.spend(12 + 16);
            if !branch(m, at <= progress) {
                return done(m);
            }
        } else {
            let wait = m.read_u16(t + L::WAIT);
            m.spend(12);
            let left = if branch(m, wait == 0) {
                m.spend(12);
                m.read_u16(p + L::OP_PARAM)
            } else {
                m.spend(4 + 12 + BRA);
                wait - 1
            };
            m.write_u16(t + L::WAIT, left);
            m.note_d0_d1(Some((left, 0xFFFF)), None);
            m.spend(12);
            if !branch(m, left == 0) {
                return done(m);
            }
        }
        m.spend(BSR);
        match exec(m, t, p) {
            Some(next) => p = next,
            None => return tasks::finish(m),
        }
        m.write_u32(t + L::CURSOR, p);
        m.spend(16 + BRA);
    }
}

/// The original leaves garbage in `d7` that ends up in the layer of the spawns
/// (see [`spawn_from_list`]): what it writes there is tracked here.
fn set_d7(m: &mut impl Machine, mask: u32, v: u32) {
    let mut r = m.regs();
    r.d[7] = (r.d[7] & !mask) | (v & mask);
    m.set_regs(r);
}

/// Is player `k` playing? (BIOS state = 1).
fn playing(m: &mut impl Memory, k: usize) -> bool {
    let yes = m.read_u8(L::START_STATE[k]) == 1;
    m.spend(20);
    !branch(m, !yes)
}

/// Reading the command and jumping through the table (in [`exec`] and
/// [`skip`]).
const FETCH: u32 = 4 + 8 + 8 + BT + 4 + 4 + 16 + 8 + BRA;
/// `$08C85C`, which clears `HELPER_FLAG`.
const HELPER_CLEAR: u32 = 16 + RTS;

fn player_xy(m: &mut impl Memory, k: usize) -> (u16, u16) {
    (m.read_u16(L::PLAYERS[k] + L::X), m.read_u16(L::PLAYERS[k] + L::Y))
}

/// Coordinate `off` of player `k`, or `none` if not playing.
fn coord(m: &mut impl Memory, k: usize, off: u32, none: u16) -> u16 {
    if playing(m, k) {
        m.spend(20 + 12);
        m.read_u16(L::PLAYERS[k] + off)
    } else {
        none
    }
}

/// Height (upwards) from the screen Y, adding the camera if the command is
/// relative to the world (`byte 1` = 0).
fn height(m: &mut impl Memory, p: u32, y: u16) -> u16 {
    let h = L::SCREEN_BOTTOM.wrapping_sub(y);
    if m.read_u8(p + 1) == 0 {
        h.wrapping_add(m.read_u16(L::CAMERA_Y))
    } else {
        h
    }
}

/// Time of adding the camera `n` times to the measure, if the command is
/// relative to the world.
fn spend_world(m: &mut impl Memory, p: u32, n: u32) {
    let screen = m.read_u8(p + 1) != 0;
    m.spend(16);
    if !branch(m, screen) {
        m.spend(16 * n);
    }
}

/// Is the command at `p` the one that closes the group (`end`)?
fn at_end(m: &mut impl Memory, p: u32, end: u8) -> bool {
    let yes = m.read_u8(p) == end;
    m.spend(8 + 8 + BT + 8);
    branch(m, yes)
}

/// Result of comparing `v` with the command's threshold (`p+4`): `v` is below
/// it (negative subtraction).
fn below_threshold(m: &mut impl Memory, p: u32, v: u16) -> bool {
    (v.wrapping_sub(m.read_u16(p + 4)) as i16) < 0
}

/// Runs the first of the next two commands and skips the other (`first`), or
/// the reverse.
fn one_of_two(m: &mut impl Machine, t: u32, p: u32, first: bool) -> Option<u32> {
    m.spend(BSR);
    let p = if first {
        let p = exec(m, t, p)?;
        m.spend(BSR);
        skip(m, p)
    } else {
        let p = skip(m, p);
        m.spend(BSR);
        exec(m, t, p)?
    };
    m.spend(RTS);
    Some(p)
}

/// Runs the command at `p` (`t` = the task running it). Original:
/// `MissionVM_ExecOp_0443C0`.
pub fn exec(m: &mut impl Machine, t: u32, p: u32) -> Option<u32> {
    let op = m.read_u8(p);
    m.spend(FETCH);
    Some(match op {
        L::OP_SPAWN => {
            m.spend(14 + BSR);
            spawn_from_list(m, t, p);
            m.spend(12 + 16 + RTS);
            p + L::SPAWN_LEN
        }
        L::OP_PERIODIC => {
            m.spend(BSR);
            let body = start_periodic(m, t, p);
            m.spend(BSR);
            let p = skip(m, body);
            m.spend(RTS);
            p
        }
        L::OP_BLOCK => {
            let mut p = p + 4;
            m.spend(16);
            while !at_end(m, p, L::OP_BLOCK_END) {
                m.spend(BSR);
                p = exec(m, t, p)?;
                m.spend(BRA);
            }
            m.spend(16 + RTS);
            p + 2
        }
        L::OP_RANDOM => {
            let mut options = Vec::new();
            let mut p = p + 4;
            m.spend(4 + 16);
            while !at_end(m, p, L::OP_RANDOM_END) {
                options.push(p);
                m.spend(14 + 4 + BSR);
                p = skip(m, p);
                m.spend(BRA);
            }
            m.spend(16 + 4);
            set_d7(m, 0xFFFF_FFFF, options.len() as u32);
            if !branch(m, options.is_empty()) {
                m.spend(14 + 20 + JSR);
                set_d7(m, 0xFFFF, (options.len() as u32) * 4);
                let (k, _) = rng::below(m, options.len() as u16);
                // The original pushes them on the stack: index 0 is the last
                // one.
                let pick = options[options.len() - 1 - usize::from(k)];
                m.spend(20 + 12 + 4 * 4 + 18 + 18 + 14 + BSR);
                exec(m, t, pick)?;
                m.spend(12);
            }
            m.spend(4 + RTS);
            p + 2
        }
        L::OP_PAST_Y => {
            let (mut a, mut b) = ((0u16, 0u16), (0u16, 0u16));
            m.spend(4 * 4);
            if playing(m, 0) {
                m.spend(20 + 12 + 12);
                a = player_xy(m, 0);
            }
            if playing(m, 1) {
                m.spend(20 + 12 + 12);
                b = player_xy(m, 1);
            }
            // The Y of the leading player counts.
            m.spend(4);
            let y = if branch(m, a.0 as i16 >= b.0 as i16) {
                a.1
            } else {
                m.spend(6);
                b.1
            };
            m.spend(8 + 4);
            spend_world(m, p, 1);
            let h = height(m, p, y);
            let below = below_threshold(m, p, h);
            m.spend(12 + 16);
            if !branch(m, !below) {
                m.spend(BRA);
            }
            return one_of_two(m, t, p + 6, below);
        }
        L::OP_PAUSE_FLAG => {
            m.write_u8(t + L::PAUSED, 1);
            m.write_u8(L::PAUSE_FLAG, 1);
            m.spend(12 + 16 + 16 + RTS);
            p + 4
        }
        L::OP_PAUSE => {
            m.write_u8(t + L::PAUSED, 1);
            m.spend(12 + 16 + RTS);
            p + 4
        }
        L::OP_WAIT_ENEMIES => {
            let alive = m.read_u16(L::ENEMY_COUNT) as u8;
            let more = alive > m.read_u8(p + 1);
            m.spend(16 + 12);
            let next = if branch(m, more) {
                p
            } else {
                m.spend(16);
                p + 4
            };
            m.spend(RTS);
            next
        }
        L::OP_RESUME_FLAG => {
            m.write_u8(t + L::PAUSED, 0);
            m.write_u8(L::PAUSE_FLAG, 0);
            m.spend(12 + 16 + 16 + RTS);
            p + 4
        }
        L::OP_NOP => {
            m.spend(16 + RTS);
            p + 4
        }
        L::OP_PAST_X => {
            m.spend(4 + 4);
            let a = coord(m, 0, L::X, 0xFFFF);
            let b = coord(m, 1, L::X, 0xFFFF);
            m.spend(4);
            if !branch(m, a <= b) {
                m.spend(6);
            }
            spend_world(m, p, 1);
            // The rearmost player counts.
            let mut x = a.min(b);
            if m.read_u8(p + 1) == 0 {
                x = x.wrapping_add(m.read_u16(L::CAMERA_X));
            }
            let below = below_threshold(m, p, x);
            m.spend(12 + 16);
            branch(m, below);
            return one_of_two(m, t, p + 6, below);
        }
        L::OP_BOTH_PAST_Y => {
            m.spend(4 + 4);
            let mut a = coord(m, 0, L::Y, 0);
            let mut b = coord(m, 1, L::Y, 0);
            m.spend(4);
            if !branch(m, a != 0) {
                m.spend(4);
                a = b;
            }
            m.spend(4);
            if !branch(m, b != 0) {
                m.spend(4);
                b = a;
            }
            m.spend(2 * (8 + 4));
            spend_world(m, p, 2);
            let ha = height(m, p, a);
            let hb = height(m, p, b);
            let below_a = below_threshold(m, p, ha);
            let below_b = below_threshold(m, p, hb);
            let p = p + 6;
            let (sa, sb) = (if below_a { 0xFF } else { 0 }, if below_b { 0xFF } else { 0 });
            set_d7(m, 0xFF, if below_a && below_b { sa & sb } else { sa });
            // Three branches: both below, the first (here the original only
            // looks at the first), neither.
            m.spend(2 * (12 + 4) + 16 + 4 + 4);
            let both = !branch(m, !(below_a && below_b));
            if !both {
                m.spend(4 + 4);
                branch(m, !below_a);
            }
            m.spend(3 * BSR);
            let p = if both {
                let p = exec(m, t, p)?;
                let p = skip(m, p);
                m.spend(BRA);
                skip(m, p)
            } else if below_a {
                let p = skip(m, p);
                let p = exec(m, t, p)?;
                m.spend(BRA);
                skip(m, p)
            } else {
                let p = skip(m, p);
                let p = skip(m, p);
                exec(m, t, p)?
            };
            m.spend(RTS);
            return Some(p);
        }
        _ => {
            m.spend(JMP_ABS);
            return None;
        }
    })
}

/// Skips the command at `p` without running it. Original:
/// `MissionVM_SkipOp_0446B6`.
pub fn skip(m: &mut impl Memory, p: u32) -> u32 {
    let op = m.read_u8(p);
    m.spend(FETCH);
    let next = match op {
        L::OP_SPAWN => p + L::SPAWN_LEN,
        L::OP_PERIODIC => {
            m.spend(BSR);
            skip(m, p + L::PERIODIC_LEN)
        }
        L::OP_BLOCK | L::OP_RANDOM => {
            let end = if op == L::OP_BLOCK { L::OP_BLOCK_END } else { L::OP_RANDOM_END };
            let mut p = p + 4;
            m.spend(16);
            while !at_end(m, p, end) {
                m.spend(BSR);
                p = skip(m, p);
                m.spend(BRA);
            }
            p + 2
        }
        L::OP_PAST_Y | L::OP_PAST_X | L::OP_BOTH_PAST_Y => {
            let mut p = p + 6;
            for _ in 0..if op == L::OP_BOTH_PAST_Y { 3 } else { 2 } {
                m.spend(BSR);
                p = skip(m, p);
            }
            p
        }
        L::OP_END => {
            m.spend(RTS);
            return p;
        }
        _ => p + 4,
    };
    m.spend(16 + RTS);
    next
}

/// Byte `v` of the command, ×32 if byte `flag` is not 0.
fn scaled(m: &mut impl Memory, v: u32, flag: u32) -> u16 {
    let n = u16::from(m.read_u8(v));
    let times_32 = m.read_u8(flag) != 0;
    m.spend(12 + 12);
    if !branch(m, !times_32) {
        m.spend(16);
        n << 5
    } else {
        n
    }
}

/// Creates the task that repeats the next command at intervals and returns
/// where that command starts. Original: `PeriodicSpawner_Setup_0447C6`.
pub fn start_periodic(m: &mut impl Machine, t: u32, p: u32) -> u32 {
    m.spend(20 + 16 + JSR);
    let c = tasks::spawn(m, L::PERIODIC, t);
    m.spend(20 + 8);
    let first = scaled(m, p + 5, p + 8);
    m.spend(12 + 20 + 4);
    let every = scaled(m, p + 6, p + 9);
    let (times, max_alive, until) = (m.read_u8(p + 1), m.read_u8(p + 7), m.read_u8(p + 4));
    m.write_u16(c + L::P_TIMER, first);
    m.write_u8(c + L::P_TIMES, times);
    m.write_u16(c + L::P_EVERY, every);
    m.write_u8(c + L::P_MAX_ALIVE, max_alive);
    let limit = (u16::from(until) << 4).wrapping_add(m.read_u16(t + L::THRESHOLD));
    m.write_u16(c + L::P_UNTIL, limit);
    m.spend(12 + 20 + 12 + 8 + 14 + 12 + 12 + 16 + 16 + RTS);
    let body = p + L::PERIODIC_LEN;
    m.write_u32(c + L::CURSOR, body);
    body
}

/// Task that repeats a command: while the scene goes on and the scroll has not
/// passed its limit, runs it every `P_EVERY` frames (if there are not too many
/// enemies); removed when the repetitions run out. Original:
/// `PeriodicSpawner_Task_04482A` (+ `_Tick`, `_Fire`).
pub fn periodic(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let done = |m: &mut _| {
        Memory::spend(m, RTS);
        Flow::Return
    };
    let loaded = m.read_u8(L::SCENE_LOADED) != 0;
    m.spend(16);
    let alive = !branch(m, !loaded) && {
        let before = m.read_u16(L::CAMERA_PROGRESS) < m.read_u16(t + L::P_UNTIL);
        m.spend(16 + 12);
        branch(m, before)
    };
    if !alive {
        return finish_all(m, t);
    }
    let timer = m.read_u16(t + L::P_TIMER);
    m.spend(12);
    if !branch(m, timer == 0) {
        m.write_u16(t + L::P_TIMER, timer - 1);
        m.note_d0_d1(Some((timer - 1, 0xFFFF)), None);
        m.spend(4 + 12);
        return done(m);
    }
    let max = m.read_u8(t + L::P_MAX_ALIVE);
    m.note_d0_d1(Some((u16::from(max), 0xFFFF)), None);
    m.spend(4 + 12 + 8);
    if !branch(m, max == 0xFF) {
        let crowded = u16::from(max) < m.read_u16(L::ENEMY_COUNT);
        m.spend(16);
        if branch(m, crowded) {
            return done(m);
        }
    }
    let p = m.read_u32(t + L::CURSOR);
    m.spend(16 + BSR);
    if exec(m, t, p).is_none() {
        return tasks::finish(m);
    }
    let every = m.read_u16(t + L::P_EVERY);
    m.write_u16(t + L::P_TIMER, every);
    let times = m.read_u8(t + L::P_TIMES);
    m.spend(20 + 12);
    if branch(m, times == 0) {
        return done(m);
    }
    m.write_u8(t + L::P_TIMES, times - 1);
    m.spend(4 + 12);
    if branch(m, times - 1 != 0) {
        return done(m);
    }
    finish_all(m, t)
}

/// Removes `t`'s children and the task itself.
fn finish_all(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(JSR);
    tasks::kill_children(m, t);
    m.spend(JMP_ABS);
    tasks::finish(m)
}

/// Creates a task that runs list `list` while byte `flag` of the current task
/// stays 0. Original: `MissionWatch_Spawn_04429E`.
pub fn spawn_watch(m: &mut impl Machine, list: u32, flag: u16) -> u32 {
    let t = m.task_register();
    m.spend(14 + 10 + 16 + JSR);
    let c = tasks::spawn(m, L::WATCH, t);
    m.spend(16 + 24 + 12 + 12 + 12 + RTS);
    m.write_u16(c + L::WATCH_FLAG, flag);
    m.write_u32(c + L::CURSOR, list);
    m.write_u8(c + L::PAUSED, 0);
    m.write_u16(c + L::WAIT, 0);
    m.write_u16(c + L::THRESHOLD, 0);
    c
}

/// Original: `MissionWatch_Handler_0442C4`.
pub fn watch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let owner = m.read_u32(t + T::OWNER);
    let flag = u32::from(m.read_u16(t + L::WATCH_FLAG));
    let stop = m.read_u8(owner + flag) != 0;
    m.spend(16 + 12 + 14);
    if !branch(m, !stop) {
        return finish_all(m, t);
    }
    m.spend(BRA);
    run(m)
}

/// Converts the newly created task `e` to the coordinates of layer
/// `CAMERA_LAYER`. Original: `$04405E`.
pub fn to_layer(m: &mut impl Memory, e: u32) {
    let dx = m.read_u16(L::LAYER_POS[0]);
    let x = m.read_u16(e + L::X).wrapping_sub(dx);
    m.write_u16(e + L::X, x);
    let dy = m.read_u16(L::LAYER_POS[1]);
    let y = m.read_u16(e + L::Y).wrapping_add(dy);
    m.write_u16(e + L::Y, y);
    let f = m.read_u8(e + T::FLAGS2);
    m.write_u8(e + T::FLAGS2, f | L::ON_LAYER);
    m.spend(16 + 12 + 16 + 12 + 16 + RTS);
}

/// Spawn from the list (18-byte record): template `+4` of the ROM table, at
/// `+6`/`+8` (screen or world, by the bits), with 8 bytes of parameters at
/// `+$98`. Bits 0–1 of `+1` restrict it to 1 or 2 player games, or to the Slug
/// being in play. Original: `Spawn_FromStream_0448A6`.
pub fn spawn_from_list(m: &mut impl Machine, t: u32, p: u32) {
    let flags = m.read_u8(p + 1);
    set_d7(m, 0xFF, u32::from(flags & L::ONLY_MASK));
    m.spend(12 + BT + 12 + 8);
    let only = flags & L::ONLY_MASK;
    if !branch(m, only == 0) {
        m.spend(8);
        let skip = if !branch(m, only != L::ONLY_WITH_SLUG) {
            // `Slug_IsActive` (`$02AC6A`).
            let active = m.read_u8(L::SLUG_ACTIVE) != 0;
            m.spend(JSR + 16);
            branch(m, active);
            m.spend(20 + RTS);
            let skip = branch(m, !active);
            if !skip {
                m.spend(BRA);
            }
            skip
        } else {
            let players = m.read_u8(L::ACTIVE_PLAYERS);
            m.spend(16);
            branch(m, only != players)
        };
        if skip {
            m.spend(RTS);
            return;
        }
    }
    m.spend(4 + 12 + 4 + 4 + 20 + 20 + 18 + 20 + JSR);
    let k = u32::from(m.read_u16(p + 4));
    let routine = m.read_u32(L::TEMPLATES + k * 4);
    let c = tasks::spawn(m, routine, L::SPAWN_PARENT);
    m.spend(20 + 12 + 8);
    if !branch(m, flags & L::KEEP_LOOSE != 0) {
        m.spend(16);
        let f = m.read_u8(c + T::FLAGS);
        m.write_u8(c + T::FLAGS, f | L::COUNTED);
    }
    let mut x = m.read_u16(p + 6);
    m.spend(12 + 8);
    if !branch(m, flags & L::SCREEN_X != 0) {
        m.spend(16);
        x = x.wrapping_sub(m.read_u16(L::CAMERA_X));
    }
    m.write_u16(c + L::X, x);
    let mut y = m.read_u16(p + 8);
    m.spend(12 + 12 + 8);
    if !branch(m, flags & L::SCREEN_Y != 0) {
        m.spend(16);
        y = y.wrapping_sub(m.read_u16(L::CAMERA_Y));
    }
    m.write_u16(c + L::Y, L::SCREEN_BOTTOM.wrapping_sub(y));
    m.spend(4 + 8 + 12 + 6);
    if !branch(m, t == L::SPAWN_PARENT) {
        let counted = m.read_u8(c + T::FLAGS) & L::COUNTED != 0;
        m.spend(16);
        if !branch(m, !counted) {
            m.spend(16);
            let n = m.read_u16(L::SPAWNED);
            m.write_u16(L::SPAWNED, n.wrapping_add(1));
        }
        m.spend(JSR);
        to_layer(m, c);
    }
    // `andi.b #$C,d7 ; lsr.w #2,d7`: bits 8–9 of d7 go into the byte.
    let d7 = (m.regs().d[7] & 0xFF00) | u32::from(flags & L::LAYER_MASK);
    m.write_u8(c + L::LAYER, (d7 >> 2) as u8);
    // The parameter copy ends with `dbra` (d7.w = $FFFF).
    set_d7(m, 0xFFFF, 0xFFFF);
    m.spend(8 + 10 + 12 + 16 + 16 + 4 + 12 * L::PARAMS_LEN + dbra(L::PARAMS_LEN) + RTS);
    for i in 0..L::PARAMS_LEN {
        let b = m.read_u8(p + 0xA + i);
        m.write_u8(c + L::PARAMS + i, b);
    }
}
