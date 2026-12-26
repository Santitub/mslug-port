//! Compares the port of the sound program with the emulated Z80, without the
//! game.
//!
//! `cargo run --release -p mslug-sound --example compare -- internal/mslug.zip [sec] [seed]`
//!
//! Shares out among threads: all the music and effects one by one, the control
//! commands and random commands in bursts. `sec` is the seconds of each piece
//! of music (a quarter for the effects).
//!
//! With the BIOS next to it (`bios.zip`) it also tests its sound program:
//! commands 1 and 3 and ROM changes at odd moments, and the handover to the
//! emulated Z80 with what is not ported.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use mslug_sound::check::{handovers, totals, Checked};
use neogeo_hw::audio::audio_bus::AudioBus;
use neogeo_hw::audio::SoundProgram;
use neogeo_hw::RomSet;

/// The controls are only read with the window active (SDL pads report even
/// without the focus).
const CLOCK: u64 = 4_000_000;
const SAMPLE: i64 = 72;

struct Machine {
    bus: AudioBus,
    sound: Checked,
    sample: i64,
}

impl Machine {
    fn run(&mut self, cycles: u64) {
        let mut left = cycles as i64;
        while left > 0 && !self.sound.failed() {
            if self.bus.soundlatch_pending && self.bus.nmi_enable && !self.bus.nmi_asserted {
                self.sound.request_nmi();
                self.bus.nmi_asserted = true;
            }
            let used = self.sound.step(&mut self.bus);
            self.bus.ym.elapse_z80_cycles(used);
            left -= used as i64;
            self.sample += used as i64;
            while self.sample >= SAMPLE {
                self.sample -= SAMPLE;
                self.bus.ym.step_one_sample();
                if self.bus.ym.irq_out {
                    self.bus.ym.irq_out = false;
                    self.sound.request_irq();
                }
            }
        }
    }

    fn send(&mut self, v: u8, wait: u64) {
        self.bus.soundlatch = v;
        self.bus.soundlatch_pending = true;
        self.run(wait);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let rom = args.get(1).map_or("internal/mslug.zip", |s| s);
    let seconds: u64 = args.get(2).map_or(4, |s| s.parse().unwrap());
    let seed: u64 = args.get(3).map_or(1, |s| s.parse().unwrap());
    let mut set = RomSet::default();
    set.load_cart_any(Path::new(rom)).expect("ROM");

    // Each job, a list of (command, wait in cycles).
    let ms = CLOCK / 1000;
    let mut jobs: Vec<(String, Vec<(u8, u64)>)> = Vec::new();
    for group in [0x00u8, 0x10, 0x11] {
        let time = if group == 0 { seconds * CLOCK } else { seconds * CLOCK / 4 };
        let ids: Vec<u8> = (0x20..=0xFF).collect();
        for ids in ids.chunks(if group == 0 { 2 } else { 16 }) {
            let mut list = vec![(3, 100 * ms)];
            for &id in ids {
                list.push((group, 2 * ms));
                list.push((id, time));
            }
            jobs.push((format!("group {group:02X} from {:02X}", ids[0]), list));
        }
    }
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut random = move |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) % n
    };
    for k in 0..160 {
        let mut list = vec![(3, 100 * ms)];
        for _ in 0..200 {
            let wait = random(if k % 2 == 0 { 400 } else { 40 }) * ms / 4 + random(5000) + 200;
            match random(12) {
                0 | 1 => list.extend([(0, 4000), (0x20 + random(13) as u8, wait)]),
                2 => list.push((random(0x20) as u8, wait)),
                3 => list.extend([(7 + random(5) as u8, 3000), (0x20 + random(0x60) as u8, wait)]),
                4 => list.extend([(0x0C, 3000), (0x10, 3000), (0x20 + random(0x60) as u8, wait)]),
                5 if k % 2 == 0 => list.extend([(1, wait), (3, wait + 100 * ms)]),
                n => list.extend([(0x10 + (n & 1) as u8, 3000), (0x20 + random(0xC0) as u8, wait)]),
            }
        }
        jobs.push((format!("random {k}"), list));
    }

    let next = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..20 {
            scope.spawn(|| {
                while let Some((name, list)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut bus = AudioBus::new();
                    bus.install_m1(set.cart.m_rom.clone());
                    bus.ym.install_v_roms(&set.cart.v_roms);
                    let sound = Checked::new(&set.cart.m_rom);
                    let mut m = Machine { bus, sound, sample: 0 };
                    m.run(100 * ms);
                    for (i, &(v, wait)) in list.iter().enumerate() {
                        m.send(v, wait);
                        if m.sound.failed() {
                            failed.fetch_add(1, Ordering::Relaxed);
                            eprintln!("  in \"{name}\", command {i} (${v:02X})");
                            break;
                        }
                    }
                }
            });
        }
    });
    let (steps, _) = totals();
    let bios = Path::new(rom).with_file_name("bios.zip");
    if bios.exists() {
        compare_bios_songs(&set, &bios, seconds, seed, &failed);
        println!("BIOS: {} handovers to the emulated Z80 with its commands (must be 0)", handovers());
        failed.fetch_add(handovers() as usize, Ordering::Relaxed);
        compare_bios(&set, &bios, seed, &failed);
    }
    let (total, _) = totals();
    println!("BIOS: {} instructions compared", total - steps);
    println!(
        "{} jobs, {steps} instructions compared, {} with differences",
        jobs.len(),
        failed.load(Ordering::Relaxed)
    );
    std::process::exit((failed.into_inner() != 0) as i32);
}

