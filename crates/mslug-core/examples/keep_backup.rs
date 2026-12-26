//! Test of what is kept between sessions (`mslug_core::scores`): turns the
//! machine on with what is saved in FOLDER, presses what the script says, saves
//! every 300 frames like the frontends, and tells which bytes of the
//! battery-backed RAM change in the file and how many times it is written.
//!
//! `[MSLUG_BOOT=test] cargo run --release -p mslug-core --example keep_backup -- ROM BIOS FOLDER FRAMES SCRIPT [CAPTURES]`;
//! script: `600:down,640:a` (up, down, left, right, a, b, c, d, start, coin; 4
//! frames each).

use mslug_core::{scores::Keeper, FrameInputs, Pad, Session};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    anyhow::ensure!(a.len() >= 5, "usage: keep_backup ROM BIOS FOLDER FRAMES SCRIPT [CAPTURES]");
    let dir = PathBuf::from(&a[2]);
    let file = dir.join("scores.bin");
    let frames: u32 = a[3].parse()?;
    let mut keys = Vec::new();
    for k in a[4].split(',').filter(|k| !k.is_empty()) {
        let (f, b) = k.split_once(':').ok_or_else(|| anyhow::anyhow!("wrong: {k}"))?;
        let names = ["up", "down", "left", "right", "a", "b", "c", "d"];
        let bit = match b {
            "start" => Pad::START,
            "coin" => Pad::COIN,
            _ => 1 << names.iter().position(|n| *n == b).ok_or_else(|| anyhow::anyhow!("wrong: {k}"))?,
        };
        keys.push((f.parse::<u32>()?, bit));
    }
    let shots: Vec<u32> = a.get(5).map_or(Ok(vec![]), |s| s.split(',').map(str::parse).collect())?;

    let mut s = Session::with_bios(a[0].as_ref(), Some(a[1].as_ref()), false)?;
    let mut k = Keeper::new(file.clone());
    k.restore(&mut s.sys);
    let read = || std::fs::read(&file).unwrap_or_else(|_| vec![0; 0x1_0000]);
    let (before, mut last, mut writes) = (read(), read(), 0);
    for f in 1..=frames {
        let held = keys.iter().filter(|(t, _)| (*t..*t + 4).contains(&f)).fold(0, |p, (_, b)| p | b);
        s.step(FrameInputs { pads: [Pad(held), Pad(0)] });
        if f % 300 == 0 || f == frames {
            k.save(&s.sys);
            let now = read();
            writes += u32::from(now != last);
            last = now;
        }
        if shots.contains(&f) {
            std::fs::write(dir.join(format!("{f:05}.png")), neogeo_hw::video::frame_to_png(&s.frame_rgba(), 320, 224))?;
        }
    }
    println!("written {writes} times");
    for (i, (x, y)) in before.iter().zip(&last).enumerate().filter(|(_, (x, y))| x != y) {
        println!("$D0{i:04X}: {x:02X} -> {y:02X}");
    }
    Ok(())
}
