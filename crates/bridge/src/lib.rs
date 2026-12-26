//! Bridge between the hand-written game (`mslug-game`) and the original program
//! (the ROM).
//!
//! **The only place that relates the readable Rust to the original routines**:
//! each function of `mslug-game` has the entry address of the original routine
//! and an adapter that translates the call's registers into the Rust arguments
//! ([`PORTS`]).
//!
//! Two uses:
//! - `mslug verify-manual`: check that each Rust function does the same as the
//!   ROM (see `crates/mslug/src/manual.rs`).
//! - [`install`]: **replace** the original routines with the Rust ones in the
//!   program being run (`mslug-sdl --manual`, `mslug play --manual`), to play
//!   with the hand-written port.

use mslug_game::input::{self, Buttons, Edge};
use mslug_game::player::{controls, invuln, voice, weapons};
use mslug_game::{Entity, Memory, PlayerId};
use mslug_live::unported::Hits;
use neogeo_hw::cpu::m68k::{Bus, Cpu, StatusRegister};
use neogeo_hw::NeoGeoBus;
use std::collections::HashMap;
use std::sync::OnceLock;

pub mod cyclecase;
pub mod compare;
pub mod force;
pub mod poke;
pub mod cycles;
pub mod symbols;
pub mod system;

/// Work RAM seen as the ported game's `Memory`.
pub struct Ram<'a>(pub &'a mut [u8], pub u32);

impl<'a> Ram<'a> {
    pub fn new(ram: &'a mut [u8]) -> Self {
        Ram(ram, 0)
    }
}

impl Memory for Ram<'_> {
    fn read_u8(&mut self, addr: u32) -> u8 {
        self.0[(addr & 0xFFFF) as usize]
    }
    fn write_u8(&mut self, addr: u32, v: u8) {
        self.0[(addr & 0xFFFF) as usize] = v;
    }
    /// The second field accumulates the cycles counted by the routine.
    fn spend(&mut self, cycles: u32) {
        self.1 += cycles;
    }
}

/// Observable result of a call (besides the RAM).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Ret {
    None,
    /// Value in d0 (word).
    D0W(u16),
    /// Value in d0 (byte).
    D0B(u8),
    /// Success / failure (the original's C flag: C=0 success).
    Ok(bool),
    /// Yes / no (the original's C flag: C=1 yes).
    Yes(bool),
    /// Yes / no (C=1) and value in d0 (word).
    YesD0W(bool, u16),
    /// Value in d1 (byte).
    D1B(u8),
    /// Value in the whole of d0 (the original sets it to 0 with `moveq` before
    /// writing the result's byte/word, and the callers use the whole word or
    /// long).
    D0L(u32),
    /// Yes / no (C=1) and value in the whole of d0.
    YesD0L(bool, u32),
    /// Pointer in a1 (e.g. the player's entity, which the caller uses
    /// afterwards).
    A1(u32),
}

