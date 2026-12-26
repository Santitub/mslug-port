//! Debug writes to RAM (`MSLUG_POKE`).
//!
//! `MSLUG_POKE=100001=01,10FD83=02` (hex) writes those bytes before each ported
//! routine. Used to reach paths the commercial ROM leaves disabled, such as the
//! sound test (bit 0 of `$100001`, which the title clears). It changes the
//! game: do not use it in recordings that will be replayed without it.
//!
//! `ADDR=VALUE@PC` writes it only before routine `PC` (`10FD81=04@C10368`: the
//! BIOS leaves each request through state 4).
//!
//! Building with `MSLUG_POKE_DEFAULT=...` in the environment fixes that value
//! in the binary, used when there is no `MSLUG_POKE` at run time (this gives an
//! `mslug-sdl` with the debug mode always on).

use neogeo_hw::cpu::m68k::Bus;
use neogeo_hw::NeoGeoBus;
use std::sync::OnceLock;

/// Address, value and, if only before one routine, which one.
type Poke = (u32, u8, Option<u32>);

fn pokes() -> &'static [Poke] {
    static P: OnceLock<Vec<Poke>> = OnceLock::new();
    P.get_or_init(|| {
        let Some(v) = std::env::var("MSLUG_POKE").ok().or(option_env!("MSLUG_POKE_DEFAULT").map(String::from)) else {
            return Vec::new();
        };
        let hex = |s: &str| u32::from_str_radix(s.trim().trim_start_matches('$'), 16).ok();
        v.split(',')
            .filter_map(|p| {
                let (a, b) = p.split_once('=')?;
                let (b, pc) = match b.split_once('@') {
                    Some((b, pc)) => (b, Some(hex(pc)?)),
                    None => (b, None),
                };
                Some((hex(a)?, hex(b)? as u8, pc))
            })
            .collect()
    })
}

/// Is the BIOS (routine `pc`) in the cold boot? There it tests and clears the
/// RAM: one extra write and it would report the machine as faulty.
fn cold_boot(pc: u32) -> bool {
    matches!(pc, 0xC1_0000..=0xC1_0141 | 0xC1_0A6E..=0xC1_0DAF | 0xC1_1592..=0xC1_1653 | 0xC1_1D00..=0xC1_2174)
}

/// Applies the requested writes (nothing without `MSLUG_POKE`) before routine
/// `pc`.
pub fn apply(bus: &mut NeoGeoBus, pc: u32) {
    let pc = pc & 0xFF_FFFF;
    if pokes().is_empty() || cold_boot(pc) {
        return;
    }
    for &(a, v, _) in pokes().iter().filter(|p| p.2.is_none_or(|only| only == pc)) {
        bus.write8(a & 0xFF_FFFF, v);
    }
}

/// Forced spawns (`MSLUG_SPAWN`).
///
/// `MSLUG_SPAWN=FRAME:K:X:Y[:PARAMS],...` creates template `K` (index of table
/// `$0E8000`, decimal) on frame `FRAME` (decimal, counting the changes of the
/// game's frame counter) at screen position `X`,`Y` (hex), with the 8 parameter
/// bytes `PARAMS` (hex) at `+$98`. Like `MSLUG_POKE`, only for testing with
/// `MSLUG_COMPARE` routines no recording reaches.
struct Spawn {
    frame: u64,
    kind: u32,
    x: u16,
    y: u16,
    params: Vec<u8>,
}

fn spawns() -> &'static [Spawn] {
    static S: OnceLock<Vec<Spawn>> = OnceLock::new();
    S.get_or_init(|| {
        let Ok(v) = std::env::var("MSLUG_SPAWN") else { return Vec::new() };
        v.split(',')
            .filter_map(|s| {
                let p: Vec<&str> = s.split(':').collect();
                let params = p.get(4).map(|h| {
                    (0..h.len() / 2).filter_map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok()).collect()
                });
                Some(Spawn {
                    frame: p.first()?.parse().ok()?,
                    kind: p.get(1)?.parse().ok()?,
                    x: u16::from_str_radix(p.get(2)?, 16).ok()?,
                    y: u16::from_str_radix(p.get(3)?, 16).ok()?,
                    params: params.unwrap_or_default(),
                })
            })
            .collect()
    })
}

/// Hay apariciones pedidas.
pub fn spawning() -> bool {
    !spawns().is_empty()
}

/// Call before each ported routine: counts the frames (changes of the game's
/// frame counter) and creates the spawns of the new frame.
pub fn spawn_due(m: &mut impl mslug_game::mem::Memory) {
    use mslug_game::layout::events as E;
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    static FRAME: AtomicU64 = AtomicU64::new(0);
    static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
    let now = u32::from(m.read_u8(mslug_game::layout::system::FRAME_COUNTER));
    if LAST.swap(now, Ordering::Relaxed) == now {
        return;
    }
    let f = FRAME.fetch_add(1, Ordering::Relaxed);
    for s in spawns().iter().filter(|s| s.frame == f) {
        let routine = m.read_u32(E::TEMPLATES + s.kind * 4);
        let c = mslug_game::system::tasks::spawn(m, routine, E::SPAWN_PARENT);
        m.write_u16(c + E::X, s.x);
        m.write_u16(c + E::Y, s.y);
        for (i, b) in s.params.iter().enumerate() {
            m.write_u8(c + E::PARAMS + i as u32, *b);
        }
        eprintln!("MSLUG_SPAWN: frame {f}, template {} (${routine:06X}) at ${c:06X}", s.kind);
    }
}

