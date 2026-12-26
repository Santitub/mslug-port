//! Path of the original sound programs: how long each instruction lasts and
//! where it jumps, read from the user's ROM.
//!
//! Only the stretches the port walks are decoded; the rest is data.

use std::sync::OnceLock;

/// Code of the cartridge's program: start and end of each stretch.
const DRIVER: &[(u16, u16)] = &[
    (0x0000, 0x0006), (0x0008, 0x001E), (0x0030, 0x003B), (0x0066, 0x0069), (0x1E00, 0x2076),
    (0x2096, 0x20B3), (0x20D3, 0x24DE), (0x2515, 0x4AA0), (0x4AA8, 0x4ABC), (0x4AC4, 0x4AD8),
    (0x4AE0, 0x4B84), (0x4C84, 0x57A1),
];

/// Same for the ported routines of the BIOS program.
const BIOS: &[(u16, u16)] = &[
    (0x0000, 0x0004), (0x0008, 0x000B), (0x0010, 0x0013), (0x0038, 0x003C), (0x0066, 0x00BF),
    (0x00D0, 0x01C4), (0x0298, 0x02B6), (0x02E9, 0x0325), (0x087A, 0x0B36), (0x0B66, 0x0BA0),
    (0x0BA1, 0x0C3D), (0x0CFC, 0x0D8B), (0x0E35, 0x11C1), (0x123E, 0x13BA), (0x1533, 0x1545),
    (0x15FC, 0x1603), (0x1611, 0x1813), (0x1816, 0x1886), (0x1A18, 0x1A3A), (0x1BC7, 0x1C04),
    (0x1CB5, 0x1CC0), (0x1E24, 0x1E2E), (0x1E59, 0x1E75), (0x1EB5, 0x20D5), (0x20D6, 0x2414),
    (0x257F, 0x2599), (0x25D1, 0x25F0), (0x26DC, 0x2734), (0x2780, 0x27EF), (0x2814, 0x281C),
    (0x2838, 0x2869), (0x28AA, 0x2A02),
];

/// Instruction packed in 32 bits: bytes (0-2), T-states without jump (3-7) and
/// with jump (8-12), M1 cycles (13-14), unconditional jump (15) and target
/// (16-31).
pub(crate) const fn pack(size: u32, t: u32, taken: u32, m1: u32, always: bool, target: u16) -> u32 {
    size | t << 3 | taken << 8 | m1 << 13 | (always as u32) << 15 | (target as u32) << 16
}

/// Instruction at `pc` of `rom` (0 = outside the ported code). The ROMs are the
/// known ones (`lib.rs` checks them), so each table is made once.
pub(crate) fn at(rom: &[u8], in_bios: bool, pc: u16) -> u32 {
    static TABLES: [OnceLock<Vec<u32>>; 2] = [const { OnceLock::new() }; 2];
    let table = TABLES[in_bios as usize].get_or_init(|| table(rom, if in_bios { BIOS } else { DRIVER }));
    table.get(pc as usize).copied().unwrap_or(0)
}

fn table(rom: &[u8], ranges: &[(u16, u16)]) -> Vec<u32> {
    let mut t = vec![0; 0x5800];
    for &(start, end) in ranges {
        let mut at = start;
        while at < end {
            let v = decode(rom, at);
            t[at as usize] = v;
            at += (v & 7) as u16;
        }
    }
    t
}

