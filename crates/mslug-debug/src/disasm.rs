//! 68000 disassembler.
//!
//! The syntax is that of the decompilation (`move.l a1,(a6)`). PC-relative
//! operands are written with the address they point to.

/// An instruction.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: u32,
    pub words: Vec<u16>,
    pub text: String,
    /// ROM or RAM address it names, to be able to go to it.
    pub target: Option<u32>,
    /// Enters a subroutine (or loops): it can be stepped over.
    pub steps_over: bool,
}

impl Line {
    pub fn next(&self) -> u32 {
        self.at + 2 * self.words.len() as u32
    }
}

const CONDITIONS: [&str; 16] = ["t", "f", "hi", "ls", "cc", "cs", "ne", "eq", "vc", "vs", "pl", "mi", "ge", "lt", "gt", "le"];

struct Reader<'a> {
    read: &'a mut dyn FnMut(u32) -> u16,
    at: u32,
    words: Vec<u16>,
    target: Option<u32>,
}

/// Operand size in bytes.
fn suffix(size: u8) -> &'static str {
    match size {
        1 => ".b",
        2 => ".w",
        _ => ".l",
    }
}

impl Reader<'_> {
    fn pc(&self) -> u32 {
        self.at + 2 * self.words.len() as u32
    }

    fn word(&mut self) -> u16 {
        let pc = self.pc();
        let w = (self.read)(pc);
        self.words.push(w);
        w
    }

    fn long(&mut self) -> u32 {
        let hi = self.word();
        u32::from(hi) << 16 | u32::from(self.word())
    }

    fn immediate(&mut self, size: u8) -> String {
        match size {
            1 => format!("#${:x}", self.word() & 0xFF),
            2 => format!("#${:x}", self.word()),
            _ => {
                let v = self.long();
                if (0x100..0x30_0000).contains(&v) {
                    self.target = Some(v);
                }
                format!("#${v:x}")
            }
        }
    }

    fn index(&mut self, w: u16) -> String {
        let kind = if w & 0x8000 != 0 { 'a' } else { 'd' };
        format!("{kind}{}.{}", w >> 12 & 7, if w & 0x800 != 0 { 'l' } else { 'w' })
    }

    /// Operand of mode `mode` and register `reg`; `allowed` are the modes the
    /// instruction accepts (bits 0 to 6, and from 7 to 11 those of `mode` 7).
    fn ea(&mut self, mode: u16, reg: u16, size: u8, allowed: u16) -> Option<String> {
        let bit = if mode < 7 { mode } else { 7 + reg };
        if bit > 11 || allowed & 1 << bit == 0 || mode == 1 && size == 1 {
            return None;
        }
        Some(match (mode, reg) {
            (0, r) => format!("d{r}"),
            (1, r) => format!("a{r}"),
            (2, r) => format!("(a{r})"),
            (3, r) => format!("(a{r})+"),
            (4, r) => format!("-(a{r})"),
            (5, r) => format!("{}(a{r})", signed(self.word() as i16)),
            (6, r) => {
                let w = self.word();
                let d = if w as u8 == 0 { String::new() } else { signed(i16::from(w as i8)) };
                format!("{d}(a{r},{})", self.index(w))
            }
            (7, 0) => {
                let v = self.word() as i16 as u32 & 0xFF_FFFF;
                self.target = Some(v);
                format!("${v:x}.w")
            }
            (7, 1) => {
                let v = self.long();
                self.target = Some(v & 0xFF_FFFF);
                format!("${v:x}")
            }
            (7, 2) => {
                let base = self.pc();
                let v = base.wrapping_add_signed(i32::from(self.word() as i16));
                self.target = Some(v);
                format!("${v:x}(pc)")
            }
            (7, 3) => {
                let base = self.pc();
                let w = self.word();
                let v = base.wrapping_add_signed(i32::from(w as i8));
                self.target = Some(v);
                format!("${v:x}(pc,{})", self.index(w))
            }
            _ => self.immediate(size),
        })
    }

    fn branch(&mut self, op: u16) -> String {
        let base = self.pc();
        let d = match op as i8 {
            0 => i32::from(self.word() as i16),
            d => i32::from(d),
        };
        let v = base.wrapping_add_signed(d);
        self.target = Some(v);
        format!("${v:x}")
    }
}

