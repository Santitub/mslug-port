//! Access to the game state.
//!
//! The game does not know where its state lives: it asks a `Memory`, which is
//! the work RAM of the original system. That is what allows checking every
//! function against the ROM.

/// Big-endian byte-addressed memory (like the 68000's RAM).
pub trait Memory {
    fn read_u8(&mut self, addr: u32) -> u8;
    fn write_u8(&mut self, addr: u32, v: u8);

    fn read_u16(&mut self, addr: u32) -> u16 {
        u16::from_be_bytes([self.read_u8(addr), self.read_u8(addr + 1)])
    }
    fn write_u16(&mut self, addr: u32, v: u16) {
        let [h, l] = v.to_be_bytes();
        self.write_u8(addr, h);
        self.write_u8(addr + 1, l);
    }
    fn read_u32(&mut self, addr: u32) -> u32 {
        (u32::from(self.read_u16(addr)) << 16) | u32::from(self.read_u16(addr + 2))
    }
    fn write_u32(&mut self, addr: u32, v: u32) {
        self.write_u16(addr, (v >> 16) as u16);
        self.write_u16(addr + 2, v as u16);
    }

    /// Counts `cycles` CPU cycles for the current routine. Every ported routine
    /// counts the same as the original.
    fn spend(&mut self, _cycles: u32) {}

    /// The original leaves in `d7` the cell of the last tile looked up
    /// (`CollMap_LookupTile_027db2`) and some callers read it; the bridge puts
    /// it in the register.
    fn note_tile(&mut self, _cell: u8) {}

    /// What the original leaves in `d3` and `d4` (value and changed bits): the
    /// collision routines use it as a cell when the point falls below the map.
    /// The bridge puts it in the registers.
    fn note_d3_d4(&mut self, _d3: Option<(u32, u32)>, _d4: Option<(u32, u32)>) {}

    /// What the original leaves in the low words of `d0` and `d1` (and which
    /// bits it changes): the time `soldier::idle` takes depends on their high
    /// bytes.
    fn note_d0_d1(&mut self, _d0: Option<(u16, u16)>, _d1: Option<(u16, u16)>) {}

    /// What the original leaves in `a3` and `a4` after animating and queueing a
    /// sprite: `slug_rider` uses them as contact boxes.
    fn note_a3_a4(&mut self, _a3: Option<u32>, _a4: Option<u32>) {}

    /// Contents of `d3` and `d4` (low words), see [`Self::note_d3_d4`].
    fn d3_d4(&self) -> (u16, u16) {
        (0, 0)
    }

    /// High word of `d5`, which the mask tests look at when the column is one
    /// of those leftovers (bits 16 to 31).
    fn d5_high(&self) -> u32 {
        0
    }

    /// The original restores `d5` with `movem.w`, which sign-extends into the
    /// high word (`$02783A`).
    fn extend_d5(&mut self) {}
}

/// Flat test memory (64 KiB of work RAM at `layout::RAM_BASE`).
#[derive(Clone)]
pub struct TestRam(pub Vec<u8>);

impl Default for TestRam {
    fn default() -> Self {
        Self(vec![0; 0x10000])
    }
}

impl Memory for TestRam {
    fn read_u8(&mut self, addr: u32) -> u8 {
        self.0[(addr - crate::layout::RAM_BASE) as usize]
    }
    fn write_u8(&mut self, addr: u32, v: u8) {
        self.0[(addr - crate::layout::RAM_BASE) as usize] = v;
    }
}

/// Registers used to call an original routine (inputs and results).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Regs {
    pub d: [u32; 8],
    pub a: [u32; 7],
    /// C flag on return (many routines answer yes/no in C).
    pub carry: bool,
}

impl Regs {
    /// Only `a6` (the task / entity the routine works on).
    pub fn with_a6(a6: u32) -> Self {
        let mut r = Self::default();
        r.a[6] = a6;
        r
    }
}

/// The whole machine: memory (RAM, palette, video/sound registers, ROM) and
/// calls to original routines.
pub trait Machine: Memory {
    /// CPU interrupt mask (0 = all allowed).
    fn set_interrupt_mask(&mut self, level: u8);
    fn interrupt_mask(&mut self) -> u8;
    /// Stack pointer (the scheduler saves and restores it around each task).
    fn stack_pointer(&mut self) -> u32;
    fn set_stack_pointer(&mut self, sp: u32);
    /// Register of the current task / entity (`a6` in the original), set by the
    /// scheduler before calling each task.
    fn task_register(&mut self) -> u32;
    fn set_task_register(&mut self, a6: u32);
    /// Current registers, as a base for calling an original routine.
    fn regs(&mut self) -> Regs;
    fn set_regs(&mut self, r: Regs);

    /// Calls the original routine that starts at `routine` (an address from
    /// `layout::routine` or a pointer read from a game table). If it is ported,
    /// the bridge runs the Rust function.
    fn call_original(&mut self, routine: u32, regs: &mut Regs);

    /// Like [`Machine::call_original`] without arguments; returns the C flag.
    fn call(&mut self, routine: u32) -> bool {
        let mut r = self.regs();
        self.call_original(routine, &mut r);
        r.carry
    }

    /// A call to original code has stopped at a routine that is not ported
    /// (`--only-manual`): loops waiting for something from such calls must exit
    /// so as not to hang.
    fn halted(&mut self) -> bool {
        false
    }
}

/// Test machine: 16 MiB of flat memory that records the calls to original
/// routines.
#[derive(Clone)]
pub struct TestMachine {
    pub mem: Vec<u8>,
    pub calls: Vec<u32>,
    pub regs: Regs,
    pub sp: u32,
    pub irq_mask: u8,
}

impl Default for TestMachine {
    fn default() -> Self {
        Self { mem: vec![0; 0x100_0000], calls: Vec::new(), regs: Regs::default(), sp: 0x10_F300, irq_mask: 7 }
    }
}

impl Memory for TestMachine {
    fn read_u8(&mut self, addr: u32) -> u8 {
        self.mem[(addr & 0xFF_FFFF) as usize]
    }
    fn write_u8(&mut self, addr: u32, v: u8) {
        self.mem[(addr & 0xFF_FFFF) as usize] = v;
    }
}

impl Machine for TestMachine {
    fn set_interrupt_mask(&mut self, level: u8) {
        self.irq_mask = level;
    }
    fn interrupt_mask(&mut self) -> u8 {
        self.irq_mask
    }
    fn stack_pointer(&mut self) -> u32 {
        self.sp
    }
    fn set_stack_pointer(&mut self, sp: u32) {
        self.sp = sp;
    }
    fn task_register(&mut self) -> u32 {
        self.regs.a[6]
    }
    fn set_task_register(&mut self, a6: u32) {
        self.regs.a[6] = a6;
    }
    fn regs(&mut self) -> Regs {
        self.regs
    }
    fn set_regs(&mut self, r: Regs) {
        self.regs = r;
    }
    fn call_original(&mut self, routine: u32, _: &mut Regs) {
        self.calls.push(routine);
    }
}

/// How execution goes on after a system routine (boot, interrupt and scheduler
/// routines do not always "return").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Return to the caller (`rts`).
    Return,
    /// End of the interrupt (`rte`).
    ReturnFromInterrupt,
    /// Continue in another routine without returning (`jmp`), e.g. the BIOS.
    Goto(u32),
    /// Call `routine` and, when it returns, continue at `then` (this is how the
    /// scheduler calls each task, which may wait for the vblank).
    Call { routine: u32, then: u32 },
    /// Busy wait: the same routine is called again on the next step while the
    /// rest of the machine moves on (video, interrupts).
    Wait,
}