fn decode(rom: &[u8], at: u16) -> u32 {
    let b = |i: u16| rom.get(at.wrapping_add(i) as usize).copied().unwrap_or(0);
    let abs = u16::from_le_bytes([b(1), b(2)]);
    let rel = at.wrapping_add(2).wrapping_add(b(1) as i8 as u16);
    // Without jump: size and T-states (one M1 cycle, two with a prefix).
    let one = |size, t| pack(size, t, t, 1, false, 0);
    let two = |size, t| pack(size, t, t, 2, false, 0);
    let op = b(0);
    // Operand `(hl)` in the low or in the middle field of the opcode.
    let (low_hl, mid_hl) = (op & 7 == 6, op >> 3 & 7 == 6);
    match op {
        0x10 => pack(2, 8, 13, 1, false, rel),
        0x18 => pack(2, 12, 12, 1, rel != 0, rel),
        0x20 | 0x28 | 0x30 | 0x38 => pack(2, 7, 12, 1, false, rel),
        0xC3 => pack(3, 10, 10, 1, abs != 0, abs),
        0xCD => pack(3, 17, 17, 1, false, abs),
        0xCB => {
            let hl = b(1) & 7 == 6;
            let bit = b(1) >> 6 == 1;
            two(2, if !hl { 8 } else if bit { 12 } else { 15 })
        }
        0xED => match b(1) {
            0xB0 => pack(2, 16, 21, 2, false, at),
            0xA0..=0xAB => two(2, 16),
            x => match x & 0xC7 {
                0x40 | 0x41 => two(2, 12),
                0x42 => two(2, 15),
                0x43 => two(4, 20),
                0x45 => two(2, 14),
                0x47 => two(2, 9),
                _ => two(2, 8),
            },
        },
        0xDD | 0xFD => match b(1) {
            0x09 | 0x19 | 0x29 | 0x39 => two(2, 15),
            0x21 => two(4, 14),
            0x22 | 0x2A => two(4, 20),
            0x23 | 0x2B => two(2, 10),
            0x34 | 0x35 => two(3, 23),
            0x36 => two(4, 19),
            0xCB => two(4, if b(3) >> 6 == 1 { 20 } else { 23 }),
            0xE1 => two(2, 14),
            0xE3 => two(2, 23),
            0xE5 => two(2, 15),
            x if (0x40..0xC0).contains(&x) && (x & 7 == 6 || (0x70..0x78).contains(&x)) => two(3, 19),
            // `jp (ix)` and the halves of the index registers.
            _ => two(2, 8),
        },
        0x00..=0x3F => match op & 0xF {
            0x1 => one(3, 10),
            0x9 => one(1, 11),
            0x2 | 0xA => match op {
                0x22 | 0x2A => one(3, 16),
                0x32 | 0x3A => one(3, 13),
                _ => one(1, 7),
            },
            0x3 | 0xB => one(1, 6),
            _ if low_hl => one(2, if mid_hl { 10 } else { 7 }),
            0x4 | 0x5 if mid_hl => one(1, 11),
            _ => one(1, 4),
        },
        0x76 => one(1, 4),
        0x40..=0x7F => one(1, if low_hl || mid_hl { 7 } else { 4 }),
        0x80..=0xBF => one(1, if low_hl { 7 } else { 4 }),
        0xC9 => one(1, 10),
        0xD3 | 0xDB => one(2, 11),
        0xE3 => one(1, 19),
        0xD9 | 0xE9 | 0xEB | 0xF3 | 0xFB => one(1, 4),
        0xF9 => one(1, 6),
        _ => match op & 7 {
            0 => pack(1, 5, 11, 1, false, 0),
            1 => one(1, 10),
            2 => pack(3, 10, 10, 1, false, abs),
            4 => pack(3, 10, 17, 1, false, abs),
            5 => one(1, 11),
            6 => one(2, 7),
            _ => pack(1, 11, 11, 1, false, (op & 0x38) as u16),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_each_kind_of_instruction() {
        let of = |code: &[u8]| {
            let v = decode(code, 0);
            (v & 7, v >> 3 & 31, v >> 8 & 31, v >> 13 & 3, v >> 15 & 1, v >> 16)
        };
        assert_eq!(of(&[0x00]), (1, 4, 4, 1, 0, 0));
        assert_eq!(of(&[0x18, 0x05]), (2, 12, 12, 1, 1, 7));
        assert_eq!(of(&[0x20, 0x05]), (2, 7, 12, 1, 0, 7));
        assert_eq!(of(&[0xCC, 0x34, 0x12]), (3, 10, 17, 1, 0, 0x1234));
        assert_eq!(of(&[0xD8]), (1, 5, 11, 1, 0, 0));
        assert_eq!(of(&[0xFF]), (1, 11, 11, 1, 0, 0x38));
        assert_eq!(of(&[0xDD, 0x7E, 0x01]), (3, 19, 19, 2, 0, 0));
        assert_eq!(of(&[0xDD, 0xCB, 0x01, 0x46]), (4, 20, 20, 2, 0, 0));
    }

    /// With a dump of both programs in `MSLUG_FLOW_ROMS=driver,bios`: writes the
    /// tables to `MSLUG_FLOW_OUT`.
    #[test]
    #[ignore]
    fn dump() {
        let roms = std::env::var("MSLUG_FLOW_ROMS").unwrap();
        let out = std::env::var("MSLUG_FLOW_OUT").unwrap();
        for (p, (name, ranges)) in roms.split(',').zip([("drv", DRIVER), ("bios", BIOS)]) {
            let t = table(&std::fs::read(p).unwrap(), ranges);
            let s: String = t.iter().enumerate().filter(|v| *v.1 != 0).map(|(a, v)| format!("{a:04X} {v:X}\n")).collect();
            std::fs::write(format!("{out}/{name}.new"), s).unwrap();
        }
    }
}
