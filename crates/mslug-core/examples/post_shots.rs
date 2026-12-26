//! Captures a frame of mission 1 with each filter (PPM) to review them. Usage:
//! cargo run --release -p mslug-core --example post_shots -- <rom> <dir> [width
//! height]
use mslug_core::post::{fit, Post, Preset, PIXEL_ASPECT};
use mslug_core::{FrameInputs, Pad, Session, CROP_X};
use std::io::Write;
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let (rom, dir) = (Path::new(&a[1]), Path::new(&a[2]));
    let (w, h): (u32, u32) = (a.get(3).map_or(Ok(2400), |s| s.parse())?, a.get(4).map_or(Ok(1080), |s| s.parse())?);
    std::fs::create_dir_all(dir)?;
    let mut s = Session::new(rom, false)?;
    for f in 0..2600u64 {
        let mut p = Pad(0);
        if (600..620).contains(&f) || (650..670).contains(&f) { p.0 |= Pad::COIN; }
        if (700..710).contains(&f) { p.0 |= Pad::START; }
        if f > 1500 { p.0 |= Pad::RIGHT | if f % 8 < 4 { Pad::A } else { 0 }; }
        s.step(FrameInputs { pads: [p, Pad(0)] });
    }
    let frame = s.frame_rgba();
    let (sw, sh) = (320 - 2 * CROP_X, 224);
    let (_, _, ow, oh) = fit(sw, sh, PIXEL_ASPECT, w, h);
    for preset in Preset::ALL {
        let mut out = vec![0u32; (ow * oh) as usize];
        match Post::new(preset, sw, sh, ow as usize, oh as usize) {
            Some(mut post) => {
                let t = std::time::Instant::now();
                for _ in 0..10 { post.apply(&frame, 320, CROP_X, &mut out); }
                println!("{:10} {}x{} {:.2} ms", preset.id(), ow, oh, t.elapsed().as_secs_f64() * 100.0);
            }
            None => {
                for y in 0..oh as usize {
                    for x in 0..ow as usize {
                        let px = frame[(y * sh / oh as usize) * 320 + CROP_X + x * sw / ow as usize];
                        out[y * ow as usize + x] = px >> 8;
                    }
                }
            }
        }
        let mut f = std::io::BufWriter::new(std::fs::File::create(dir.join(format!("{}.ppm", preset.id())))?);
        write!(f, "P6 {ow} {oh} 255\n")?;
        for px in out { f.write_all(&[(px >> 16) as u8, (px >> 8) as u8, px as u8])?; }
    }
    Ok(())
}
