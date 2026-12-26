//! `compare`: the port (`--only-manual --keep-going`) against the original
//! game **from the same machine**, frame by frame.
//!
//! The two games soon diverge if each one starts by itself (a vblank that falls
//! a few cycles earlier or later is enough), so here the reference is
//! synchronised with the port: at `--from` (frame 0 by default) the whole
//! machine is copied from the port to the original, and from there on both
//! receive the same inputs. Each frame is compared:
//!
//! - **ram**: the work RAM (without the stack or the vblank wait counters,
//!   which only measure idle time);
//! - **vram** and **palette**;
//! - **picture**: the picture presented;
//! - **sound**: the audio samples of the frame;
//! - **pace**: how many presented frames each game frame lasts (counter
//!   `$106F28`). A game frame that lasts less (or more) in the port than in the
//!   original is a speed-up (or a slowdown);
//! - **hardware time**: cycles the hardware advances on each presented frame
//!   (it must be one frame: otherwise, picture and sound are jerky).
//!
//! A RAM difference that lasts `--settle` frames in a row is reported (frame,
//! different bytes, the first addresses with their value on both sides) and the
//! reference is copied from the port again (resynchronised), to look for the
//! next one. Those of 1-2 frames are usually just the cut: a long routine of
//! the port has ended and the original is halfway. With `--resync-every N` it
//! also resynchronises every N frames.
//!
//! With `--no-resync` it never resynchronises: each game goes its own way from
//! `--from` (good for measuring the pace of a stretch, e.g. a transition,
//! without the copy altering it).
//!
//! At the end: how many frames each part differed, the RAM addresses that
//! diverge most, the pace histogram of both sides and the windows of `--window`
//! frames where the pace does not match.
use anyhow::Result;
use mslug_code::Program;
use neogeo_hw::replay::Replay;
use neogeo_hw::System;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// RAM compared: up to the stack ($10F000-).
const RAM_LIMIT: usize = 0xF000;
/// Rounds of the frame's wait loop and skipped vblanks ($106EE0-3): idle time,
/// not game state.
const IDLE: std::ops::Range<usize> = 0x6EE0..0x6EE4;
/// Game frame counter ($106F28).
const FRAME_COUNTER: usize = 0x6F28;
/// When the script ends, the next shot; with none left, aims again with a new
/// wait.
const FRAME_HW: u64 = 202_752;
/// Audio sampling rate (that of `mslug-sdl`).
const SAMPLE_RATE: u32 = 55_555;

pub struct Opts {
    pub replay: Option<PathBuf>,
    pub frames: Option<u32>,
    pub coin: u32,
    pub from: u32,
    pub settle: u32,
    pub show: usize,
    pub resync_every: Option<u32>,
    pub max_reports: usize,
    pub window: u32,
    pub no_resync: bool,
    pub watch: Vec<u32>,
    pub cpu: Option<u32>,
    pub av: Option<PathBuf>,
    pub timing: bool,
}

/// Parts that are compared.
const PARTS: [&str; 5] = ["ram", "vram", "palette", "picture", "sound"];

fn load(rom: &PathBuf) -> Result<System> {
    let mut sys = crate::load(rom)?;
    sys.config.audio_sample_rate = Some(SAMPLE_RATE);
    Ok(sys)
}

fn ram_diff(o: &System, p: &System) -> Vec<usize> {
    (0..RAM_LIMIT).filter(|&i| !IDLE.contains(&i) && o.bus.work_ram[i] != p.bus.work_ram[i]).collect()
}

/// Which parts differ? (in the order of `PARTS`).
fn parts_diff(o: &System, p: &System, ram: bool, audio_o: &[i16], audio_p: &[i16]) -> [bool; 5] {
    [
        ram,
        o.bus.lspc.vram[..] != p.bus.lspc.vram[..],
        o.bus.palette_ram[..] != p.bus.palette_ram[..],
        o.render_frame_pixels() != p.render_frame_pixels(),
        audio_o != audio_p,
    ]
}