fn signed(v: i16) -> String {
    if v < 0 { format!("-${:x}", -i32::from(v)) } else { format!("${v:x}") }
}

/// Register list of `movem`; with `-(aN)` it is reversed.
fn registers(mask: u16, reversed: bool) -> String {
    let mask = if reversed { mask.reverse_bits() } else { mask };
    let mut out = Vec::new();
    for (kind, bits) in [('d', mask & 0xFF), ('a', mask >> 8)] {
        let mut r = 0;
        while r < 8 {
            if bits & 1 << r == 0 {
                r += 1;
                continue;
            }
            let from = r;
            while r < 8 && bits & 1 << r != 0 {
                r += 1;
            }
            out.push(if r - from == 1 { format!("{kind}{from}") } else { format!("{kind}{from}-{kind}{}", r - 1) });
        }
    }
    if out.is_empty() { "#$0".into() } else { out.join("/") }
}

// Sets of modes: 0 dN, 1 aN, 2 (aN), 3 (aN)+, 4 -(aN), 5 d(aN), 6 d(aN,xN), 7
// x.w, 8 x.l, 9 d(pc), 10 d(pc,xN), 11 #x.
const ALL: u16 = 0xFFF;
const DATA: u16 = ALL & !2;
const ALTERABLE: u16 = 0x1FF;
const DATA_ALT: u16 = ALTERABLE & !2;
const MEMORY_ALT: u16 = ALTERABLE & !3;
const CONTROL: u16 = 0x7E4;
const CONTROL_ALT: u16 = 0x1E4;

/// Disassembles what is at `at`; `read` gives the word at an address.
pub fn line(at: u32, read: &mut dyn FnMut(u32) -> u16) -> Line {
    let mut r = Reader { read, at, words: Vec::new(), target: None };
    let op = r.word();
    let text = decode(&mut r, op).unwrap_or_else(|| {
        r.words.truncate(1);
        r.target = None;
        format!("dc.w ${op:04x}")
    });
    // jsr, bsr, trap and dbcc.
    let steps_over = op & 0xFFC0 == 0x4E80 || op & 0xFF00 == 0x6100 || op & 0xFFF0 == 0x4E40 || op & 0xF0F8 == 0x50C8;
    Line { at, words: r.words, text, target: r.target, steps_over }
}

