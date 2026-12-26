//! Dumps to PNG (and as text, with the palette index of each pixel) the
//! soldiers of `mslug_core::skins` in their four poses, to draw variants.
//! Usage: `cargo run --release -p mslug-core --example skins_dump DIR`.
use mslug_core::*;
use std::path::Path;
fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "build/skins".into());
    std::fs::create_dir_all(&dir).unwrap();
    let s = Session::with_bios(Path::new("internal/mslug.zip"), Some(Path::new("internal/bios.zip")), false).unwrap();
    for style in skins::Style::ALL {
        for who in 0..2u8 {
            for pose in 0..skins::POSES {
                let img = skins::render_style(&s.sys, who, pose, style).unwrap();
                let k = 8;
                let (w, h) = (skins::W * k, skins::H * k);
                let mut big = vec![0u32; w * h];
                for y in 0..h {
                    for x in 0..w {
                        let p = &img[((y / k) * skins::W + x / k) * 4..][..4];
                        let bg = if (x / k + y / k) % 2 == 0 { 60 } else { 80 };
                        let px = if p[3] == 0 { [bg, bg, bg, 255] } else { [p[0], p[1], p[2], 255] };
                        big[y * w + x] = u32::from_be_bytes(px);
                    }
                }
                let png = neogeo_hw::video::frame_to_png(&big, w, h);
                std::fs::write(format!("{dir}/{}_{who}_{pose}.png", style.key()), png).unwrap();
            }
        }
    }
    for who in 0..2u8 {
        for pose in 0..skins::POSES {
            println!("who {who} pose {pose}");
            for row in skins::indices(&s.sys, who, pose) {
                println!("{}", row.iter().map(|&i| if i == 0 { '.' } else { char::from_digit(u32::from(i), 16).unwrap() }).collect::<String>());
            }
        }
    }
    for who in 0..2u8 {
        println!("palette {who}: {:?}", skins::palette(&s.sys, who));
    }
}
