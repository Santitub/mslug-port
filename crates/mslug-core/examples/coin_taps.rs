//! How many coins go in when tapping very quickly? For each rhythm (frames
//! pressed / released) it inserts 10 coins and counts the credits, with the
//! demo running and with the game started.
//!
//! `cargo run --release -p mslug-core --example coin_taps -- internal/mslug.zip`

use mslug_core::{FrameInputs, Pad, Session};

fn main() {
    let rom = std::env::args().nth(1).unwrap_or_else(|| "internal/mslug.zip".into());
    for from in [700u64, 2000] {
        for (on, off) in [(1, 10), (2, 10), (3, 3), (6, 1), (6, 2), (6, 6), (4, 8), (30, 30)] {
            let mut s = Session::new(std::path::Path::new(&rom), false).unwrap();
            for f in 0..from + 10 * (on + off) + 60 {
                let t = f.checked_sub(from).filter(|t| t / (on + off) < 10 && t % (on + off) < on);
                s.step(FrameInputs { pads: [Pad(if t.is_some() { Pad::COIN } else { 0 }), Pad(0)] });
            }
            println!("from {from}: {on} pressed / {off} released: credits {:02X}", s.sys.bus.backup_ram[0x34]);
        }
    }
}
