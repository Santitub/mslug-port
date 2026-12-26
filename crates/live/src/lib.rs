//! Live timing: the hardware advances **while** a hand-written routine runs,
//! not when it ends.
//!
//! A ported routine is a single Rust call. With the plain scheme
//! (`Program::run_frame`) its time is given to the hardware once it is over, so
//! the vblank interrupt never catches it halfway. Here each `m.spend(n)` runs
//! the video, the Z80 and the YM2610 for those `n` cycles at that moment, and
//! the bridge serves whatever interrupt fires.
//!
//! The frame may end with the routine halfway, and control must go back to
//! whoever presents it. That is why the CPU runs in its own thread, which stays
//! stopped at that point until the next frame ([`Worker`]). The two threads
//! never run at once: one always waits for the other.

pub mod unported;

use neogeo_hw::System;
use std::cell::Cell;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, Sender};

/// Hardware cycles given at a time (the length of a long 68000 instruction):
/// this way the YM2610 timers are on time.
const CHUNK: u64 = 32;

/// What the CPU thread receives to do a frame.
#[derive(Clone, Copy)]
struct Resume {
    /// Owner of the machine: it cannot change with a routine halfway.
    owner: usize,
    /// What `step` receives; it may be another one on each frame.
    ctx: usize,
    sys: usize,
    /// CPU cycles of the frame and CPU speed.
    frame: u64,
    speed: u64,
}

/// What it returns at the end of the frame.
#[derive(Clone, Copy, Default)]
struct Yield {
    /// The CPU was left inside a routine.
    busy: bool,
    /// Cycles of the last step still to be given.
    owed: u64,
    /// Cycles left in the frame (if `step` stopped it).
    left: u64,
    /// Remainder of dividing by the speed.
    rest: u64,
    master_cycles: u64,
}

struct Clock {
    now: Cell<Resume>,
    /// CPU cycles left in the frame.
    left: Cell<u64>,
    /// Remainder of dividing by the speed.
    rest: Cell<u64>,
    /// Cycles already given to the hardware in the current step.
    advanced: Cell<u64>,
    in_step: Cell<bool>,
    to_main: Sender<Yield>,
    from_main: Receiver<Resume>,
}

thread_local! {
    /// Clock of the CPU thread (null in the other threads and while paused).
    static CLOCK: Cell<*const Clock> = const { Cell::new(std::ptr::null()) };
}

/// Signal to unwind the thread when nobody waits for it any more.
struct Abandoned;

impl Clock {
    fn wait(&self) {
        match self.from_main.recv() {
            Ok(r) => {
                let old = self.now.get();
                assert!(!self.in_step.get() || (old.owner, old.sys) == (r.owner, r.sys), "the machine was moved with a routine halfway");
                self.now.set(r);
                self.left.set(r.frame);
            }
            Err(_) => resume_unwind(Box::new(Abandoned)),
        }
    }

    /// Gives up to `cycles` CPU cycles to the hardware. Stops earlier if an
    /// interrupt the CPU accepts fires; returns the ones missing.
    fn run(&self, mut cycles: u64) -> u64 {
        while cycles > 0 {
            if self.left.get() == 0 {
                self.end_frame(cycles);
            }
            let r = self.now.get();
            let c = cycles.min(CHUNK * r.speed).min(self.left.get());
            let t = self.rest.get() + c;
            self.rest.set(t % r.speed);
            // SAFETY: `sys` is the machine that `Worker::frame` holds
            // exclusively while it waits for this thread.
            let sys = unsafe { &mut *(r.sys as *mut System) };
            let hw = t / r.speed;
            if hw > 0 {
                sys.post_cpu(hw as u32);
            }
            cycles -= c;
            self.left.set(self.left.get() - c);
            self.advanced.set(self.advanced.get() + c);
            if sys.m68k.pending_irq > 0 {
                break;
            }
        }
        cycles
    }