/// What the parade of `verify-system --parade` creates.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Actor {
    /// Spawn of the mission lists: template and parameters.
    Template { kind: u16, params: [u8; 8] },
    /// Scenery or vehicle of the record tables (`+$3C` of the task).
    Record(u32),
}

/// Scenes with an event list.
const SCENES: u32 = 14;
/// Templates of table `$0E8000`.
const TEMPLATES: u16 = 329;
/// Templates on which the original itself hangs: 169 and 170 fall until they
/// touch ground within the same call (forever if dropped over a gap) and 318
/// ends in `trap #15` (`slug_rider::hop_loop`).
const HANGS: [u16; 3] = [169, 170, 318];
/// Area of the scenery record tables, and their step.
const RECORDS: std::ops::Range<u32> = 0x09_6B00..0x09_7800;
const RECORD_LEN: u32 = 20;

/// Does `a` look like a scenery record? (routine at `+6`, script at `+$10`).
fn is_record(bus: &mut NeoGeoBus, a: u32) -> bool {
    let (routine, anim) = (bus.read32(a + 6), bus.read32(a + 16));
    matches!(bus.read8(a), 0 | 1 | 0xFF)
        && (0x400..0x10_0000).contains(&routine)
        && routine % 2 == 0
        && (anim == u32::MAX || (0x20_0000..0x30_0000).contains(&anim) || (1..0x10_0000).contains(&anim))
}

/// All the distinct spawns of the ROM's event lists, the templates that appear
/// in none, and the scenery records.
pub fn actors(bus: &mut NeoGeoBus) -> Vec<Actor> {
    use mslug_game::layout::events as E;
    let mut all = std::collections::BTreeSet::new();
    let mut kinds = std::collections::BTreeSet::from(HANGS);
    for scene in 0..SCENES {
        let mut p = bus.read32(E::STREAMS + scene * 4);
        // With a limit: the end of the list is `OP_END`.
        for _ in 0..4000 {
            p += match bus.read8(p) {
                E::OP_SPAWN => {
                    let mut params = [0; 8];
                    for (i, b) in params.iter_mut().enumerate() {
                        *b = bus.read8(p + 10 + i as u32);
                    }
                    let kind = bus.read16(p + 4);
                    kinds.insert(kind);
                    if !HANGS.contains(&kind) {
                        all.insert(Actor::Template { kind, params });
                    }
                    E::SPAWN_LEN
                }
                E::OP_PERIODIC => E::PERIODIC_LEN,
                E::OP_PAST_Y | E::OP_PAST_X | E::OP_BOTH_PAST_Y => 6,
                E::OP_BLOCK_END | E::OP_RANDOM_END => 2,
                op if op < E::OP_END => 4,
                _ => break,
            };
        }
    }
    // Those created by other objects (or nobody), with simple parameters.
    for kind in (0..TEMPLATES).filter(|k| !kinds.contains(k)) {
        for v in 0..3 {
            all.insert(Actor::Template { kind, params: [v, 0, v, 0, v, 0, 0, 0] });
        }
    }
    let mut a = RECORDS.start;
    while a < RECORDS.end {
        let n = (0..).take_while(|i| is_record(bus, a + i * RECORD_LEN)).count() as u32;
        // A single record may be a coincidence; a table is not.
        if n >= 4 {
            all.extend((0..n).map(|i| Actor::Record(a + i * RECORD_LEN)));
            a += n * RECORD_LEN;
        } else {
            a += 2;
        }
    }
    all.into_iter().collect()
}

/// Parade: what has been created and what is done to it afterwards.
#[derive(Default)]
pub struct Parade {
    actors: Vec<Actor>,
    next: usize,
    /// Tasks created, the newest at the end, and their place on the screen.
    alive: Vec<(u32, u32, u16, u16)>,
    pub shown: usize,
    /// Only some templates, one by one and with time for all their phases
    /// (bosses): see [`Parade::solo_step`].
    solo: bool,
    steps: usize,
}

/// Where they appear relative to player 1: to the right, to the left, above or
/// almost at the edge.
const PARADE_AT: [(u16, u16); 4] = [(0x70, 0x10), (0xFF90, 0x10), (0x40, 0x60), (0xA0, 0)];
/// How many tasks are followed: halfway through the queue they take a hit and
/// at the end they are considered destroyed.
const PARADE_LEN: usize = 6;

impl Parade {
    /// Parade that starts at actor `first`.
    pub fn new(bus: &mut NeoGeoBus, first: usize) -> Self {
        Self { actors: actors(bus), next: first, ..Self::default() }
    }