/// Pickup effects: in verification they are recorded, and the check requires
/// the ROM to have called the same routine (see `expect_calls`).
#[derive(Default)]
pub struct Fx {
    pub calls: Vec<(&'static str, u32)>,
}

impl<M: Memory> weapons::PickupEffects<M> for Fx {
    fn score_popup(&mut self, _: &mut M, _: PlayerId) {
        self.calls.push(("Score_Popup_ForPlayer", 0));
    }
    fn weapon_pickup_marker(&mut self, _: &mut M, _: PlayerId) {
        self.calls.push(("Entity_AllocByPlayerSlot", 0));
    }
}

impl<M: Memory> voice::Sound<M> for Fx {
    fn play(&mut self, _: &mut M, code: u16) {
        self.calls.push(("Sound_Request", u32::from(code)));
    }
}

/// Adapter: calls the Rust function with the arguments the original routine
/// receives in registers.
pub type Adapter = fn(&Cpu, &mut Ram, &mut Fx) -> Ret;

/// Routines called by the ported functions that are still in the ROM (compared
/// as "calls", not run on the Rust side). The last field extracts the argument
/// compared (0 = none).
pub type ArgFn = fn(&Cpu) -> u32;
pub const CALLEES: &[(u32, &str, ArgFn)] = &[
    (0x09_B9BA, "Score_Popup_ForPlayer", |_| 0),
    (0x09_B9F6, "Entity_AllocByPlayerSlot", |_| 0),
    (0x00_2352, "Sound_Request", |c| c.d[0] & 0xFFFF),
];

pub struct Port {
    pub entry: u32,
    pub original: &'static str,
    pub rust: &'static str,
    pub run: Adapter,
}

pub fn player_of(d0: u32) -> PlayerId {
    PlayerId::from_index(d0 as u8)
}

/// `InputEvtThunk_*` without a fixed pad → `input::pressed`.
macro_rules! evt {
    ($a:expr, $mask:expr, $edge:ident) => {
        Port { entry: $a, original: concat!("InputEvtThunk_", stringify!($a)), rust: "input::pressed",
               run: |c, m, _| Ret::Yes(input::pressed(m, e6(c), Buttons($mask), Edge::$edge)) }
    };
}

/// `InputEvtThunk_*` with a fixed pad → `input::player_pad_pressed`.
macro_rules! pad {
    ($a:expr, $p:ident, $mask:expr, $edge:ident) => {
        Port { entry: $a, original: concat!("InputEvtThunk_", stringify!($a)), rust: "input::player_pad_pressed",
               run: |_, m, _| Ret::Yes(input::player_pad_pressed(m, PlayerId::$p, Buttons($mask), Edge::$edge)) }
    };
}

pub const PORTS: &[Port] = &[
    Port { entry: 0x03_2B58, original: "Player_SetWeaponAndAmmo", rust: "player::weapons::set_weapon_and_ammo",
           run: |c, m, _| {
               weapons::set_weapon_and_ammo(m, player_of(c.d[0]), c.d[1] as u8, c.d[2] as u8);
               Ret::A1(Entity::player(player_of(c.d[0])).raw())
           } },
    Port { entry: 0x03_2BC6, original: "Player_RefillAmmoClamp999", rust: "player::weapons::refill_ammo",
           run: |c, m, _| { weapons::refill_ammo(m, player_of(c.d[0])); Ret::None } },
    Port { entry: 0x03_2C12, original: "Item_GiveAmmo_ToPlayer", rust: "player::weapons::give_ammo_from_item",
           run: |c, m, fx| { weapons::give_ammo_from_item(m, fx, player_of(c.d[0]), Entity::from_raw(c.a[6])); Ret::None } },
    Port { entry: 0x03_2C7E, original: "Item_GiveBombs_ToPlayer", rust: "player::weapons::give_bombs_from_item",
           run: |c, m, _| { weapons::give_bombs_from_item(m, player_of(c.d[0]), Entity::from_raw(c.a[6])); Ret::None } },
    Port { entry: 0x03_2FBA, original: "Player_GetAmmoOrFFFF", rust: "player::weapons::ammo_for_hud",
           run: |c, m, _| Ret::D0W(weapons::ammo_for_hud(m, Entity::from_raw(c.a[0]))) },
    Port { entry: 0x03_2FCE, original: "Player_GetBombs", rust: "Entity::bombs",
           run: |c, m, _| Ret::D0B(Entity::from_raw(c.a[0]).bombs(m)) },
    Port { entry: 0x03_2FD4, original: "Player_DecBombs", rust: "player::weapons::use_bomb",
           run: |c, m, _| Ret::Ok(weapons::use_bomb(m, Entity::from_raw(c.a[0]))) },
    Port { entry: 0x03_2CBA, original: "Player_StartInvuln5", rust: "player::invuln::start_pickup_blink",
           run: |c, m, _| { invuln::start_pickup_blink(m, Entity::from_raw(c.a[1])); Ret::None } },
    Port { entry: 0x03_2CC8, original: "Player_InvulnBlinkStep", rust: "player::invuln::blink_step",
           run: |c, m, _| { invuln::blink_step(m, Entity::from_raw(c.a[6])); Ret::None } },
    // --- player::voice
    Port { entry: 0x03_2D32, original: "Player_PlayWeaponMusicIfFlag", rust: "player::voice::announce_new_weapon",
           run: |c, m, fx| Ret::Yes(voice::announce_new_weapon(m, fx, e6(c))) },
    Port { entry: 0x03_2ED0, original: "Player_PlayLifeMusic", rust: "player::voice::play_life_sound",
           run: |c, m, fx| { voice::play_life_sound(m, fx, e6(c)); Ret::None } },
    // --- player::controls
    Port { entry: 0x03_2AEA, original: "Player_ConsumeFlag81", rust: "player::controls::grenade_limit_reached",
           run: |c, m, _| Ret::Yes(controls::grenade_limit_reached(m, e6(c))) },
    Port { entry: 0x03_2B1C, original: "Player_ConsumeFireFlag84", rust: "player::controls::shot_limit_reached",
           run: |c, m, _| Ret::Yes(controls::shot_limit_reached(m, e6(c))) },
    Port { entry: 0x03_2AFA, original: "Player_IncCounterAt81", rust: "player::controls::count_live_grenade",
           run: |c, m, _| { controls::count_live_grenade(m, e6(c)); Ret::None } },
    Port { entry: 0x03_2B36, original: "Player_IncCounterAt84", rust: "player::controls::count_live_shot",
           run: |c, m, _| { controls::count_live_shot(m, e6(c)); Ret::None } },
    Port { entry: 0x03_2E48, original: "Input_ForwardByFacing", rust: "player::controls::forward_held",
           run: |c, m, _| Ret::Yes(controls::forward_held(m, e6(c))) },
    Port { entry: 0x03_2E5A, original: "Input_BackwardByFacing", rust: "player::controls::backward_held",
           run: |c, m, _| Ret::Yes(controls::backward_held(m, e6(c))) },
    Port { entry: 0x03_2E90, original: "Input_DownPressed", rust: "player::controls::down_held",
           run: |c, m, _| Ret::Yes(controls::down_held(m, e6(c))) },
    Port { entry: 0x03_2E70, original: "Input_JumpOrFire", rust: "player::controls::up_jump_pressed",
           run: |c, m, _| Ret::Yes(controls::up_jump_pressed(m, e6(c))) },
    Port { entry: 0x03_2F3C, original: "Player_ReadDirNibble", rust: "player::controls::read_aim_airborne",
           run: |c, m, _| Ret::D0B(controls::read_aim_airborne(m, e6(c))) },
    Port { entry: 0x03_2F88, original: "Player_ReadFireNibble", rust: "player::controls::read_aim_grounded",
           run: |c, m, _| Ret::D0B(controls::read_aim_grounded(m, e6(c))) },
    Port { entry: 0x03_3172, original: "Player_DirNibbleToAction", rust: "player::controls::shot_action_for_aim",
           run: |c, m, _| Ret::D1B(controls::shot_action_for_aim(m, e6(c))) },
    Port { entry: 0x03_3034, original: "Input_FireByMode", rust: "player::controls::jump_held",
           run: |c, m, _| jump_ret(controls::jump_held(m, e6(c))) },
    Port { entry: 0x03_3080, original: "Input_JumpByMode", rust: "player::controls::jump_pressed",
           run: |c, m, _| jump_ret(controls::jump_pressed(m, e6(c))) },
    // --- input
    Port { entry: 0x05_D5B6, original: "InputLayout_ReadField2", rust: "input::horizontal_held",
           run: |c, m, _| Ret::D0L(u32::from(input::horizontal_held(m, e6(c)))) },
    evt!(0x05_CDA8, 0x10, Pressed), evt!(0x05_CDB4, 0x20, Pressed), evt!(0x05_CDC0, 0x40, Pressed),
    evt!(0x05_CDCC, 0x80, Pressed), evt!(0x05_CDD8, 0x30, Pressed), evt!(0x05_CDE4, 0x50, Pressed),
    evt!(0x05_CDF0, 0x70, Pressed), evt!(0x05_CDFC, 0xF0, Pressed), evt!(0x05_CE08, 0xE0, Pressed),
    evt!(0x05_CEEC, 0x01, Held), evt!(0x05_CEF8, 0x02, Held), evt!(0x05_CF04, 0x08, Held),
    evt!(0x05_CF10, 0x04, Held), evt!(0x05_CF1C, 0x0C, Held), evt!(0x05_CF2C, 0x09, Held),
    evt!(0x05_CF3C, 0x0A, Held), evt!(0x05_CF4C, 0x05, Held), evt!(0x05_CF5C, 0x06, Held),
    evt!(0x05_CF6C, 0x08, Pressed), evt!(0x05_CF78, 0x04, Pressed), evt!(0x05_CF84, 0x01, Pressed),
    evt!(0x05_CF90, 0x02, Pressed), evt!(0x05_CF9C, 0x0C, Pressed),
    pad!(0x05_CE14, P1, 0x10, Pressed), pad!(0x05_CE26, P1, 0x20, Pressed), pad!(0x05_CE38, P1, 0x40, Pressed),
    pad!(0x05_CE4A, P1, 0x80, Pressed), pad!(0x05_CE5C, P2, 0x10, Pressed), pad!(0x05_CE6E, P2, 0x20, Pressed),
    pad!(0x05_CE80, P2, 0x40, Pressed), pad!(0x05_CE92, P2, 0x80, Pressed),
    pad!(0x05_CEA4, P1, 0x01, Held), pad!(0x05_CEB6, P1, 0x02, Held), pad!(0x05_CEC8, P1, 0x08, Held),
    pad!(0x05_CEDA, P1, 0x04, Held),
];

pub fn e6(c: &Cpu) -> Entity {
    Entity::from_raw(c.a[6] & 0xFF_FFFF)
}

/// Jump: C=1 and d0 = direction + 1, or C=0 and d0 = 0.
pub fn jump_ret(dir: Option<u8>) -> Ret {
    match dir {
        Some(d) => Ret::YesD0L(true, u32::from(d) + 1),
        None => Ret::YesD0L(false, 0),
    }
}

pub fn rom_ret(kind: Ret, cpu: &Cpu) -> Ret {
    match kind {
        Ret::None => Ret::None,
        Ret::D0W(_) => Ret::D0W(cpu.d[0] as u16),
        Ret::D0B(_) => Ret::D0B(cpu.d[0] as u8),
        Ret::Ok(_) => Ret::Ok(cpu.sr.0 & 1 == 0),
        Ret::Yes(_) => Ret::Yes(cpu.sr.0 & 1 != 0),
        Ret::YesD0W(..) => Ret::YesD0W(cpu.sr.0 & 1 != 0, cpu.d[0] as u16),
        Ret::D1B(_) => Ret::D1B(cpu.d[1] as u8),
        Ret::D0L(_) => Ret::D0L(cpu.d[0]),
        Ret::YesD0L(..) => Ret::YesD0L(cpu.sr.0 & 1 != 0, cpu.d[0]),
        Ret::A1(_) => Ret::A1(cpu.a[1]),
    }
}


// ---------------------------------------------------------------------------
// Replacement in the program being run

/// Ported routines that call others still in the ROM (HUD, sound...). While
/// those are not ported they cannot be replaced: the Rust function cannot call
/// the ROM halfway through its execution.
pub const NEEDS_ROM_CALLEES: &[u32] = &[0x03_2C12, 0x03_2D32, 0x03_2ED0];

/// Rust functions that can replace their original routine.
///
/// For debugging, `MSLUG_MANUAL_ONLY=NAME[,NAME...]` limits the replacement to
/// the original routines whose name contains any of those texts, and
/// `MSLUG_MANUAL_SKIP=...` excludes those that contain it.
pub fn replaceable() -> impl Iterator<Item = &'static Port> {
    PORTS.iter().filter(|p| !NEEDS_ROM_CALLEES.contains(&p.entry) && selected(p.original))
}