    fn end_frame(&self, owed: u64) {
        // SAFETY: as in `run`.
        let sys = unsafe { &*(self.now.get().sys as *const System) };
        let y = Yield { busy: self.in_step.get(), owed, left: self.left.get(), rest: self.rest.get(), master_cycles: sys.master_cycles };
        if self.to_main.send(y).is_err() {
            resume_unwind(Box::new(Abandoned));
        }
        self.wait();
    }
}

fn with<R>(f: impl FnOnce(&Clock) -> R) -> Option<R> {
    let p = CLOCK.get();
    // SAFETY: points to the `Clock` of the thread function, which outlives
    // any call made from it.
    (!p.is_null()).then(|| f(unsafe { &*p }))
}

/// Does the hardware advance live in this thread?
pub fn active() -> bool {
    !CLOCK.get().is_null()
}

/// Gives `cycles` cycles to the hardware; returns the ones missing if it stops
/// for a pending interrupt (serve it and go on). One or more frames may end on
/// the way.
///
/// It touches the CPU and the bus of the current machine through another
/// pointer: not `inline`, so that the caller reads them again.
#[inline(never)]
pub fn run(cycles: u64) -> u64 {
    with(|c| c.run(cycles)).unwrap_or(0)
}

/// Cycles already given in the current step.
pub fn advanced() -> u64 {
    with(|c| c.advanced.get()).unwrap_or(0)
}

/// Gives whatever is missing so that `total` cycles have been given since
/// `from` ([`advanced`]), without serving interrupts (they stay pending).
pub fn settle(from: u64, total: u64) {
    let mut left = total.saturating_sub(advanced() - from);
    while left > 0 && active() {
        left = run(left);
    }
}

/// Runs `f` without its time counting in the current step (the interrupt that
/// falls halfway through a routine).
pub fn aside<R>(f: impl FnOnce() -> R) -> R {
    let before = advanced();
    let r = f();
    with(|c| c.advanced.set(before));
    r
}

/// Runs `f` with the hardware stopped (checks on copies).
pub fn paused<R>(f: impl FnOnce() -> R) -> R {
    let p = CLOCK.replace(std::ptr::null());
    let r = f();
    CLOCK.set(p);
    r
}

/// The CPU thread.
pub struct Worker {
    /// `None` only when dropping it.
    to: Option<Sender<Resume>>,
    thread: Option<std::thread::JoinHandle<()>>,
    from: Receiver<Yield>,
    last: Yield,
    started: bool,
}

impl Worker {
    /// `step(ctx, sys)` runs a CPU step and returns its cycles, or `None` to
    /// stop the frame there without having done anything; `ctx` and `sys` are
    /// the pointers given to [`Worker::frame`]. Starts with `owed` cycles to
    /// give to the hardware and remainder `rest`.
    pub fn new(rest: u64, owed: u64, step: unsafe fn(usize, *mut System) -> Option<u64>) -> Self {
        let (to, from_main) = channel();
        let (to_main, from) = channel();
        let body = move || {
            let clock = Clock {
                now: Cell::new(Resume { owner: 0, ctx: 0, sys: 0, frame: 0, speed: 1 }),
                left: Cell::new(0),
                rest: Cell::new(rest),
                advanced: Cell::new(0),
                in_step: Cell::new(false),
                to_main,
                from_main,
            };
            let r = catch_unwind(AssertUnwindSafe(|| {
                clock.wait();
                CLOCK.set(&clock);
                settle(0, owed);
                loop {
                    // The frame ends here if nothing is left of it.
                    if clock.left.get() == 0 {
                        clock.end_frame(0);
                    }
                    let r = clock.now.get();
                    clock.advanced.set(0);
                    clock.in_step.set(true);
                    // SAFETY: see `Worker::frame`.
                    let used = unsafe { step(r.ctx, r.sys as *mut System) };
                    clock.in_step.set(false);
                    match used {
                        Some(used) => settle(0, used),
                        None => clock.end_frame(0),
                    }
                }
            }));
            CLOCK.set(std::ptr::null());
            let Err(e) = r;
            if !e.is::<Abandoned>() {
                resume_unwind(e);
            }
        };
        let thread = std::thread::Builder::new().name("m68k".into()).stack_size(16 << 20).spawn(body).expect("CPU thread");
        Self { to: Some(to), thread: Some(thread), from, last: Yield { rest, owed, ..Yield::default() }, started: false }
    }