fn decode(r: &mut Reader, op: u16) -> Option<String> {
    let (mode, reg, x) = (op >> 3 & 7, op & 7, op >> 9 & 7);
    let size = match op >> 6 & 3 {
        0 => 1,
        1 => 2,
        2 => 4,
        _ => 0,
    };
    let sz = suffix(size);
    Some(match op >> 12 {
        0 => return bits_and_immediates(r, op),
        1..=3 => {
            let size = [1, 4, 2][usize::from(op >> 12) - 1];
            let sz = suffix(size);
            let from = r.ea(mode, reg, size, ALL)?;
            let to_mode = op >> 6 & 7;
            if to_mode == 1 && size != 1 {
                return Some(format!("movea{sz} {from},a{x}"));
            }
            let to = r.ea(to_mode, x, size, DATA_ALT)?;
            format!("move{sz} {from},{to}")
        }
        4 => return miscellaneous(r, op),
        5 => {
            let cc = CONDITIONS[usize::from(op >> 8 & 0xF)];
            if size == 0 {
                if mode == 1 {
                    let to = r.branch(0);
                    format!("db{} d{reg},{to}", if cc == "f" { "ra" } else { cc })
                } else {
                    format!("s{cc} {}", r.ea(mode, reg, 1, DATA_ALT)?)
                }
            } else {
                let n = if x == 0 { 8 } else { x };
                let name = if op & 0x100 != 0 { "subq" } else { "addq" };
                format!("{name}{sz} #${n:x},{}", r.ea(mode, reg, size, ALTERABLE)?)
            }
        }
        6 => {
            let name = match op >> 8 & 0xF {
                0 => "bra".to_string(),
                1 => "bsr".to_string(),
                c => format!("b{}", CONDITIONS[usize::from(c)]),
            };
            // `$FF` would be 32-bit, which the 68000 does not have.
            let short = if op & 0xFF == 0 { ".w" } else { ".b" };
            format!("{name}{short} {}", r.branch(op))
        }
        7 if op & 0x100 == 0 => format!("moveq #${:x},d{x}", op & 0xFF),
        8 | 0xC if op >> 6 & 3 == 3 => {
            let name = match (op >> 12, op & 0x100 != 0) {
                (8, false) => "divu",
                (8, true) => "divs",
                (_, false) => "mulu",
                _ => "muls",
            };
            format!("{name}.w {},d{x}", r.ea(mode, reg, 2, DATA)?)
        }
        8 | 0xC if op & 0x1F0 == 0x100 => {
            let name = if op >> 12 == 8 { "sbcd" } else { "abcd" };
            pair(name, "", op)
        }
        0xC if matches!(op & 0x1F8, 0x140 | 0x148 | 0x188) => match op & 0x1F8 {
            0x140 => format!("exg d{x},d{reg}"),
            0x148 => format!("exg a{x},a{reg}"),
            _ => format!("exg d{x},a{reg}"),
        },
        8 | 0xC => {
            let name = if op >> 12 == 8 { "or" } else { "and" };
            if op & 0x100 != 0 {
                format!("{name}{sz} d{x},{}", r.ea(mode, reg, size, MEMORY_ALT)?)
            } else {
                format!("{name}{sz} {},d{x}", r.ea(mode, reg, size, DATA)?)
            }
        }
        9 | 0xD => {
            let name = if op >> 12 == 9 { "sub" } else { "add" };
            if size == 0 {
                let size = if op & 0x100 != 0 { 4 } else { 2 };
                format!("{name}a{} {},a{x}", suffix(size), r.ea(mode, reg, size, ALL)?)
            } else if op & 0x130 == 0x100 {
                pair(&format!("{name}x"), sz, op)
            } else if op & 0x100 != 0 {
                format!("{name}{sz} d{x},{}", r.ea(mode, reg, size, MEMORY_ALT)?)
            } else {
                format!("{name}{sz} {},d{x}", r.ea(mode, reg, size, ALL)?)
            }
        }
        0xB => {
            if size == 0 {
                let size = if op & 0x100 != 0 { 4 } else { 2 };
                format!("cmpa{} {},a{x}", suffix(size), r.ea(mode, reg, size, ALL)?)
            } else if op & 0x100 == 0 {
                format!("cmp{sz} {},d{x}", r.ea(mode, reg, size, ALL)?)
            } else if mode == 1 {
                format!("cmpm{sz} (a{reg})+,(a{x})+")
            } else {
                format!("eor{sz} d{x},{}", r.ea(mode, reg, size, DATA_ALT)?)
            }
        }
        0xE => {
            const NAMES: [&str; 4] = ["as", "ls", "rox", "ro"];
            let way = if op & 0x100 != 0 { 'l' } else { 'r' };
            if size == 0 {
                if op & 0x800 != 0 {
                    return None;
                }
                format!("{}{way}.w {}", NAMES[usize::from(op >> 9 & 3)], r.ea(mode, reg, 2, MEMORY_ALT)?)
            } else {
                let by = if op & 0x20 != 0 { format!("d{x}") } else { format!("#${:x}", if x == 0 { 8 } else { x }) };
                format!("{}{way}{sz} {by},d{reg}", NAMES[usize::from(op >> 3 & 3)])
            }
        }
        _ => return None,
    })
}