/// Debug filters `MSLUG_MANUAL_ONLY` / `MSLUG_MANUAL_SKIP`.
pub fn selected(original: &str) -> bool {
    static LISTS: OnceLock<(Vec<String>, Vec<String>)> = OnceLock::new();
    let (only, skip) = LISTS.get_or_init(|| {
        let list = |v: &str| -> Vec<String> {
            std::env::var(v).map(|s| s.split(',').filter(|x| !x.is_empty()).map(String::from).collect()).unwrap_or_default()
        };
        (list("MSLUG_MANUAL_ONLY"), list("MSLUG_MANUAL_SKIP"))
    });
    (only.is_empty() || only.iter().any(|o| original.contains(o.as_str())))
        && !skip.iter().any(|o| original.contains(o.as_str()))
}

/// Index entry address -> ported function.
pub fn index() -> &'static HashMap<u32, &'static Port> {
    static IDX: OnceLock<HashMap<u32, &'static Port>> = OnceLock::new();
    IDX.get_or_init(|| replaceable().map(|p| (p.entry, p)).collect())
}

/// Runs the Rust function that replaces the routine starting at the current PC
/// and returns to the caller (like the original's `rts`). Its signature is
/// `mslug_code::InsFn`.
pub fn call_rust(cpu: &mut Cpu, bus: &mut NeoGeoBus) -> u32 {
    let (cpu, bus) = system::shared(cpu, bus);
    let pc = cpu.pc & 0xFF_FFFF;
    let p = index().get(&pc).expect("call_rust: address without a ported function");
    let exact = exact_cycles(cpu.pc & 0xFF_FFFF).then(|| original_cycles(cpu, bus));
    let check = cycles::wants(pc).then(|| original_cycles(cpu, bus));
    let mut fx = Fx::default();
    let mut ram = Ram::new(&mut bus.work_ram[..]);
    let ret = (p.run)(cpu, &mut ram, &mut fx);
    let spent = ram.1;
    debug_assert!(fx.calls.is_empty(), "{}: called the ROM", p.original);
    let ret_pc = bus.read32(cpu.a[7] & 0xFF_FFFF);
    apply_ret(cpu, ret, ret_pc);
    if let Some(orig) = check {
        cycles::record(pc, spent, Some(orig));
    } else {
        cycles::seen(pc, spent);
    }
    // As in `system::run_system`: what the routine counts (or, for debugging,
    // what the original takes).
    let total = exact.unwrap_or(spent);
    cycles::tally(pc, total, spent > 0);
    mslug_live::settle(mslug_live::advanced(), u64::from(total));
    total
}