/// Pace of one side: presented frames per game frame.
#[derive(Default)]
struct Rhythm {
    last: Option<u32>,
    hist: BTreeMap<u32, u32>,
}

impl Rhythm {
    fn tick(&mut self, f: u32, advanced: bool) {
        if advanced {
            if let Some(l) = self.last {
                *self.hist.entry(f - l).or_default() += 1;
            }
            self.last = Some(f);
        }
    }
    fn show(&self) -> String {
        self.hist.iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(" ")
    }
}

pub fn run(rom: &PathBuf, o: Opts) -> Result<()> {
    let mut port = load(rom)?;
    let mut pp = Program::keep_going();
    mslug_bridge::system::set_mode(true, true);
    mslug_bridge::system::set_keep_going(true);
    let k = mslug_bridge::install_all(|a, f| pp.set_override(a, f));
    eprintln!("manual port: {k} routines replaced by hand-written Rust");
    let mut po = Program::new();
    let mut rp_port = crate::load_replay(o.replay.as_deref())?;
    let frames = crate::frames_for(o.frames, rp_port.as_ref());
    if let Some(r) = &rp_port {
        pp.set_cpu_speed(r.cpu);
        pp.set_live(r.live);
    }
    let inputs = |rp: &mut Option<Replay>, sys: &mut System, f: u32| match rp {
        Some(r) => {
            r.apply(sys, f);
        }
        None => crate::auto_inputs(sys, o.coin, f),
    };

    // Up to `--from`, only the port.
    let mut from = o.from.min(frames);
    let mut f = 0;
    // With live timing the machine cannot be copied with a routine halfway: it
    // waits for the first frame that ends between two routines.
    while f < from || (pp.busy() && f < frames) {
        inputs(&mut rp_port, &mut port, f);
        pp.run_frame(&mut port);
        port.audio_buffer.clear();
        f += 1;
    }
    from = from.max(f);
    // `--cpu N`: CPU speed of both sides from `--from`.
    if let Some(c) = o.cpu {
        pp.set_cpu_speed(c);
    }
    let mut orig = port.clone();
    let mut rp_orig = rp_port.clone();
    po.copy_timing(&pp);
    println!("compare: frames {}..{frames}, reference copied from the port at frame {}", from, from);

    let mut differ = [0u32; 5];
    let mut first = [None::<u32>; 5];
    let mut hot: BTreeMap<usize, u32> = BTreeMap::new();
    let mut streak = 0u32;
    let mut streak_start = 0u32;
    let mut reports = 0usize;
    let mut resyncs = 0u32;
    let mut transient = 0u32;
    let (mut rh_o, mut rh_p) = (Rhythm::default(), Rhythm::default());
    // Pace windows: (first frame, game frames in the original, in the port).
    let mut windows: Vec<(u32, u32, u32)> = Vec::new();
    let mut since_sync = 0u32;
    let mut watch_last: Option<(String, String)> = None;
    let mut hw_uneven = (0u32, 0u32);
    let mut hw_first: Option<(u32, u64)> = None;
    let mut av = match &o.av {
        Some(d) => Some((crate::Av::start(&d.join("original"))?, crate::Av::start(&d.join("port"))?)),
        None => None,
    };

    let mut timing = o.timing.then(crate::timing::Timing::new);
    if o.timing {
        (orig.sound_times, port.sound_times) = (Some(Vec::new()), Some(Vec::new()));
    }

    for f in from..frames {
        let (fc_o, fc_p) = (orig.bus.work_ram[FRAME_COUNTER], port.bus.work_ram[FRAME_COUNTER]);
        inputs(&mut rp_orig, &mut orig, f);
        inputs(&mut rp_port, &mut port, f);
        let (mc_o, mc_p) = (orig.master_cycles, port.master_cycles);
        // Debugging: `MSLUG_PCPROF=A-B` splits by address the cycles of both
        // sides on frames A..B.
        static PROF: std::sync::OnceLock<Option<(u32, u32)>> = std::sync::OnceLock::new();
        let prof = *PROF.get_or_init(|| {
            let v = std::env::var("MSLUG_PCPROF").ok()?;
            let (a, b) = v.split_once('-')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        });
        if let Some((a, b)) = prof {
            if f == a {
                po.pc_hist = Some(Default::default());
                pp.pc_hist = Some(Default::default());
            }
            if f == b {
                for (n, h) in [("original", po.pc_hist.take()), ("port", pp.pc_hist.take())] {
                    let mut v: Vec<_> = h.unwrap_or_default().into_iter().collect();
                    v.sort_by(|x, y| y.1.cmp(&x.1));
                    let tot: u64 = v.iter().map(|x| x.1).sum();
                    println!("pcprof {n}: {tot} cycles in {a}..{b}");
                    let mut g: std::collections::HashMap<String, u64> = Default::default();
                    for (pc, c) in &v { let d = mslug_bridge::symbols::describe(*pc); *g.entry(d.split('+').next().unwrap_or("").to_string()).or_default() += c; }
                    let mut g: Vec<_> = g.into_iter().collect(); g.sort_by(|x, y| y.1.cmp(&x.1));
                    for (d, c) in g.iter().take(20) { println!("  {c:9} {d}"); }
                    for (pc, c) in v.iter().take(0) {
                        println!("  ${pc:06X} {c:9} {}", mslug_bridge::symbols::describe(*pc));
                    }
                }
            }
        }
        if let Some(t) = &mut timing {
            let (mut a, mut b) = (Vec::new(), Vec::new());
            po.run_frame_with(&mut orig, |s| a.push(crate::timing::step(s)));
            pp.run_frame_with(&mut port, |s| b.push(crate::timing::step(s)));
            t.frame(f, a, b, &mut orig, &mut port);
        } else {
            po.run_frame(&mut orig);
            pp.run_frame(&mut port);
        }
        // Hardware time of the frame (video, sound): if it is not one frame,
        // picture and sound are jerky even if the mean is right.
        let uneven = |d: u64| d.abs_diff(FRAME_HW) > FRAME_HW / 10;
        hw_uneven.0 += u32::from(uneven(orig.master_cycles - mc_o));
        if uneven(port.master_cycles - mc_p) {
            hw_uneven.1 += 1;
            hw_first.get_or_insert((f, port.master_cycles - mc_p));
        }
        let audio_o = std::mem::take(&mut orig.audio_buffer);
        let audio_p = std::mem::take(&mut port.audio_buffer);
        since_sync += 1;
        if let Some((a, b)) = &mut av {
            a.frame_with(&orig, &audio_o)?;
            b.frame_with(&port, &audio_p)?;
        }

        let (adv_o, adv_p) = (orig.bus.work_ram[FRAME_COUNTER] != fc_o, port.bus.work_ram[FRAME_COUNTER] != fc_p);
        rh_o.tick(f, adv_o);
        rh_p.tick(f, adv_p);
        let wi = ((f - from) / o.window) as usize;
        if wi >= windows.len() {
            windows.push((f, 0, 0));
        }
        windows[wi].1 += u32::from(adv_o);
        windows[wi].2 += u32::from(adv_p);

        // `--watch`: the watched bytes, when they change on either side.
        if !o.watch.is_empty() {
            let rd = |s: &System| o.watch.iter().map(|&a| format!("{:02X}", s.bus.work_ram[(a & 0xFFFF) as usize])).collect::<Vec<_>>().join(" ");
            let now = (rd(&orig), rd(&port));
            if watch_last.as_ref() != Some(&now) {
                println!("watch {f}: original {} | port {}", now.0, now.1);
                watch_last = Some(now);
            }
        }
        let d = ram_diff(&orig, &port);
        let parts = parts_diff(&orig, &port, !d.is_empty(), &audio_o, &audio_p);
        for (i, &x) in parts.iter().enumerate() {
            if x {
                differ[i] += 1;
                first[i].get_or_insert(f);
            }
        }

        let mut resync = false;
        if d.is_empty() {
            if streak > 0 {
                transient += 1;
            }
            streak = 0;
        } else {
            if streak == 0 {
                streak_start = f;
            }
            streak += 1;
            if streak >= o.settle {
                for &a in &d {
                    *hot.entry(a).or_default() += 1;
                }
                if reports < o.max_reports {
                    reports += 1;
                    let which: Vec<&str> = PARTS.iter().zip(parts).filter(|(_, x)| *x).map(|(n, _)| *n).collect();
                    println!(
                        "frame {streak_start}: the RAM diverges ({} bytes after {} frames; different: {})",
                        d.len(),
                        o.settle,
                        which.join(" ")
                    );
                    for &a in d.iter().take(o.show) {
                        println!(
                            "    ${:06X}: original {:02X}, port {:02X}",
                            0x10_0000 + a,
                            orig.bus.work_ram[a],
                            port.bus.work_ram[a]
                        );
                    }
                }
                resync = true;
            }
        }
        if o.resync_every.is_some_and(|n| since_sync >= n) {
            resync = true;
        }
        // With a routine halfway it cannot be copied: on a later frame.
        if resync && !o.no_resync && !pp.busy() {
            orig.clone_from(&port);
            rp_orig = rp_port.clone();
            po.copy_timing(&pp);
            streak = 0;
            since_sync = 0;
            resyncs += 1;
        }
    }

    if let Some(t) = &timing {
        t.show();
    }
    let n = frames.saturating_sub(from);
    println!("\nsummary ({n} frames, {resyncs} resynchronisations, {transient} passing RAM differences):");
    for (i, name) in PARTS.iter().enumerate() {
        match first[i] {
            Some(fr) => println!("  {name:<7} different in {} frames (the first, {fr})", differ[i]),
            None => println!("  {name:<7} equal in every frame"),
        }
    }
    if !hot.is_empty() {
        let mut v: Vec<_> = hot.into_iter().collect();
        v.sort_by_key(|&(a, c)| (std::cmp::Reverse(c), a));
        println!("  RAM addresses that diverge most:");
        for (a, c) in v.iter().take(20) {
            println!("    ${:06X}  {c} frames", 0x10_0000 + a);
        }
    }
    println!("  pace (presented frames per game frame: times)");
    println!("    original: {}", rh_o.show());
    println!("    port:     {}", rh_p.show());
    let mut bad: Vec<_> = windows.iter().filter(|w| w.1.abs_diff(w.2) >= 2).collect();
    bad.sort_by_key(|w| std::cmp::Reverse(w.1.abs_diff(w.2)));
    if bad.is_empty() {
        println!("  same pace in every window of {} frames", o.window);
    } else {
        println!("  windows of {} frames with a different pace ({}; game frames in original / port):", o.window, bad.len());
        for w in bad.iter().take(20) {
            println!("    frames {}..{}: {} / {}", w.0, w.0 + o.window, w.1, w.2);
        }
    }
    if let (Some((a, b)), Some(d)) = (av.take(), &o.av) {
        a.finish()?;
        b.finish()?;
        let st = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-i"])
            .arg(d.join("original/video.mp4"))
            .arg("-i")
            .arg(d.join("port/video.mp4"))
            .args(["-filter_complex", "[0:v][1:v]hstack[v];[0:a][1:a]amerge=inputs=2,pan=stereo|c0=c0|c1=c3[au]"])
            .args(["-map", "[v]", "-map", "[au]", "-c:v", "libx264", "-crf", "20", "-c:a", "aac"])
            .arg(d.join("lado_a_lado.mp4"))
            .status()?;
        anyhow::ensure!(st.success(), "ffmpeg could not join the two videos");
        println!("  side-by-side video: {}", d.join("lado_a_lado.mp4").display());
    }
    match hw_first {
        None => println!("  hardware time: one frame on every presented frame (original: {} different frames)", hw_uneven.0),
        Some((fr, c)) => println!(
            "  hardware time uneven in {} frames of the port (original: {}); the first, {fr} with {c} cycles",
            hw_uneven.1, hw_uneven.0
        ),
    }
    print!("{}", mslug_bridge::cycles::tally_report(15, mslug_bridge::symbols::describe));
    Ok(())
}