/// `abcd`, `sbcd`, `addx` and `subx`: between registers or with `-(aN)`.
fn pair(name: &str, sz: &str, op: u16) -> String {
    let (x, y) = (op >> 9 & 7, op & 7);
    if op & 8 != 0 { format!("{name}{sz} -(a{y}),-(a{x})") } else { format!("{name}{sz} d{y},d{x}") }
}

fn bits_and_immediates(r: &mut Reader, op: u16) -> Option<String> {
    const BITS: [&str; 4] = ["btst", "bchg", "bclr", "bset"];
    let (mode, reg, x) = (op >> 3 & 7, op & 7, op >> 9 & 7);
    let which = usize::from(op >> 6 & 3);
    if op & 0x100 != 0 {
        if mode == 1 {
            let at = format!("{}(a{reg})", signed(r.word() as i16));
            let sz = if op & 0x40 != 0 { ".l" } else { ".w" };
            return Some(if op & 0x80 != 0 { format!("movep{sz} d{x},{at}") } else { format!("movep{sz} {at},d{x}") });
        }
        return Some(format!("{} d{x},{}", BITS[which], r.ea(mode, reg, 1, if which == 0 { DATA } else { DATA_ALT })?));
    }
    if x == 4 {
        let n = r.word() & 0xFF;
        let allowed = if which == 0 { DATA & !0x800 } else { DATA_ALT };
        return Some(format!("{} #${n:x},{}", BITS[which], r.ea(mode, reg, 1, allowed)?));
    }
    let name = ["ori", "andi", "subi", "addi", "", "eori", "cmpi"].get(usize::from(x))?;
    let size = [1, 2, 4].get(which).copied()?;
    if op & 0x3F == 0x3C && matches!(x, 0 | 1 | 5) && size != 4 {
        let v = r.immediate(size);
        return Some(format!("{name}{} {v},{}", suffix(size), if size == 1 { "ccr" } else { "sr" }));
    }
    let v = r.immediate(size);
    Some(format!("{name}{} {v},{}", suffix(size), r.ea(mode, reg, size, DATA_ALT)?))
}

