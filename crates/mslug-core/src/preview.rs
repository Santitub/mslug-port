//! Preview of the picture filters: a clip of a few seconds of the demo's "HOW
//! TO PLAY", recorded once from the user's ROM and saved separately
//! (`tutorial.clip`). Used by the PC launcher (which records it in another
//! process) and the Android app (in another thread).
//!
//! The recording boots the machine without window or sound, inserts a coin,
//! presses START once and lets the tutorial run without touching anything else
//! (like `mslug play --hands-off`), so it always comes out the same. It is
//! saved unfiltered, at 30 pictures per second, cropped as in the window; each
//! picture is the difference (XOR) with the previous one compressed with
//! deflate, and the filter is applied on playback.

use anyhow::{bail, Context, Result};
use neogeo_hw::video::{SCREEN_H, SCREEN_W};
use neogeo_hw::System;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Coin on this frame and START 100 frames later.
const COIN: u32 = 400;
/// Frames recorded (from power-on): the tutorial walking, shooting and jumping.
const FIRST: u32 = 560;
const LAST: u32 = 1160;
/// One in every two frames is saved (30 per second).
const EVERY: u32 = 2;
pub const FPS: f32 = 60.0 / EVERY as f32;
/// Columns cropped on each side (as in the window).
const CROP: usize = 8;
pub const W: usize = SCREEN_W - 2 * CROP;
pub const H: usize = SCREEN_H;
/// Mark and version of the format (changes if what is recorded changes).
const MAGIC: &[u8; 8] = b"MSLGCLP2";

/// Clip file, next to the configuration.
pub fn path_near(input_cfg: &Path) -> PathBuf {
    input_cfg.with_file_name("tutorial.clip")
}

/// Fingerprint of the files the clip comes from (if they change, it is recorded
/// again): path, size and date of each one.
pub fn key(rom: &Path, bios: &Path) -> String {
    let one = |p: &Path| {
        let m = std::fs::metadata(p).ok();
        let len = m.as_ref().map_or(0, |m| m.len());
        let t = m.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        format!("{}|{len}|{t}", p.display())
    };
    format!("{}#{}", one(rom), one(bios))
}

/// Compressed clip: one picture (difference with the previous one) per entry.
pub struct Clip {
    frames: Vec<Vec<u8>>,
}

impl Clip {
    /// Records the clip by advancing `sys` with `step` (one frame per call)
    /// from power-on.
    pub fn record(sys: &mut System, mut step: impl FnMut(&mut System)) -> Clip {
        let mut frames = Vec::new();
        let mut prev = vec![0u32; W * H];
        for f in 0..=LAST {
            // Active-low inputs: coin for 8 frames and START for 4.
            if f == COIN {
                sys.bus.coin_inputs &= !0x01;
            } else if f == COIN + 8 {
                sys.bus.coin_inputs |= 0x01;
            }
            if f == COIN + 100 {
                sys.bus.start_select &= !0x01;
            } else if f == COIN + 104 {
                sys.bus.start_select |= 0x01;
            }
            step(sys);
            if f < FIRST || !(f - FIRST).is_multiple_of(EVERY) {
                continue;
            }
            let fr = sys.render_frame_pixels();
            let mut delta = Vec::with_capacity(W * H * 4);
            for y in 0..H {
                for x in 0..W {
                    let px = fr[y * SCREEN_W + CROP + x];
                    let i = y * W + x;
                    delta.extend_from_slice(&(px ^ prev[i]).to_le_bytes());
                    prev[i] = px;
                }
            }
            frames.push(miniz_oxide::deflate::compress_to_vec(&delta, 6));
        }
        Clip { frames }
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Saves the clip with fingerprint `key`.
    pub fn save(&self, path: &Path, key: &str) -> Result<()> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(key.len() as u32).to_le_bytes());
        out.extend_from_slice(key.as_bytes());
        out.extend_from_slice(&(self.frames.len() as u32).to_le_bytes());
        for f in &self.frames {
            out.extend_from_slice(&(f.len() as u32).to_le_bytes());
            out.extend_from_slice(f);
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Written separately and then renamed: there is never a half-written
        // clip.
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, out)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Reads the clip if it is that of the files with fingerprint `key`.
    pub fn load(path: &Path, key: &str) -> Result<Clip> {
        let b = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let mut p = 0;
        let mut take = |n: usize| -> Result<&[u8]> {
            let s = b.get(p..p + n).context("truncated clip")?;
            p += n;
            Ok(s)
        };
        if take(8)? != MAGIC {
            bail!("no es un clip");
        }
        let n = u32::from_le_bytes(take(4)?.try_into()?) as usize;
        if take(n)? != key.as_bytes() {
            bail!("the clip belongs to other files");
        }
        let count = u32::from_le_bytes(take(4)?.try_into()?) as usize;
        let mut frames = Vec::with_capacity(count);
        for _ in 0..count {
            let n = u32::from_le_bytes(take(4)?.try_into()?) as usize;
            frames.push(take(n)?.to_vec());
        }
        if frames.is_empty() {
            bail!("empty clip");
        }
        Ok(Clip { frames })
    }
}