/// `MSLUG_MANUAL_EXACT_CYCLES` (debugging): the call to the routine of `entry`
/// counts the cycles the original would have taken, to separate timing
/// differences from behaviour ones. With `1` (or empty), all of them, system
/// ones included; with hex ranges (`0619CA-062930,077190`), only the entries in
/// those ranges (e.g. those of a freshly ported batch, to see whether a
/// recording breaks because of its timing or its logic).
pub(crate) fn exact_cycles(entry: u32) -> bool {
    enum Exact {
        Off,
        All,
        Ranges(Vec<(u32, u32)>),
    }
    static ON: OnceLock<Exact> = OnceLock::new();
    let on = ON.get_or_init(|| match std::env::var("MSLUG_MANUAL_EXACT_CYCLES") {
        Err(_) => Exact::Off,
        Ok(v) if v.is_empty() || v == "1" => Exact::All,
        Ok(v) => {
            let h = |x: &str| u32::from_str_radix(x.trim().trim_start_matches('$').replace('_', "").as_str(), 16).ok();
            Exact::Ranges(
                v.split(',')
                    .filter_map(|r| match r.split_once('-') {
                        Some((a, b)) => Some((h(a)?, h(b)?)),
                        None => h(r).map(|a| (a, a)),
                    })
                    .collect(),
            )
        }
    });
    match on {
        Exact::Off => false,
        Exact::All => true,
        Exact::Ranges(r) => r.iter().any(|&(a, b)| (a..=b).contains(&entry)),
    }
}

