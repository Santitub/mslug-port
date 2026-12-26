//! Port: table of native functions.
//!
//! Each function ported to Rust is registered with the entry address of the
//! original 68000 routine. When the PC reaches that address, `Cpu::step` calls
//! the Rust function instead of running the ROM instructions.
//!
//! 1:1 contract (verified by the differential mode of `mslug`): on return,
//! registers D0-D7/A0-A7, SR (including X N Z V C), PC, memory and cycles used
//! are exactly those the 68000 code would have produced.

use crate::cpu::m68k::{Bus, Cpu};
use std::collections::HashMap;

/// Common fields of the entity.
pub type NativeFn = fn(&mut Cpu, &mut DynBus) -> u32;
/// Bus seen by the native functions.
pub type DynBus<'a> = &'a mut dyn Bus;

#[derive(Default)]
pub struct NativeTable {
    map: HashMap<u32, NativeFn>,
}

impl NativeTable {
    pub fn new() -> Self { Self::default() }
    pub fn insert(&mut self, addr: u32, f: NativeFn) { self.map.insert(addr, f); }
    pub fn remove(&mut self, addr: u32) { self.map.remove(&addr); }
    #[inline]
    pub fn get(&self, addr: u32) -> Option<NativeFn> { self.map.get(&addr).copied() }
    pub fn len(&self) -> usize { self.map.len() }
    pub fn is_empty(&self) -> bool { self.map.is_empty() }
    pub fn addrs_unsorted(&self) -> impl Iterator<Item = &u32> { self.map.keys() }
    pub fn addrs(&self) -> Vec<u32> { let mut v: Vec<u32> = self.map.keys().copied().collect(); v.sort(); v }
}

/// `dyn Bus` is also a `Bus` (so that native functions reuse the generic
/// helpers of the CPU).
impl Bus for &mut dyn Bus {
    fn read8(&mut self, addr: u32) -> u8 { (**self).read8(addr) }
    fn read16(&mut self, addr: u32) -> u16 { (**self).read16(addr) }
    fn read32(&mut self, addr: u32) -> u32 { (**self).read32(addr) }
    fn write8(&mut self, addr: u32, v: u8) { (**self).write8(addr, v) }
    fn write16(&mut self, addr: u32, v: u16) { (**self).write16(addr, v) }
    fn write32(&mut self, addr: u32, v: u32) { (**self).write32(addr, v) }
}

impl std::fmt::Debug for NativeTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NativeTable({} functions)", self.map.len())
    }
}
