//! Forcing things in the running game from outside: creating an object next to
//! the player (with the mission templates) or writing to RAM. Used by the
//! `DEBUG` tab of `mslug-sdl`.
//!
//! The request waits for the scheduler to be between two tasks, so as not to
//! catch one halfway. As it depends only on the frame it is requested on, a
//! recording that notes it (a `force` line) repeats exactly.
//!
//! Each thing is written on one line: `spawn K DX DY PARAMS` (template of
//! `$0E8000`, distance to the player in pixels and the 8 bytes of `+$98`),
//! `poke ADDR BYTES` or `flip ADDR BITS` (toggles those bits); decimal for the
//! first three numbers of `spawn` and hexadecimal for the rest.

pub mod list;

use mslug_game::layout::{events as E, player_hud::SCENE_BUSY, task as T};
use mslug_game::mem::Memory;
use neogeo_hw::cpu::m68k::Cpu;
use neogeo_hw::NeoGeoBus;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Scheduler routine each task returns to.
pub const SAFE_POINT: u32 = 0x00_06CA;
/// Templates of table `$0E8000`.
const TEMPLATES: u32 = 329;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Force {
    Spawn { kind: u16, dx: i16, dy: i16, params: [u8; 8] },
    Poke { at: u32, bytes: [u8; 8], len: u8 },
    Flip { at: u32, bits: u8 },
}

impl Force {
    pub fn to_line(&self) -> String {
        let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02X}")).collect::<String>();
        match self {
            Force::Spawn { kind, dx, dy, params } => format!("spawn {kind} {dx} {dy} {}", hex(params)),
            Force::Poke { at, bytes, len } => format!("poke {at:06X} {}", hex(&bytes[..usize::from(*len)])),
            Force::Flip { at, bits } => format!("flip {at:06X} {bits:02X}"),
        }
    }

    /// The opposite of [`Force::to_line`]; `None` if not understood or outside
    /// work RAM.
    pub fn from_line(s: &str) -> Option<Force> {
        let w: Vec<&str> = s.split_whitespace().collect();
        let addr = |s: &str| u32::from_str_radix(s, 16).ok().filter(|a| (0x10_0000..0x10_FFF8).contains(a));
        match w[..] {
            ["spawn", k, dx, dy, p] => {
                let (params, len) = bytes(p)?;
                let kind = k.parse().ok().filter(|&k| u32::from(k) < TEMPLATES)?;
                (len == 8).then_some(Force::Spawn { kind, dx: dx.parse().ok()?, dy: dy.parse().ok()?, params })
            }
            ["poke", a, b] => bytes(b).and_then(|(bytes, len)| Some(Force::Poke { at: addr(a)?, bytes, len })),
            ["flip", a, b] => Some(Force::Flip { at: addr(a)?, bits: u8::from_str_radix(b, 16).ok()? }),
            _ => None,
        }
    }
}

/// From 1 to 8 bytes in hexadecimal.
fn bytes(s: &str) -> Option<([u8; 8], u8)> {
    if !s.is_ascii() || s.is_empty() || s.len() % 2 != 0 || s.len() > 16 {
        return None;
    }
    let mut b = [0; 8];
    for (i, v) in b.iter_mut().take(s.len() / 2).enumerate() {
        *v = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some((b, (s.len() / 2) as u8))
}

static QUEUE: Mutex<VecDeque<Force>> = Mutex::new(VecDeque::new());
static PENDING: AtomicBool = AtomicBool::new(false);
/// Requests discarded because there was no game.
static REFUSED: AtomicBool = AtomicBool::new(false);

/// Requests something, for before the next task.
pub fn request(f: Force) {
    QUEUE.lock().unwrap().push_back(f);
    PENDING.store(true, Ordering::Release);
}

/// Forgets what is pending (new machine).
pub fn clear() {
    QUEUE.lock().unwrap().clear();
    PENDING.store(false, Ordering::Release);
    REFUSED.store(false, Ordering::Relaxed);
}

/// Has anything been discarded since the last time this was asked?
pub fn refused() -> bool {
    REFUSED.swap(false, Ordering::Relaxed)
}

/// Requests what the recording noted on frame `frame`. Call before running it.
pub fn from_replay(r: &neogeo_hw::replay::Replay, frame: u32) {
    for (_, line) in r.forces.iter().filter(|(f, _)| *f == frame) {
        match Force::from_line(line) {
            Some(f) => request(f),
            None => eprintln!("warning: the recording forces something that is not understood: {line}"),
        }
    }
}

/// Is it time to apply the request before routine `pc`?
pub fn due(pc: u32) -> bool {
    PENDING.load(Ordering::Acquire) && pc & 0xFF_FFFF == SAFE_POINT
}

/// Applies the request, without touching the registers or spending cycles. Only
/// if [`due`].
pub fn apply(cpu: &Cpu, bus: &mut NeoGeoBus) {
    let mut cpu = cpu.clone();
    let mut m = crate::system::CpuMachine { cpu: &mut cpu, bus, cycles: 0, halted: None, spent: 0, nested: Vec::new(), hw: None };
    PENDING.store(false, Ordering::Release);
    let list = std::mem::take(&mut *QUEUE.lock().unwrap());
    for f in list {
        if !run(&mut m, f) {
            REFUSED.store(true, Ordering::Relaxed);
        }
    }
}

/// First player in the game, if there is a scene running.
fn player(m: &mut impl Memory) -> Option<u32> {
    if m.read_u8(SCENE_BUSY) == 0 {
        return None;
    }
    E::PLAYERS.into_iter().find(|&p| m.read_u32(p + T::HANDLER) > E::IDLE)
}

fn run(m: &mut impl Memory, f: Force) -> bool {
    match f {
        Force::Spawn { kind, dx, dy, params } => {
            let Some(p) = player(m) else { return false };
            if m.read_u32(T::FREE_LIST) == T::NIL {
                return false;
            }
            let x = m.read_u16(p + E::X).wrapping_add_signed(dx);
            let y = m.read_u16(p + E::Y).wrapping_add_signed(dy);
            let routine = m.read_u32(E::TEMPLATES + u32::from(kind) * 4);
            let c = mslug_game::system::tasks::spawn(m, routine, E::SPAWN_PARENT);
            m.write_u16(c + E::X, x);
            m.write_u16(c + E::Y, y);
            for (i, b) in (0..).zip(params) {
                m.write_u8(c + E::PARAMS + i, b);
            }
        }
        Force::Poke { at, bytes, len } => {
            for (i, b) in (0..u32::from(len)).zip(bytes) {
                m.write_u8(at + i, b);
            }
        }
        Force::Flip { at, bits } => {
            let v = m.read_u8(at);
            m.write_u8(at, v ^ bits);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines() {
        for s in ["spawn 292 96 -16 0300000000000000", "poke 106E92 003C", "flip 100001 01"] {
            assert_eq!(Force::from_line(s).unwrap().to_line(), s);
        }
        for s in ["spawn 329 0 0 0000000000000000", "spawn 1 0 0 00", "poke 000000 00", "poke 106E92 0", "poke 106E92 ñ", "flip 100001", ""] {
            assert_eq!(Force::from_line(s), None, "{s}");
        }
    }
}