/// Reference for debugging the replacement: runs the whole **original** routine
/// in a single step (with the interpreter), as atomic as [`call_rust`]. If
/// `lockstep-manual --atomic-ref` finds no differences, those of the normal
/// comparison are only timing.
pub fn call_rom_atomic(cpu: &mut Cpu, bus: &mut NeoGeoBus) -> u32 {
    let ret_sp = cpu.a[7].wrapping_add(4);
    let ret_pc = bus.read32(cpu.a[7] & 0xFF_FFFF) & 0xFF_FFFF;
    let mut c = 0u32;
    for _ in 0..1_000_000 {
        c += cpu.step(bus);
        if cpu.pc & 0xFF_FFFF == ret_pc && cpu.a[7] == ret_sp {
            break;
        }
    }
    c
}

/// Cycles of the original: runs it with the interpreter up to its `rts` and
/// undoes the effects (CPU and work RAM).
fn original_cycles(cpu: &mut Cpu, bus: &mut NeoGeoBus) -> u32 {
    let cpu0 = cpu.clone();
    let ram0 = bus.work_ram.clone();
    let ret_sp = cpu.a[7].wrapping_add(4);
    let ret_pc = bus.read32(cpu.a[7] & 0xFF_FFFF) & 0xFF_FFFF;
    let mut c = 0u32;
    for _ in 0..1_000_000 {
        c += cpu.step(bus);
        if cpu.pc & 0xFF_FFFF == ret_pc && cpu.a[7] == ret_sp {
            break;
        }
    }
    *cpu = cpu0;
    bus.work_ram = ram0;
    c
}