    /// Parade of templates `kinds` only.
    pub fn only(bus: &mut NeoGeoBus, kinds: &[u16]) -> Self {
        let actors = actors(bus)
            .into_iter()
            .filter(|a| matches!(a, Actor::Template { kind, .. } if kinds.contains(kind)))
            .collect();
        Self { actors, solo: true, ..Self::default() }
    }

    /// Does anything appear on this step? Single templates go in cycles of
    /// four: spawn, hit with health at a third, deadly hit and pause.
    fn solo_step(&mut self) -> u8 {
        use mslug_game::layout::fort as F;
        self.steps += 1;
        match (self.steps - 1) % 4 {
            1 => F::HIT,
            2 => F::HIT | F::DEAD,
            _ => 0,
        }
    }

    pub fn len(&self) -> usize {
        self.actors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.actors.is_empty()
    }

    /// One step: hits on the earlier ones and the next spawn.
    pub fn step(&mut self, cpu: &neogeo_hw::cpu::m68k::Cpu, bus: &mut NeoGeoBus) {
        use mslug_game::layout::{events as E, fort as F, task as T};
        use mslug_game::mem::Memory;
        let mut cpu = cpu.clone();
        let mut m = crate::system::CpuMachine { cpu: &mut cpu, bus, cycles: 0, halted: None, spent: 0, nested: Vec::new(), hw: None };
        let spawns = !self.solo || self.steps % 4 == 0;
        let solo = if self.solo { self.solo_step() } else { 0 };
        for (age, &(c, ..)) in self.alive.iter().rev().enumerate() {
            let hurt = match age + 1 {
                1 if solo != 0 => solo,
                _ if self.solo => continue,
                n if n == PARADE_LEN / 2 => F::HIT,
                PARADE_LEN => F::HIT | F::DEAD,
                _ => continue,
            };
            // The task and those hanging from it.
            for k in 0..TASKS {
                let t = TASK_BASE + k * TASK_LEN;
                let handler = m.read_u32(t + T::HANDLER);
                // A boss hangs some parts from others: with it, the whole
                // branch.
                let mut root = t;
                for _ in 0..if self.solo { 4 } else { 1 } {
                    let owner = m.read_u32(root + T::OWNER);
                    if root != c && (TASK_BASE..TASK_BASE + TASKS * TASK_LEN).contains(&owner) {
                        root = owner;
                    }
                }
                if root == c && handler > 0x1000 && handler < 0x10_0000 {
                    let f = m.read_u8(t + F::FLAGS2);
                    m.write_u8(t + F::FLAGS2, f | hurt);
                    m.write_u32(t + ATTACKER, E::PLAYERS[0]);
                    if self.solo && hurt & F::DEAD == 0 {
                        let hp = m.read_u16(t + HP);
                        m.write_u16(t + HP, (hp as i16 / 3) as u16);
                    }
                }
            }
        }
        if !spawns || self.actors.is_empty() {
            return;
        }
        if self.alive.len() == PARADE_LEN {
            self.alive.remove(0);
        }
        let a = self.actors[self.next % self.actors.len()];
        let (dx, dy) = PARADE_AT[self.next % PARADE_AT.len()];
        self.next += 1;
        self.shown += 1;
        let x = m.read_u16(E::PLAYERS[0] + E::X).wrapping_add(dx) & 0x1FF;
        let y = m.read_u16(E::PLAYERS[0] + E::Y).wrapping_add(dy);
        let routine = match a {
            Actor::Template { kind, .. } => m.read_u32(E::TEMPLATES + u32::from(kind) * 4),
            Actor::Record(r) => m.read_u32(r + 6),
        };
        let c = mslug_game::system::tasks::spawn(&mut m, routine, E::SPAWN_PARENT);
        m.write_u16(c + E::X, x);
        m.write_u16(c + E::Y, y);
        match a {
            Actor::Template { params, .. } => {
                for (i, b) in params.iter().enumerate() {
                    m.write_u8(c + E::PARAMS + i as u32, *b);
                }
            }
            Actor::Record(r) => m.write_u32(c + F::REC_PTR, r),
        }
        self.alive.push((c, routine, x, y));
    }

    /// One frame after creating a scenery object, which places itself by the
    /// scroll: it is brought next to the player.
    pub fn settle(&mut self, bus: &mut NeoGeoBus) {
        use mslug_game::layout::events as E;
        let last = self.next.wrapping_sub(1) % self.actors.len().max(1);
        if let (Some(Actor::Record(_)), Some(&(c, _, x, y))) = (self.actors.get(last), self.alive.last()) {
            bus.write16(c + E::X, x);
            bus.write16(c + E::Y, y);
        }
    }
}

/// Tasks in RAM and who gave the last hit (`+$50`).
const TASK_BASE: u32 = 0x10_0440;
const TASK_LEN: u32 = 0xA0;
const TASKS: u32 = 150;
const ATTACKER: u32 = 0x50;
/// Health (`+$66`).
const HP: u32 = 0x66;
