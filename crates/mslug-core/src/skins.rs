//! Marco and Tarma at rest, drawn with the graphics and palettes of the
//! player's ROM (the repository only holds the tile numbers and the positions).
//! Used by the character selection and the frames.
//!
//! Each one is six 16×16 tiles: two for the legs (shared) and, on top, four for
//! the torso that change with the breathing (four poses back and forth). Taken
//! from the sprite list of a two-player game (`examples/skins_probe.rs`).

use mslug_game::layout::sprites::LOW_LIST_DATA;
use mslug_game::tweaks::PLAYER_GFX;
use neogeo_hw::video::sprite_tile_pixel;
use neogeo_hw::System;

/// Size of a soldier's picture.
pub const W: usize = 37;
pub const H: usize = 38;
/// Breathing poses and the order in which they are seen.
pub const POSES: usize = 4;
const CYCLE: [usize; 6] = [0, 1, 2, 3, 2, 1];
/// Seconds of each pose.
const POSE_SECS: f32 = 0.13;

/// Margin to the left of the torso (the legs stick out 5 pixels).
const TORSO_X: usize = 5;
/// Legs: (x, y, tile).
const LEGS: [(usize, usize, u32); 2] = [(0, 22, 0x1_2C0F), (16, 22, 0x1_2C10)];
/// Each ROM palette is 16 colours of four bytes: 5-bit red, green and blue and
/// a padding one.
const PALETTE_LEN: usize = 64;

/// Torso tiles of character `who` in pose `k`, by rows.
fn torso(who: u8, k: u32) -> [u32; 4] {
    let m = 0x1_2BFF + 4 * k;
    if who == 0 {
        [m, m + 2, m + 1, m + 3]
    } else {
        let t = 0x1_37C8 + 2 * k;
        [t, t + 1, m + 1, m + 3]
    }
}

/// Pose due `secs` seconds after starting.
pub fn pose_at(secs: f32) -> usize {
    CYCLE[(secs.max(0.0) / POSE_SECS) as usize % CYCLE.len()]
}

/// Look of the soldiers on the bars and in the multiplayer selection (in the
/// game they are always the game's own).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Style {
    /// Just as the game draws them.
    #[default]
    Classic,
    /// Christmas: red and white clothes and hat (see [`christmas`]).
    Christmas,
}

impl Style {
    pub const ALL: [Style; 2] = [Style::Classic, Style::Christmas];

    /// Name in the preferences file.
    pub fn key(self) -> &'static str {
        match self {
            Style::Classic => "classic",
            Style::Christmas => "christmas",
        }
    }

    pub fn from_key(k: &str) -> Option<Style> {
        Style::ALL.into_iter().find(|s| s.key() == k)
    }

    /// Index in [`Style::ALL`] (for Android).
    pub fn index(self) -> usize {
        Style::ALL.iter().position(|&s| s == self).unwrap_or(0)
    }

    pub fn from_index(i: i32) -> Style {
        Style::ALL.get(i.max(0) as usize).copied().unwrap_or_default()
    }
}

/// Palette of soldier `who` in the ROM, in 8-bit RGB.
pub fn palette(sys: &System, who: u8) -> Option<[[u8; 3]; 16]> {
    let at = LOW_LIST_DATA as usize + usize::from(PLAYER_GFX[0][usize::from(who.min(1))]) * PALETTE_LEN;
    let pal = sys.bus.p_rom.get(at..at + PALETTE_LEN)?;
    Some(std::array::from_fn(|i| {
        let c = &pal[i * 4..][..3];
        [c[0], c[1], c[2]].map(|v| (v & 31) << 3 | (v & 31) >> 2)
    }))
}

/// Palette index of each pixel (0 = transparent) of `who` in pose `pose`, by
/// rows.
pub fn indices(sys: &System, who: u8, pose: usize) -> Vec<[u8; W]> {
    let mut out = vec![[0u8; W]; H];
    let mut tile = |x0: usize, y0: usize, no: u32| {
        for y in 0..16 {
            for x in 0..16 {
                let i = sprite_tile_pixel(&sys.c_roms, no, x as u8, y as u8);
                if i != 0 && y0 + y < H && x0 + x < W {
                    out[y0 + y][x0 + x] = i;
                }
            }
        }
    };
    for (x, y, no) in LEGS {
        tile(x, y, no);
    }
    for (n, no) in torso(who.min(1), (pose % POSES) as u32).into_iter().enumerate() {
        tile(TORSO_X + n % 2 * 16, n / 2 * 16, no);
    }
    out
}

/// RGBA picture ([`W`]×[`H`], transparent background) of `who` (0 Marco, 1
/// Tarma) in pose `pose`. `None` if the ROM does not have those graphics.
pub fn render(sys: &System, who: u8, pose: usize) -> Option<Vec<u8>> {
    render_style(sys, who, pose, Style::Classic)
}