/// Leaves the CPU as the original routine does on returning: result in d0/d1 or
/// in the C flag (and X, which the original sets the same), and `rts` to
/// `ret_pc` (the return address on the stack).
pub fn apply_ret(cpu: &mut Cpu, ret: Ret, ret_pc: u32) {
    let flag = |cpu: &mut Cpu, on: bool| cpu.sr.set(StatusRegister::C | StatusRegister::X, on);
    match ret {
        Ret::None => {}
        Ret::D0W(v) => cpu.d[0] = (cpu.d[0] & 0xFFFF_0000) | u32::from(v),
        Ret::D0B(v) => cpu.d[0] = (cpu.d[0] & 0xFFFF_FF00) | u32::from(v),
        Ret::D1B(v) => cpu.d[1] = (cpu.d[1] & 0xFFFF_FF00) | u32::from(v),
        Ret::Ok(ok) => flag(cpu, !ok),
        Ret::Yes(y) => flag(cpu, y),
        Ret::YesD0W(y, v) => {
            cpu.d[0] = (cpu.d[0] & 0xFFFF_0000) | u32::from(v);
            flag(cpu, y);
        }
        Ret::D0L(v) => cpu.d[0] = v,
        Ret::A1(v) => cpu.a[1] = v,
        Ret::YesD0L(y, v) => {
            cpu.d[0] = v;
            flag(cpu, y);
        }
    }
    cpu.pc = ret_pc;
    cpu.a[7] = cpu.a[7].wrapping_add(4);
}

/// Replaces every routine that has a Rust function: calls
/// `set(address, call_rust)` for each one (e.g. with
/// `|a, f| prog.set_override(a, f)` on `mslug_code::Program`). Returns how
/// many.
pub fn install(set: impl FnMut(u32, fn(&mut Cpu, &mut NeoGeoBus) -> u32)) -> usize {
    install_with(set, call_rust)
}

/// Like [`install`], but with another function at each entry (e.g.
/// [`call_rom_atomic`]).
pub fn install_with(
    mut set: impl FnMut(u32, fn(&mut Cpu, &mut NeoGeoBus) -> u32),
    f: fn(&mut Cpu, &mut NeoGeoBus) -> u32,
) -> usize {
    let mut n = 0;
    for p in replaceable() {
        set(p.entry, f);
        n += 1;
    }
    n
}

