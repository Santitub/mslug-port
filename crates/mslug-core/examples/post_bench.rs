//! Measures how long each `post` filter takes at several output sizes. Usage:
//! cargo run --release -p mslug-core --example post_bench [threads] [out.ppm
//! [in.ppm]] With `out.ppm` it also saves the tube with a frame in its three
//! qualities (`out-low.ppm`...) at a height of 672, over `in.ppm` (P6) or,
//! without it, over a test picture (colour bars and gradients).
use mslug_core::post::{Post, Preset, Quality};
use std::time::Instant;

fn main() {
    if let Some(n) = std::env::args().nth(1) {
        std::env::set_var("MSLUG_POST_THREADS", n);
    }
    let (sw, sh) = (304, 224);
    let src: Vec<u32> = (0..sw * sh).map(|i| (i as u32).wrapping_mul(2_654_435_761) | 0xFF).collect();
    for oh in [1080usize, 896, 672] {
        let ow = (oh as f32 * 304.0 * (45.0 / 44.0) / 224.0).round() as usize;
        let all = [
            (Preset::Scanlines, Quality::Medium),
            (Preset::Arcade, Quality::Medium),
            (Preset::Tv, Quality::Medium),
            (Preset::Pvm, Quality::Medium),
            (Preset::Cabinet, Quality::Low),
            (Preset::Cabinet, Quality::Medium),
            (Preset::Cabinet, Quality::High),
        ];
        for (p, q) in all {
            let mut post = Post::with_quality(p, q, sw, sh, ow, oh).unwrap();
            let mut out = vec![0; ow * oh];
            post.apply(&src, sw, 0, &mut out);
            let n = 60;
            let t = Instant::now();
            for _ in 0..n {
                post.apply(&src, sw, 0, &mut out);
            }
            println!("{ow}x{oh} {:<10} {:<6} {:6.2} ms/frame", p.id(), q.id(), t.elapsed().as_secs_f64() * 1e3 / n as f64);
        }
    }
    if let Some(path) = std::env::args().nth(2) {
        // Input picture (PPM P6, cropped at the centre to 304 wide) or, without
        // it, colour bars at the top and a grey gradient at the bottom.
        let test: Vec<u32> = match std::env::args().nth(3) {
            Some(input) => read_ppm(&input, sw, sh),
            None => {
                let bars = [0xFFFFFF, 0xFFFF00, 0x00FFFF, 0x00FF00, 0xFF00FF, 0xFF0000, 0x0000FF, 0x000000u32];
                (0..sw * sh)
                    .map(|i| {
                        let (x, y) = (i % sw, i / sw);
                        let rgb = if y < sh * 2 / 3 { bars[x * 8 / sw] } else { (x * 255 / sw) as u32 * 0x010101 };
                        rgb << 8 | 0xFF
                    })
                    .collect()
            }
        };
        let (oh, ow) = (672usize, 912usize);
        for q in Quality::ALL {
            let mut post = Post::with_quality(Preset::Cabinet, q, sw, sh, ow, oh).unwrap();
            let mut out = vec![0; ow * oh];
            post.apply(&test, sw, 0, &mut out);
            let mut ppm = format!("P6\n{ow} {oh}\n255\n").into_bytes();
            for px in out {
                ppm.extend([(px >> 16) as u8, (px >> 8) as u8, px as u8]);
            }
            let name = path.replace(".ppm", &format!("-{}.ppm", q.id()));
            std::fs::write(&name, ppm).expect("could not save the picture");
        }
    }
}

/// Reads a binary PPM (P6) in the input format of `post` (0xRRGGBBAA), cropped
/// at the centre to `sw`×`sh`.
fn read_ppm(path: &str, sw: usize, sh: usize) -> Vec<u32> {
    let data = std::fs::read(path).expect("could not read the picture");
    let mut fields = Vec::new();
    let mut i = 0;
    while fields.len() < 4 {
        while data[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while !data[i].is_ascii_whitespace() {
            i += 1;
        }
        fields.push(String::from_utf8_lossy(&data[start..i]).into_owned());
    }
    let (w, h): (usize, usize) = (fields[1].parse().unwrap(), fields[2].parse().unwrap());
    let px = &data[i + 1..];
    let (x0, y0) = (w.saturating_sub(sw) / 2, h.saturating_sub(sh) / 2);
    (0..sw * sh)
        .map(|k| {
            let (x, y) = ((k % sw + x0).min(w - 1), (k / sw + y0).min(h - 1));
            let o = (y * w + x) * 3;
            u32::from(px[o]) << 24 | u32::from(px[o + 1]) << 16 | u32::from(px[o + 2]) << 8 | 0xFF
        })
        .collect()
}