/// Like [`render`], with look `style`.
pub fn render_style(sys: &System, who: u8, pose: usize, style: Style) -> Option<Vec<u8>> {
    let who = who.min(1);
    let pal = palette(sys, who)?;
    let px = indices(sys, who, pose);
    if px.iter().all(|r| r.iter().all(|&i| i == 0)) {
        return None;
    }
    let mut out = vec![0u8; W * H * 4];
    for (y, row) in px.iter().enumerate() {
        for (x, &i) in row.iter().enumerate() {
            let c = match style {
                Style::Classic => (i != 0).then(|| pal[usize::from(i)]),
                Style::Christmas => christmas::pixel(x, y, i, &pal),
            };
            if let Some([r, g, b]) = c {
                out[(y * W + x) * 4..][..4].copy_from_slice(&[r, g, b, 255]);
            }
        }
    }
    Some(out)
}

pub mod christmas {
    //! Christmas variant: red Santa suit, black boots with a white edge and a
    //! hat drawn here. It is only new colours over the ROM's graphics plus the
    //! hat: nothing of those graphics is in the repository.

    /// Colores propios.
    const RED: [[u8; 3]; 3] = [[236, 56, 52], [188, 22, 34], [116, 6, 22]];
    const BOOT: [[u8; 3]; 3] = [[82, 78, 88], [44, 42, 50], [24, 22, 28]];
    const FUR: [u8; 3] = [250, 250, 246];
    const FUR_SHADE: [u8; 3] = [196, 200, 216];
    const OUTLINE: [u8; 3] = [16, 16, 8];

    /// Hat: rows from the top, columns from `HAT_X`. `o` outline, `R`/`r`/`d`
    /// red from light to dark, `W`/`w` white fur and its shadow; `.` leaves
    /// whatever was underneath.
    const HAT_X: usize = 7;
    const HAT: [&str; 7] = [
        "........ooooooo.....",
        ".....oooRRRRrrro....",
        "...oorrRRRRRrrrrdo..",
        ".ooddoWWWWWWWWWWWWWo",
        "oWWooowwwwwwwwwwwwwo",
        "owwo................",
        ".oo.................",
    ];
    /// Rows of hair covered by the hat (from column `HAIR_X`).
    const HAIR_ROWS: usize = 3;
    const HAIR_X: usize = 13;

    /// Indices of the game's palette: khaki (trousers and boots) and vest.
    const KHAKI: [u8; 3] = [4, 5, 6];
    const VEST: [u8; 2] = [12, 13];

    /// Is it the rifle? (what lies to the right of the hands).
    fn gun(x: usize, y: usize) -> bool {
        (18..=29).contains(&y) && x >= 24 || (20..=25).contains(&y) && (16..=23).contains(&x)
    }

    /// Colour of pixel (`x`, `y`) with index `i` of the game's palette `pal`;
    /// `None` if transparent.
    pub fn pixel(x: usize, y: usize, i: u8, pal: &[[u8; 3]; 16]) -> Option<[u8; 3]> {
        if let Some(c) = HAT.get(y).and_then(|r| r.as_bytes().get(x.wrapping_sub(HAT_X))).filter(|&&c| x >= HAT_X && c != b'.') {
            return Some(match c {
                b'o' => OUTLINE,
                b'R' => RED[0],
                b'r' => RED[1],
                b'd' => RED[2],
                b'W' => FUR,
                _ => FUR_SHADE,
            });
        }
        if i == 0 || y < HAIR_ROWS && x >= HAIR_X {
            return None;
        }
        let shade = |set: &[u8], ramp: &[[u8; 3]; 3]| set.iter().position(|&k| k == i).map(|n| ramp[n.min(2)]);
        if !gun(x, y) {
            if y >= 33 {
                if let Some(c) = shade(&KHAKI, &BOOT) {
                    return Some(c);
                }
            } else if y == 32 && KHAKI.contains(&i) {
                return Some(FUR);
            } else if y >= 21 {
                if let Some(c) = shade(&KHAKI, &RED) {
                    return Some(c);
                }
            }
        }
        if let Some(c) = shade(&VEST, &RED) {
            return Some(c);
        }
        Some(pal[usize::from(i)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poses_go_back_and_forth() {
        let v: Vec<usize> = (0..7).map(|i| pose_at((i as f32 + 0.5) * POSE_SECS)).collect();
        assert_eq!(v, [0, 1, 2, 3, 2, 1, 0]);
        assert_eq!(torso(0, 1), [0x1_2C03, 0x1_2C05, 0x1_2C04, 0x1_2C06]);
        assert_eq!(torso(1, 0), [0x1_37C8, 0x1_37C9, 0x1_2C00, 0x1_2C02]);
    }
}
