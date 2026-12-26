//! Cycle cost of 68000 instructions, as counted by the emulator (`neogeo-hw`,
//! the same model the interpreter uses), so that ported routines take
//! exactly as long as the original.
//!
//! To annotate a routine:
//!
//! 1. `python3 tools/cycles/annotate.py ABCDEF` lists the original with the
//!    cost of each instruction (`8 [10]` = 8, or 10 if it branches).
//! 2. In the Rust function, each straight run adds up its instructions with
//!    `m.spend(...)` (or [`spend`]), and each branch what it costs on the path
//!    taken: [`BRANCH_TAKEN`] / [`BRANCH_NOT_TAKEN`], loops with [`dbra`].
//! 3. Whatever the routine calls through the bridge (`m.call`, `call_original`)
//!    is not counted here (the bridge does); the `jsr` that calls it is.
//! 4. `MSLUG_CHECK_CYCLES=1` checks every call against the original (see
//!    `mslug_bridge::cycles`).

use crate::mem::Memory;

/// `Bcc` taken / not taken (any size).
pub const BRANCH_TAKEN: u32 = 10;
pub const BRANCH_NOT_TAKEN: u32 = 8;
/// `bra` (any size).
pub const BRA: u32 = 10;
/// `jsr` (absolute or PC-relative) and `bsr`.
pub const JSR: u32 = 16;
pub const BSR: u32 = 18;
pub const RTS: u32 = 16;
pub const RTE: u32 = 20;
/// Absolute `jmp` (e.g. the BIOS vectors).
pub const JMP_ABS: u32 = 8;
/// `moveq` and register-to-register byte/word operations.
pub const REG_OP: u32 = 4;

/// `dbra`/`dbf` of a loop that runs `n` times (`n` ≥ 1): branches back `n − 1`
/// times, then falls through.
pub const fn dbra(n: u32) -> u32 {
    (n - 1) * 10 + 14
}

/// The `dbra` of iteration `i` (from 0) in a loop of `n`.
pub const fn dbra_step(i: u32, n: u32) -> u32 {
    if i + 1 == n { 14 } else { 10 }
}

/// Register shift or rotate by `n` bits (any size: the emulator does not charge
/// the 2 extra cycles of `.l`).
pub const fn shift(n: u32) -> u32 {
    6 + 2 * n
}

/// Shorthand for [`Memory::spend`].
pub fn spend(m: &mut impl Memory, n: u32) {
    m.spend(n);
}

/// Counts a conditional branch, taken or not, and returns the condition
/// (`if branch(m, c) { ... }`).
pub fn branch(m: &mut impl Memory, taken: bool) -> bool {
    m.spend(if taken { BRANCH_TAKEN } else { BRANCH_NOT_TAKEN });
    taken
}

/// An `if` whose `bcc` skips the body: counts the branch and, if `go`, the body
/// (`cost`). Returns `go`.
pub fn taken(m: &mut impl Memory, go: bool, cost: u32) -> bool {
    let go = !branch(m, !go);
    m.spend(if go { cost } else { 0 });
    go
}