/// Random games with the BIOS sound ROM.
fn compare_bios(set: &RomSet, bios: &Path, seed: u64, failed: &AtomicUsize) {
    let mut with_bios = RomSet::default();
    with_bios.load_parent_bios_zip(bios).expect("BIOS");
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..20 {
            scope.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed) as u64;
                if k >= 400 {
                    break;
                }
                let mut x = (seed * 1000 + k).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
                let mut random = move |n: u64| {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    (x >> 11) % n
                };
                let mut bus = AudioBus::new();
                bus.install_m1(set.cart.m_rom.clone());
                bus.ym.install_v_roms(&set.cart.v_roms);
                bus.sm1_rom = with_bios.sm1.clone();
                bus.use_cart_audio = random(8) == 0;
                let mut m = Machine { bus, sound: Checked::new(&set.cart.m_rom), sample: 0 };
                let waits = [200, 3_000, 60_000, 400_000];
                let first = waits[random(4) as usize];
                m.run(random(first));
                for i in 0..60 {
                    let limit = waits[random(4) as usize];
                    let wait = random(limit) + 20;
                    match random(20) {
                        // Like the BIOS: stop, change ROM and restart.
                        0..=7 => {
                            m.send(1, 60_000 + wait);
                            m.bus.use_cart_audio = random(2) == 0;
                            m.run(random(300));
                            m.send(3, wait);
                        }
                        8..=12 => m.send(1, wait),
                        13..=16 => m.send(3, wait),
                        17 => m.send(0x20 + random(0x60) as u8, wait),
                        // With the program halfway: the emulated one has to go
                        // on.
                        18 if k % 2 == 0 => {
                            m.bus.use_cart_audio ^= true;
                            m.run(wait);
                        }
                        _ => m.run(wait),
                    }
                    if m.sound.failed() {
                        failed.fetch_add(1, Ordering::Relaxed);
                        eprintln!("  in BIOS game {k}, step {i}");
                        break;
                    }
                }
            });
        }
    });
}

/// All the commands of the BIOS ROM, on their own and mixed, without changing
/// ROM: the port has to handle them from start to finish.
fn compare_bios_songs(set: &RomSet, bios: &Path, seconds: u64, seed: u64, failed: &AtomicUsize) {
    let mut with_bios = RomSet::default();
    with_bios.load_parent_bios_zip(bios).expect("BIOS");
    let ms = CLOCK / 1000;
    let mut jobs: Vec<(String, Vec<(u8, u64)>)> = Vec::new();
    for id in [0x5C, 0x5D, 0x5E, 0x5F, 0x7F, 2] {
        jobs.push((format!("BIOS, command {id:02X}"), vec![(id, 10 * seconds * CLOCK)]));
    }
    let all: Vec<_> = (4..=255u8).map(|id| (id, if id == 0x10 { 3000 } else { 20 } * ms)).collect();
    jobs.push(("BIOS, all".into(), all));
    let useful = [2, 4, 5, 6, 7, 8, 9, 0x10, 0x5C, 0x5D, 0x5E, 0x5F, 0x7F, 0x20, 1, 3, 7, 0x5C, 0x5F, 0x7F];
    for k in 0..300u64 {
        let mut x = (seed * 7777 + k).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut random = move |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) % n
        };
        let limit = [1, 30, 400, 1500][k as usize % 4] * ms;
        let mut list = Vec::new();
        for _ in 0..60 {
            let id = useful[random(20) as usize];
            // The self-test does not accept commands halfway (see
            // `command_interrupt`) and after 1 only 3 is valid.
            match id {
                0x10 => list.push((id, 3000 * ms)),
                1 => list.extend([(1, 60_000), (3, 60_000 + random(limit))]),
                _ => list.push((id, random(limit) + 300)),
            }
        }
        jobs.push((format!("BIOS, mix {k}"), list));
    }
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..20 {
            scope.spawn(|| {
                while let Some((name, list)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut bus = AudioBus::new();
                    bus.install_m1(set.cart.m_rom.clone());
                    bus.ym.install_v_roms(&set.cart.v_roms);
                    bus.sm1_rom = with_bios.sm1.clone();
                    bus.use_cart_audio = false;
                    let mut m = Machine { bus, sound: Checked::new(&set.cart.m_rom), sample: 0 };
                    m.run(100 * ms);
                    for (i, &(v, wait)) in list.iter().enumerate() {
                        m.send(v, wait);
                        if m.sound.failed() {
                            failed.fetch_add(1, Ordering::Relaxed);
                            eprintln!("  in \"{name}\", command {i} (${v:02X})");
                            break;
                        }
                    }
                }
            });
        }
    });
}
