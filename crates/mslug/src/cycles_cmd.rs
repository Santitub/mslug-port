//! `mslug cycles`: checks the timing of the ported routines with the captured
//! cases (`MSLUG_CYCLES_CAPTURE`, see `mslug_bridge::cyclecase`).
//!
//! For each case it runs the Rust function and the original from the same state
//! and compares the cycles counted by the port (`m.spend`) with the original's
//! own. With `--path` it shows the original's path (runs of consecutive
//! instructions with their cycles, and calls), which is what must be added in
//! `m.spend` on each branch of the Rust function.

use anyhow::{Context, Result};
use mslug_bridge::cyclecase::{self, Step};
use mslug_bridge::symbols;
use mslug_bridge::system::SYSTEM_PORTS;
use std::path::{Path, PathBuf};

pub fn run(rom: &PathBuf, dir: &Path, filter: Vec<String>, path: bool) -> Result<()> {
    let mut sys = crate::load(rom)?;
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "cases"))
        .collect();
    files.sort();
    let (mut exact, mut wrong, mut uncounted) = (0, 0, 0);
    for f in files {
        let Some(entry) = f.file_stem().and_then(|s| u32::from_str_radix(&s.to_string_lossy(), 16).ok()) else { continue };
        let Some(port) = SYSTEM_PORTS.iter().find(|p| p.entry == entry) else { continue };
        if !cyclecase::matches(&filter, entry, port.original) {
            continue;
        }
        let cases = cyclecase::load_cases(&f).with_context(|| format!("reading {}", f.display()))?;
        let mut lines = Vec::new();
        let (mut ok, mut bad, mut none) = (0, 0, 0);
        let mut values = Vec::new();
        let mut subs = std::collections::BTreeMap::new();
        for c in &cases {
            c.restore(&mut sys.m68k, &mut sys.bus);
            let Some(m) = cyclecase::measure(&mut sys.m68k, &mut sys.bus) else { continue };
            collect_checks(&m.path, &mut subs);
            let Some(orig) = m.orig else {
                lines.push(format!("    call {:>6}: the original does not reach the port's return point", c.call));
                if path {
                    lines.extend(render(&m.path).into_iter().take(40));
                }
                bad += 1;
                continue;
            };
            values.push(orig);
            let mark = if m.port == 0 {
                none += 1;
                "uncounted"
            } else if m.port == orig {
                ok += 1;
                "ok"
            } else {
                bad += 1;
                "WRONG"
            };
            let diff = if m.port > 0 && m.port != orig { format!(" (port − original = {})", i64::from(m.port) - i64::from(orig)) } else { String::new() };
            lines.push(format!("    call {:>6}: original {orig:>6}, port {:>6}  {mark}{diff}", c.call, m.port));
            // `MSLUG_CYCLES_PATH_MIN=N`: the path also for the calls that match
            // if the original takes at least N cycles (to see what a long call
            // does).
            let long = std::env::var("MSLUG_CYCLES_PATH_MIN").ok().and_then(|v| v.parse::<u32>().ok()).is_some_and(|n| orig >= n);
            if (path && m.port != orig) || long {
                lines.extend(render(&m.path));
            }
        }
        let state = if bad > 0 {
            wrong += 1;
            "does not match"
        } else if none > 0 {
            uncounted += 1;
            "uncounted"
        } else {
            exact += 1;
            "exact"
        };
        values.sort_unstable();
        values.dedup();
        let hint = match values.as_slice() {
            [v] if none > 0 => format!(" — always {v}: m.spend({v})"),
            _ => String::new(),
        };
        println!("${entry:06X} {} → {}: {state} ({ok} ok, {bad} wrong, {none} uncounted){hint}", port.original, port.rust);
        for l in lines {
            println!("{l}");
        }
        for (target, (ok, bad, none, first)) in subs {
            let state = if bad > 0 { "does not match" } else if none > 0 { "uncounted" } else { "exact" };
            let first = first.map(|(o, p)| format!(" (first: original {o}, port {p})")).unwrap_or_default();
            println!("    · Rust-to-Rust call to {}: {state} ({ok} ok, {bad} wrong, {none} uncounted){first}", symbols::describe(target));
        }
    }
    println!("summary: {exact} exact, {wrong} do not match, {uncounted} uncounted");
    Ok(())
}

/// Result of checking a ported routine called from Rust to Rust.
fn show_check(c: &Option<cyclecase::Check>) -> String {
    match c {
        None => String::new(),
        Some(cyclecase::Check { port: 0, .. }) => " [Rust: uncounted]".into(),
        Some(cyclecase::Check { port, orig: Some(o), .. }) if port == o => " [Rust: ok]".into(),
        Some(cyclecase::Check { port, orig: Some(o), .. }) => format!(" [Rust: {port}, original {o}: WRONG]"),
        Some(cyclecase::Check { orig: None, .. }) => " [Rust: the original does not return]".into(),
    }
}

/// Path of a subroutine that does not match (indented).
fn sub_path(out: &mut Vec<String>, c: &Option<cyclecase::Check>) {
    if let Some(c) = c {
        if c.port != 0 && c.orig != Some(c.port) {
            out.extend(render(&c.path).into_iter().map(|l| format!("            {l}")));
        }
    }
}

/// Notes in `subs` the checks of routines called from Rust to Rust.
fn collect_checks(path: &[Step], subs: &mut std::collections::BTreeMap<u32, (u32, u32, u32, Option<(u32, u32)>)>) {
    let mut add = |target: u32, c: &Option<cyclecase::Check>| {
        let Some(c) = c else { return };
        let e = subs.entry(target).or_insert((0, 0, 0, None));
        match c.orig {
            _ if c.port == 0 => e.2 += 1,
            Some(o) if o == c.port => e.0 += 1,
            o => {
                e.1 += 1;
                if e.3.is_none() {
                    e.3 = Some((o.unwrap_or(0), c.port));
                }
            }
        }
    };
    for s in path {
        if let Step::Call { target, ref check, ref sub, .. } = *s {
            add(target, check);
            for c in sub {
                add(c.target, &c.check);
            }
        }
    }
}

/// The original's path, one line per stretch.
fn render(path: &[Step]) -> Vec<String> {
    let mut out = Vec::new();
    let mut own = 0u32;
    for s in path {
        match *s {
            Step::Run { from, to, cycles } => {
                own += cycles;
                out.push(format!("      {from:06X}-{to:06X} {cycles:>6}   (total {own})"));
            }
            Step::Call { at, target, call, inner, bridge, ref sub, ref check } => {
                let what = if bridge {
                    own += call;
                    format!("{call} + {inner} through the bridge (does not count)")
                } else {
                    own += call + inner;
                    format!("{call} + {inner}")
                };
                out.push(format!("      {at:06X} calls {} : {what}{}   (total {own})", symbols::describe(target), show_check(check)));
                sub_path(&mut out, check);
                for c in sub {
                    let b = if c.bridge { " through the bridge (does not count)" } else { "" };
                    out.push(format!("          · {} : {}{b}{}", symbols::describe(c.target), c.cycles, show_check(&c.check)));
                    sub_path(&mut out, &c.check);
                }
            }
        }
    }
    out
}