/// Plays a clip in a loop by the clock.
pub struct Player {
    clip: Clip,
    /// Current uncompressed picture (`0xRRGGBBAA`, `W`×`H`) and its number.
    frame: Vec<u32>,
    at: Option<usize>,
    t0: Instant,
}

impl Player {
    pub fn new(clip: Clip) -> Self {
        Player { clip, frame: vec![0; W * H], at: None, t0: Instant::now() }
    }

    /// Picture due now (`0xRRGGBBAA`, `W`×`H`).
    pub fn frame(&mut self) -> &[u32] {
        let n = self.clip.len();
        let want = (self.t0.elapsed().as_secs_f32() * FPS) as usize % n;
        // The pictures are differences: it advances from the current one (or
        // from the start on wrapping around).
        if self.at.is_some_and(|a| a > want) {
            self.at = None;
        }
        if self.at.is_none() {
            self.frame.iter_mut().for_each(|p| *p = 0);
        }
        let from = self.at.map_or(0, |a| a + 1);
        for i in from..=want {
            if let Ok(d) = miniz_oxide::inflate::decompress_to_vec(&self.clip.frames[i]) {
                for (p, c) in self.frame.iter_mut().zip(d.as_chunks::<4>().0) {
                    *p ^= u32::from_le_bytes(*c);
                }
            }
        }
        self.at = Some(want);
        &self.frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_roundtrip_and_key_check() {
        let dir = std::env::temp_dir().join(format!("mslug-clip-{}", std::process::id()));
        let path = dir.join("tutorial.clip");
        // Two pictures: all at 1 and then one half at 2.
        let a = vec![1u32; W * H];
        let mut b = a.clone();
        b[..W * H / 2].iter_mut().for_each(|p| *p = 2);
        let enc = |cur: &[u32], prev: &[u32]| {
            let d: Vec<u8> = cur.iter().zip(prev).flat_map(|(c, p)| (c ^ p).to_le_bytes()).collect();
            miniz_oxide::deflate::compress_to_vec(&d, 6)
        };
        let clip = Clip { frames: vec![enc(&a, &vec![0; W * H]), enc(&b, &a)] };
        clip.save(&path, "k1").unwrap();
        assert!(Clip::load(&path, "otra").is_err());
        let mut p = Player::new(Clip::load(&path, "k1").unwrap());
        assert_eq!(p.frame(), &a[..]);
        p.t0 -= std::time::Duration::from_secs_f32(1.5 / FPS);
        assert_eq!(p.frame(), &b[..]);
        // On wrapping around it goes back to the first one.
        p.t0 -= std::time::Duration::from_secs_f32(1.0 / FPS);
        assert_eq!(p.frame(), &a[..]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