    /// Was the CPU left inside a routine? Then the state of `sys` is not enough
    /// to go on (it can be neither copied nor saved).
    pub fn busy(&self) -> bool {
        self.last.busy
    }

    /// Cycles of the last step that were left to give.
    pub fn owed(&self) -> u64 {
        self.last.owed
    }

    /// Cycles of the last frame left to do (if it stopped earlier).
    pub fn left(&self) -> u64 {
        self.last.left
    }

    /// Remainder of dividing by the speed.
    pub fn rest(&self) -> u64 {
        self.last.rest
    }

    /// Is `sys` the same machine, just as it was left? (if not, the caller has
    /// changed it and this thread is no longer valid).
    pub fn matches(&self, sys: &System) -> bool {
        !self.started || self.last.master_cycles == sys.master_cycles
    }

    /// A frame (or what is left of it) of `frame` CPU cycles.
    ///
    /// # Safety
    /// `ctx` must be what `step` expects and be valid during the call. `owner`
    /// (the address of whatever `step` uses with a routine halfway) and `sys`
    /// must stay in place until [`Worker::busy`] is false or the thread is
    /// dropped.
    pub unsafe fn frame(&mut self, owner: usize, ctx: usize, sys: *mut System, frame: u64, speed: u32) {
        self.started = true;
        let r = Resume { owner, ctx, sys: sys as usize, frame, speed: u64::from(speed) };
        self.to.as_ref().expect("thread dropped").send(r).expect("the CPU thread has died");
        self.last = self.from.recv().expect("the CPU thread has failed (see the error above)");
    }
}

/// Waits for the thread to unwind: this way nobody uses the machine afterwards.
impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.to.take());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A routine that lasts two and a half frames and counts its time in
    /// pieces.
    unsafe fn long_step(ctx: usize, _: *mut System) -> Option<u64> {
        for _ in 0..250 {
            let mut left = 10;
            while left > 0 {
                left = run(left);
            }
            unsafe { *(ctx as *mut u32) += 1 };
        }
        Some(2_500)
    }

    #[test]
    fn a_long_routine_spans_frames() {
        let mut sys = System::new(neogeo_hw::SystemConfig::default());
        let mut done = 0u32;
        let ctx = std::ptr::from_mut(&mut done) as usize;
        let mut w = Worker::new(0, 0, long_step);
        let mut seen = Vec::new();
        for _ in 0..5 {
            let before = sys.master_cycles;
            // SAFETY: `done` and `sys` live and do not move during the whole test.
            unsafe { w.frame(ctx, ctx, &mut sys, 1_000, 1) };
            assert_eq!(sys.master_cycles - before, 1_000);
            seen.push((unsafe { *(ctx as *const u32) }, w.busy()));
        }
        // After 5 frames, two whole routines.
        assert_eq!(seen.iter().map(|s| s.0).collect::<Vec<_>>(), [100, 200, 300, 400, 500]);
        assert!(seen[0].1 && !seen[4].1);
    }

    /// What was left to give is given before the first step.
    #[test]
    fn owed_cycles_come_first() {
        let mut sys = System::new(neogeo_hw::SystemConfig::default());
        let mut done = 0u32;
        let ctx = std::ptr::from_mut(&mut done) as usize;
        let mut w = Worker::new(0, 1_500, long_step);
        // SAFETY: as above.
        unsafe { w.frame(ctx, ctx, &mut sys, 1_000, 1) };
        assert_eq!((unsafe { *(ctx as *const u32) }, w.busy(), w.owed()), (0, false, 500));
        unsafe { w.frame(ctx, ctx, &mut sys, 1_000, 1) };
        assert_eq!((unsafe { *(ctx as *const u32) }, w.busy()), (50, true));
    }
}