/// Like [`install`], plus the ported system routines (boot, interrupts,
/// scheduler, frame loop: see [`system`]).
pub fn install_all(mut set: impl FnMut(u32, fn(&mut Cpu, &mut NeoGeoBus) -> u32)) -> usize {
    let mut n = install(&mut set);
    for &entry in system::system_index().keys() {
        set(entry, system::call_system);
        n += 1;
    }
    n
}

/// Report of the manual-only mode: where it stopped and why.
pub fn halt_report(pc: u32, frame: u32, cpu: &Cpu) -> String {
    if pc & neogeo_hw::audio::SOUND_STOP != 0 {
        return format!(
            "port only: stopped at frame {frame}; the BIOS sound program has reached\n  \
             an unported part, ${:04X} of the Z80 (crates/sound/src/bios.rs)",
            pc & 0xFFFF
        );
    }
    let ported = PORTS.iter().any(|p| p.entry == pc) || system::SYSTEM_PORTS.iter().any(|p| p.entry == pc);
    let mut s = format!(
        "manual port only: stopped at frame {frame}, PC ${pc:06X} = {}\n",
        symbols::describe(pc)
    );
    if ported {
        s += "  (routine ported but not replaceable yet: it calls unported routines)\n";
    } else {
        s += "  next routine to port in order to advance.\n";
    }
    s += &format!("  a6=${:06X} a7=${:06X}", cpu.a[6] & 0xFF_FFFF, cpu.a[7] & 0xFF_FFFF);
    s
}

/// Unported routines run in keep-going mode: those seen by the program (`hits`)
/// and those of the port's nested calls, without the `jmp`s that land inside
/// the same routine (their instructions are added to it).
pub fn unported(hits: &Hits) -> Hits {
    let mut all = hits.clone();
    for (pc, h) in system::nested_fallback() {
        all.entry(pc)
            .and_modify(|e| {
                e.frame = e.frame.min(h.frame);
                e.calls += h.calls;
                e.ins += h.ins;
                e.jumped_from = e.jumped_from.and(h.jumped_from);
            })
            .or_insert(h);
    }
    let routine = |pc| symbols::containing(pc).map(|(a, _)| a);
    let inner: Vec<u32> = all
        .iter()
        .filter(|&(&pc, h)| h.jumped_from.is_some_and(|f| f != pc && routine(f).is_some() && routine(f) == routine(pc)))
        .map(|(&pc, _)| pc)
        .collect();
    for pc in inner {
        // The origin may itself be another inner jump already removed: the
        // routine is still counted by its entry.
        let from = all[&pc].jumped_from.filter(|f| all.contains_key(f));
        if let Some(from) = from {
            let h = all.remove(&pc).unwrap_or_default();
            if let Some(e) = all.get_mut(&from) {
                e.ins += h.ins;
            }
        }
    }
    all
}

/// Report of the keep-going mode (`--keep-going`): all the unported routines
/// that were run from the ROM (including those they call inside,
/// even once), in order of first appearance. `native`: instructions of the
/// port.
pub fn keep_going_report(hits: &Hits, native: u64, top: usize) -> String {
    use std::fmt::Write;
    let mut v: Vec<_> = unported(hits).into_iter().collect();
    v.sort_by_key(|&(pc, h)| (h.frame, pc));
    let total = native + v.iter().map(|(_, h)| h.ins).sum::<u64>();
    let pct = if total == 0 { 100.0 } else { 100.0 * native as f64 / total as f64 };
    let mut s = String::new();
    let _ = writeln!(
        s,
        "--keep-going: {} unported routines used; instructions run by the port {pct:.2} % ({native} of {total})",
        v.len()
    );
    if !v.is_empty() {
        let _ = writeln!(s, "  first frame       calls   instructions  PC       routine");
    }
    for (pc, h) in v.iter().take(top) {
        let _ = writeln!(s, "  {:>12}  {:>9}  {:>13}  ${pc:06X}  {}", h.frame, h.calls, h.ins, symbols::describe(*pc));
    }
    if v.len() > top {
        let _ = writeln!(s, "  ... and {} more (--keep-top N)", v.len() - top);
    }
    s
}
