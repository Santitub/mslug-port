//! Sprite shrinking: which lines and columns of the drawing are kept.

/// Columns of the tile seen at each width (1 to 16), one per bit; bit 15 is the
/// leftmost one.
const COLUMNS: [u16; 16] = [
    0x0080, 0x0880, 0x0888, 0x2888, 0x288A, 0x2A8A, 0x2AAA, 0xAAAA,
    0xAAEA, 0xBAEA, 0xBAEB, 0xBBEB, 0xBBEF, 0xFBEF, 0xFBFF, 0xFFFF,
];

/// Columns of the tile, in order, for width `shrink` (0 to 15).
pub fn columns(shrink: usize) -> impl Iterator<Item = usize> {
    (0..16).filter(move |&c| COLUMNS[shrink] & 0x8000 >> c != 0)
}

/// Lines (of the 256 of half a strip) seen at height `shrink`, in order; the
/// spare ones at the end are `$FF`.
///
/// Shrinking removes scattered lines: each one has its turn, which is its bits
/// reversed (with `$88` toggled). This is what ROM `000-lo.lo` contains.
pub fn lines(shrink: u8) -> [u8; 256] {
    let mut out = [0xFF; 256];
    let kept = (0..=255u8).filter(|&v| (v ^ 0x88).reverse_bits() <= shrink);
    for (o, v) in out.iter_mut().zip(kept) {
        *o = v;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_one_more_each_step() {
        for s in 0..=255u8 {
            let l = lines(s);
            let n = usize::from(s) + 1;
            assert!(l[..n].windows(2).all(|w| w[0] < w[1]));
            assert!(l[n..].iter().all(|&v| v == 0xFF));
        }
        assert_eq!(lines(0)[0], 0x88);
        for s in 0..16 {
            assert_eq!(columns(s).count(), s + 1);
        }
    }
}
