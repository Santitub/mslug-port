//! Counts the routines of the original game still run without a Rust version
//! (keep-going mode, `--keep-going`).
//!
//! Every routine the original code goes through is recorded: the one called by
//! the port and also those it calls inside (`jsr`, `bsr`, `jmp`), even if run
//! only once. Returning from a call or from an interrupt halfway through a
//! routine does not count as another routine.

use neogeo_hw::cpu::m68k::Bus;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

/// Current frame (to note when each routine appears).
static FRAME: AtomicU32 = AtomicU32::new(0);

pub fn set_frame(f: u32) {
    FRAME.store(f, Ordering::Relaxed);
}

/// What has been seen of an unported routine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hit {
    /// First frame on which it was run.
    pub frame: u32,
    /// Times it was entered at its start.
    pub calls: u64,
    /// Instructions run in it (without the routines it calls).
    pub ins: u64,
    /// If it was reached with a `jmp` the first time: the routine it came from
    /// (it may be a jump within the same one).
    pub jumped_from: Option<u32>,
}

pub type Hits = BTreeMap<u32, Hit>;

/// How the previous original instruction ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Last {
    /// There was none: the port was running before.
    #[default]
    Port,
    Call,
    Jump,
    Other,
}

#[derive(Clone, Debug, Default)]
pub struct Tracker {
    hits: Hits,
    /// Return address -> routine that contains it.
    returns: BTreeMap<u32, u32>,
    current: u32,
    last: Last,
}

impl Tracker {
    pub const fn new() -> Self {
        Self { hits: BTreeMap::new(), returns: BTreeMap::new(), current: 0, last: Last::Port }
    }

    pub fn hits(&self) -> &Hits {
        &self.hits
    }

    /// The port runs again.
    #[inline]
    pub fn leave(&mut self) {
        self.last = Last::Port;
    }

    /// Sets the current routine on reaching `pc`.
    fn arrive(&mut self, pc: u32) {
        let back = match self.last {
            Last::Port | Last::Other => self.returns.get(&pc).copied(),
            Last::Call | Last::Jump => None,
        };
        if let Some(r) = back {
            self.current = r;
        } else if self.last != Last::Other {
            let from = (self.last == Last::Jump).then_some(self.current);
            let new = Hit { frame: FRAME.load(Ordering::Relaxed), jumped_from: from, ..Hit::default() };
            let h = self.hits.entry(pc).or_insert(new);
            h.calls += 1;
            // If it is ever really called, it is a routine.
            if from.is_none() {
                h.jumped_from = None;
            }
            self.current = pc;
        }
        self.last = Last::Other;
    }

    /// The original instruction at `pc` is about to run.
    pub fn step(&mut self, pc: u32, bus: &mut impl Bus) {
        self.arrive(pc);
        if let Some(h) = self.hits.get_mut(&self.current) {
            h.ins += 1;
        }
        if pc & 1 != 0 {
            return;
        }
        let op = bus.read16(pc);
        match op {
            0x4E80..=0x4EBF => self.call(pc + 2 + operand_len(op)),
            0x6100 => self.call(pc + 4),
            0x6101..=0x61FF => self.call(pc + 2),
            0x4EC0..=0x4EFF => self.last = Last::Jump,
            _ => {}
        }
    }

    fn call(&mut self, back: u32) {
        self.returns.insert(back, self.current);
        self.last = Last::Call;
    }

    /// An interrupt comes in with the original code at `pc`, where it will
    /// return.
    pub fn interrupted(&mut self, pc: u32) {
        if self.last != Last::Port {
            self.arrive(pc);
            self.returns.insert(pc, self.current);
            self.last = Last::Port;
        }
    }
}

/// Bytes of the operand of a `jsr`.
fn operand_len(op: u16) -> u32 {
    match op & 0x3F {
        0x10..=0x17 => 0,
        0x39 => 4,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rom(BTreeMap<u32, u16>);
    impl Bus for Rom {
        fn read8(&mut self, _: u32) -> u8 {
            0
        }
        fn write8(&mut self, _: u32, _: u8) {}
        fn read16(&mut self, a: u32) -> u16 {
            self.0.get(&a).copied().unwrap_or(0x4E71)
        }
    }

    fn calls(t: &Tracker) -> Vec<(u32, u64, u64)> {
        t.hits().iter().map(|(&a, h)| (a, h.calls, h.ins)).collect()
    }

    /// $100 calls $200 (unported), which returns; then a ported one.
    #[test]
    fn inner_routines_count_and_returns_do_not() {
        let mut rom = Rom([(0x100, 0x4EB9), (0x106, 0x4EB9), (0x200, 0x6104), (0x206, 0x4E75)].into());
        let mut t = Tracker::new();
        for pc in [0x100, 0x200, 0x206, 0x202, 0x106] {
            t.step(pc, &mut rom);
        }
        t.leave(); // the ported one
        t.step(0x10C, &mut rom);
        assert_eq!(calls(&t), [(0x100, 1, 3), (0x200, 1, 2), (0x206, 1, 1)]);
    }

    #[test]
    fn an_interrupt_does_not_split_a_routine() {
        let mut rom = Rom([(0x104, 0x4EB9)].into());
        let mut t = Tracker::new();
        t.step(0x100, &mut rom);
        t.interrupted(0x102);
        t.leave();
        t.step(0x102, &mut rom);
        t.step(0x104, &mut rom);
        // Interrupted right on entering the called routine.
        t.interrupted(0x300);
        t.leave();
        t.step(0x300, &mut rom);
        assert_eq!(calls(&t), [(0x100, 1, 3), (0x300, 1, 1)]);
    }

    #[test]
    fn jumps_remember_where_they_came_from() {
        let mut rom = Rom([(0x100, 0x4EF9)].into());
        let mut t = Tracker::new();
        t.step(0x100, &mut rom);
        t.step(0x400, &mut rom);
        assert_eq!(t.hits()[&0x400].jumped_from, Some(0x100));
    }
}
