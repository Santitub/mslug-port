//! Names of the original routines (labels of the decompilation,
//! `assets/map/labels.tsv`), for reports: where the manual-only mode stopped,
//! which routines are not ported...

use std::sync::OnceLock;

static TSV: &str = include_str!("../../../assets/map/labels.tsv");

fn table() -> &'static Vec<(u32, &'static str)> {
    static T: OnceLock<Vec<(u32, &'static str)>> = OnceLock::new();
    T.get_or_init(|| {
        let mut v: Vec<(u32, &str)> = TSV
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let (a, n) = l.split_once('\t')?;
                Some((u32::from_str_radix(a.trim(), 16).ok()?, n.trim()))
            })
            .collect();
        v.sort_by_key(|&(a, _)| a);
        v
    })
}

/// End of the game's code (fixed P-ROM and bank); beyond it there are no
/// decompilation labels.
const GAME_END: u32 = 0x30_0000;
/// The P-ROM bank: on the CPU from `BANK_CPU`, in the file (and in the
/// decompilation's labels) from `BANK_FILE`. Between the two is RAM.
const BANK_CPU: u32 = 0x20_0000;
const BANK_FILE: u32 = 0x10_0000;
/// Start of the BIOS ROM.
const BIOS_START: u32 = 0xC0_0000;

/// BIOS call vectors (each is a 6-byte `jmp`).
const BIOS_CALLS: [(u32, &str); 15] = [
    (0xC0_0438, "BIOS_SYSTEM_INT1"),
    (0xC0_043E, "BIOS_SYSTEM_INT2"),
    (0xC0_0444, "BIOS_SYSTEM_RETURN"),
    (0xC0_044A, "BIOS_SYSTEM_IO"),
    (0xC0_0450, "BIOS_CREDIT_CHECK"),
    (0xC0_0456, "BIOS_CREDIT_DOWN"),
    (0xC0_045C, "BIOS_READ_CALENDAR"),
    (0xC0_0462, "BIOS_SETUP_CALENDAR"),
    (0xC0_0468, "BIOS_CARD"),
    (0xC0_046E, "BIOS_CARD_ERROR"),
    (0xC0_0474, "BIOS_HOW_TO_PLAY"),
    (0xC0_04C2, "BIOS_FIX_CLEAR"),
    (0xC0_04C8, "BIOS_LSP_1ST"),
    (0xC0_04CE, "BIOS_MESS_OUT"),
    (0xC0_04D4, "BIOS_CONTROLLER_SETUP"),
];

/// Name of a BIOS address: the call vector or, for internal code, `BIOS` (from
/// the start of the ROM).
fn bios(addr: u32) -> (u32, &'static str) {
    BIOS_CALLS
        .iter()
        .copied()
        .find(|&(a, _)| (a..a + 6).contains(&addr))
        .unwrap_or((BIOS_START, "BIOS"))
}

/// Label that contains `addr` (the last one starting at or before it):
/// `(address of the label, name)`. In the BIOS, the call vector or `BIOS`;
/// between the end of the game and the BIOS, none.
pub fn containing(addr: u32) -> Option<(u32, &'static str)> {
    if addr >= BIOS_START {
        return Some(bios(addr));
    }
    if addr >= GAME_END {
        return None;
    }
    if (BANK_FILE..BANK_CPU).contains(&addr) {
        return None;
    }
    // The bank's labels (`$200000+` on the CPU) are in `labels.tsv` with the
    // position in the file (`$100000+`).
    let shift = if addr >= BANK_CPU { BANK_CPU - BANK_FILE } else { 0 };
    let key = addr - shift;
    let t = table();
    let i = t.partition_point(|&(a, _)| a <= key);
    (i > 0)
        .then(|| t[i - 1])
        .filter(|&(a, _)| shift == 0 || a >= BANK_FILE)
        .map(|(a, n)| (a + shift, n))
}

/// `Name+0xNN` (or the address in hex if there is no label).
pub fn describe(addr: u32) -> String {
    match containing(addr) {
        Some((a, n)) if a == addr => n.to_string(),
        Some((a, n)) => format!("{n}+0x{:X}", addr - a),
        None => format!("${addr:06X}"),
    }
}

/// Name without the `_XXXXXX` address suffix.
pub fn short(name: &str) -> &str {
    match name.rsplit_once('_') {
        Some((n, hex)) if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) => n,
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bios_is_not_game_code() {
        assert_eq!(describe(0xC0_044A), "BIOS_SYSTEM_IO");
        assert_eq!(describe(0xC0_0450), "BIOS_CREDIT_CHECK");
        assert_eq!(describe(0xC1_0752), "BIOS+0x10752");
        assert_eq!(describe(0x40_0000), "$400000");
        assert_eq!(describe(0x10_6F4B), "$106F4B");
    }

    #[test]
    fn bank_labels_use_file_offsets() {
        assert_eq!(describe(0x28_DD3C), "SlugRiderMarker_Task_18dd3c");
        assert_eq!(describe(0x28_DD7E), "SlugRiderMarker_Task_18dd3c+0x42");
        assert_eq!(describe(0x03_E0D0), "Results_ColPhaseWait_03e0d0");
    }
}