fn miscellaneous(r: &mut Reader, op: u16) -> Option<String> {
    let (mode, reg, x) = (op >> 3 & 7, op & 7, op >> 9 & 7);
    let which = op >> 6 & 7;
    match op {
        0x4AFC => return Some("illegal".into()),
        0x4E70 => return Some("reset".into()),
        0x4E71 => return Some("nop".into()),
        0x4E72 => return Some(format!("stop {}", r.immediate(2))),
        0x4E73 => return Some("rte".into()),
        0x4E75 => return Some("rts".into()),
        0x4E76 => return Some("trapv".into()),
        0x4E77 => return Some("rtr".into()),
        _ => {}
    }
    match which {
        7 => return Some(format!("lea.l {},a{x}", r.ea(mode, reg, 4, CONTROL)?)),
        6 => return Some(format!("chk.w {},d{x}", r.ea(mode, reg, 2, DATA)?)),
        4 | 5 => return None,
        _ => {}
    }
    let size = [1, 2, 4].get(usize::from(which)).copied();
    Some(match (x, size) {
        (0, None) => format!("move.w sr,{}", r.ea(mode, reg, 2, DATA_ALT)?),
        (2, None) => format!("move.w {},ccr", r.ea(mode, reg, 2, DATA)?),
        (3, None) => format!("move.w {},sr", r.ea(mode, reg, 2, DATA)?),
        (0..=3, Some(s)) => format!("{}{} {}", ["negx", "clr", "neg", "not"][usize::from(x)], suffix(s), r.ea(mode, reg, s, DATA_ALT)?),
        (4, _) => match (which, mode) {
            (0, _) => format!("nbcd.b {}", r.ea(mode, reg, 1, DATA_ALT)?),
            (1, 0) => format!("swap d{reg}"),
            (1, _) => format!("pea.l {}", r.ea(mode, reg, 4, CONTROL)?),
            (2, 0) => format!("ext.w d{reg}"),
            (3, 0) => format!("ext.l d{reg}"),
            _ => {
                let mask = r.word();
                let sz = if which == 2 { ".w" } else { ".l" };
                format!("movem{sz} {},{}", registers(mask, mode == 4), r.ea(mode, reg, 2, CONTROL_ALT | 0x10)?)
            }
        },
        (5, None) => format!("tas.b {}", r.ea(mode, reg, 1, DATA_ALT)?),
        (5, Some(s)) => format!("tst{} {}", suffix(s), r.ea(mode, reg, s, DATA_ALT)?),
        (6, _) if which >= 2 => {
            let mask = r.word();
            let sz = if which == 2 { ".w" } else { ".l" };
            format!("movem{sz} {},{}", r.ea(mode, reg, 2, CONTROL | 8)?, registers(mask, false))
        }
        (7, _) => match (which, mode) {
            (1, 0 | 1) => format!("trap #${:x}", op & 0xF),
            (1, 2) => {
                let d = signed(r.word() as i16);
                format!("link.w a{reg},#{d}")
            }
            (1, 3) => format!("unlk a{reg}"),
            (1, 4) => format!("move.l a{reg},usp"),
            (1, 5) => format!("move.l usp,a{reg}"),
            (2, _) => format!("jsr {}", r.ea(mode, reg, 4, CONTROL)?),
            (3, _) => format!("jmp {}", r.ea(mode, reg, 4, CONTROL)?),
            _ => return None,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dis(words: &[u16]) -> Line {
        line(0x1000, &mut |a| words.get(((a - 0x1000) / 2) as usize).copied().unwrap_or(0))
    }

    #[test]
    fn samples() {
        for (words, text) in [
            (&[0x2C89][..], "move.l a1,(a6)"),
            (&[0x4EB9, 0x0003, 0x4704], "jsr $34704"),
            (&[0x48E7, 0xC0C0], "movem.l d0-d1/a0-a1,-(a7)"),
            (&[0x3D7C, 0xFFFF, 0x0066], "move.w #$ffff,$66(a6)"),
            (&[0x67FE], "beq.b $1000"),
            (&[0x43FA, 0x0010], "lea.l $1012(pc),a1"),
            (&[0x4E75], "rts"),
            (&[0xFFFF], "dc.w $ffff"),
        ] {
            let l = dis(words);
            assert_eq!(l.text, text);
            assert_eq!(l.words, words);
        }
        assert_eq!(dis(&[0x4EB9, 0x0003, 0x4704]).target, Some(0x3_4704));
        assert!(dis(&[0x4EB9, 0x0003, 0x4704]).steps_over);
    }

    /// Dumps the disassembly of some addresses, for
    /// `tools/port/check_disasm.py`: `MSLUG_DISASM="prom addresses output"`.
    #[test]
    #[ignore = "run by tools/port/check_disasm.py"]
    fn dump() {
        let v = std::env::var("MSLUG_DISASM").unwrap();
        let [rom, list, out] = v.split_whitespace().collect::<Vec<_>>()[..] else { panic!() };
        let rom = std::fs::read(rom).unwrap();
        let file = |a: u32| if a >= 0x20_0000 { a - 0x10_0000 } else { a } as usize;
        let mut text = String::new();
        for a in std::fs::read_to_string(list).unwrap().lines() {
            let a = u32::from_str_radix(a, 16).unwrap();
            let l = line(a, &mut |a| rom.get(file(a)..file(a) + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]])));
            text += &format!("{a:06X}\t{}\t{}\n", 2 * l.words.len(), l.text);
        }
        std::fs::write(out, text).unwrap();
    }
}
