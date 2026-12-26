//! Base of the online multiplayer by lockstep: each machine runs the whole game
//! and only the inputs of each frame are exchanged.
//!
//! - Each peer sends its pad with a delay of `delay` frames
//!   ([`Lockstep::local`]): the input of frame `f` is sent on frame
//!   `f - delay`, which gives the network some margin without stopping the
//!   game.
//! - A frame is only run when the inputs of all the players are in
//!   ([`Lockstep::ready`]).
//! - Every `HASH_EVERY` frames [`Session::state_hash`] (`crate::Session`) is
//!   sent; if the other one's does not match, there is a mismatch.
//!
//! The transport is separate ([`Transport`]): an in-memory one ([`Loopback`])
//! for tests and a TCP one for the local network (`crate::lan`).
//!
//! The room is configured by whoever creates it ([`RoomSettings`]: speed,
//! lives, difficulty, weapon, cheats and delay); whoever joins plays with those
//! settings, because any difference changes the game.
//!
//! Before the first frame, with the machine still off, each one chooses a
//! character ([`Selection`]: stick, A to confirm, B to go back). When both are
//! ready, the host assigns the places ([`cast`]) and sends [`Message::Start`].
//! The BIOS boot, the coins and the STARTs (up to [`AUTO_END`]) are then run in
//! one go, without waiting for the network: both already know those inputs.

use crate::tweaks::Tweaks;
use crate::lang::tr;
use crate::{trf, FrameInputs, Pad};
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

/// Protocol version (in [`Message::Hello`]).
pub const PROTOCOL: u16 = 5;
/// How many frames between state comparisons.
pub const HASH_EVERY: u32 = 60;

/// Messages between peers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Greeting from whoever joins: protocol version, requested player (0 or
    /// 1), digest of the loaded ROM and BIOSes and of the port's code (they
    /// must match the room's).
    Hello { protocol: u16, player: u8, rom: u64, code: u64 },
    /// The room accepts: play with these settings from frame 0.
    Welcome { settings: RoomSettings },
    /// The room does not accept ([`Reject`]).
    Reject { reason: Reject },
    /// Leaves the game.
    Bye,
    /// Pad of `player` for frame `frame`.
    Input { frame: u32, player: u8, pad: Pad },
    /// Digest of the state at the start of `frame`.
    Hash { frame: u32, hash: u64 },
    Ping { t: u32 },
    Pong { t: u32 },
    /// Character selection: the one the sender wants and whether they are
    /// ready.
    Pick { choice: u8, ready: bool },
    /// Both are ready: characters (host, guest). Sent by the host, and the game
    /// starts.
    Start { cast: [u8; 2] },
}

impl Message {
    /// Binary encoding (little-endian, a tag and fixed fields).
    pub fn encode(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(16);
        match *self {
            Message::Hello { protocol, player, rom, code } => {
                v.push(1);
                v.extend(protocol.to_le_bytes());
                v.push(player);
                v.extend(rom.to_le_bytes());
                v.extend(code.to_le_bytes());
            }
            Message::Input { frame, player, pad } => {
                v.push(2);
                v.extend(frame.to_le_bytes());
                v.push(player);
                v.extend(pad.0.to_le_bytes());
            }
            Message::Hash { frame, hash } => {
                v.push(3);
                v.extend(frame.to_le_bytes());
                v.extend(hash.to_le_bytes());
            }
            Message::Ping { t } => {
                v.push(4);
                v.extend(t.to_le_bytes());
            }
            Message::Pong { t } => {
                v.push(5);
                v.extend(t.to_le_bytes());
            }
            Message::Welcome { settings } => {
                v.push(6);
                v.extend(settings.encode());
            }
            Message::Reject { reason } => {
                v.push(7);
                v.push(reason as u8);
            }
            Message::Bye => v.push(8),
            Message::Pick { choice, ready } => v.extend([9, choice, u8::from(ready)]),
            Message::Start { cast } => v.extend([10, cast[0], cast[1]]),
        }
        v
    }

    /// The opposite of [`encode`](Self::encode); `None` if not understood.
    pub fn decode(b: &[u8]) -> Option<Message> {
        let u16_at = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?));
        let u32_at = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
        let u64_at = |i: usize| Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?));
        Some(match *b.first()? {
            1 => Message::Hello { protocol: u16_at(1)?, player: *b.get(3)?, rom: u64_at(4)?, code: u64_at(12)? },
            2 => Message::Input { frame: u32_at(1)?, player: (*b.get(5)?).min(1), pad: Pad(u16_at(6)? & Pad::ALL) },
            3 => Message::Hash { frame: u32_at(1)?, hash: u64_at(5)? },
            4 => Message::Ping { t: u32_at(1)? },
            5 => Message::Pong { t: u32_at(1)? },
            6 => Message::Welcome { settings: RoomSettings::decode(b.get(1..)?)? },
            7 => Message::Reject { reason: Reject::from_u8(*b.get(1)?) },
            8 => Message::Bye,
            9 => Message::Pick { choice: (*b.get(1)?).min(1), ready: *b.get(2)? != 0 },
            10 => Message::Start { cast: [(*b.get(1)?).min(1), (*b.get(2)?).min(1)] },
            _ => return None,
        })
    }
}

/// Why a room does not accept someone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Reject {
    /// Another protocol version.
    Protocol = 1,
    /// Another ROM or other BIOSes.
    Rom = 2,
    /// Another version of the port (other ported routines).
    Code = 3,
    /// There are already two players.
    Full = 4,
    Other = 255,
}

impl Reject {
    fn from_u8(v: u8) -> Reject {
        match v {
            1 => Reject::Protocol,
            2 => Reject::Rom,
            3 => Reject::Code,
            4 => Reject::Full,
            _ => Reject::Other,
        }
    }

    /// Explanation for the player.
    pub fn text(self) -> &'static str {
        match self {
            Reject::Protocol => tr("La sala usa otra versión del multijugador: actualizad los dos a la misma versión.", "The room uses another multiplayer version: update both to the same version."),
            Reject::Rom => tr("La sala usa otra ROM u otras BIOS: tenéis que cargar los mismos ficheros.", "The room uses a different ROM or BIOS: you both need to load the same files."),
            Reject::Code => tr("La sala usa otra versión del port: actualizad los dos a la misma versión.", "The room uses another version of the game: update both to the same version."),
            Reject::Full => tr("La sala ya está llena.", "The room is already full."),
            Reject::Other => tr("La sala no ha aceptado la conexión.", "The room did not accept the connection."),
        }
    }
}

/// CPU cycles per frame at the smooth speed (double the arcade's); the accurate
/// one is 1.
pub const FLUID_CPU: u32 = 2;

/// Frames of the automatic online start: two coins (both credits go in through
/// slot 1) and then START of both players, so that the game starts with Marco
/// and Tarma. It goes in both players' inputs (both machines do it on the same
/// frame).
pub const AUTO_COINS: [u32; 2] = [600, 640];
pub const AUTO_START: [u32; 2] = [700, 740];
/// First frame on which COIN and START belong to the players again.
pub const AUTO_END: u32 = 760;

/// Buttons the automatic start adds to frame `frame` (on both pads).
pub fn auto_start(frame: u32) -> u16 {
    let pulse = |at: u32| (at..at + 8).contains(&frame);
    if AUTO_COINS.iter().any(|&f| pulse(f)) {
        Pad::COIN
    } else if AUTO_START.iter().any(|&f| pulse(f)) {
        Pad::START
    } else {
        0
    }
}

/// Characters (in the order of the game's places: player 1 is Marco and player
/// 2 Tarma).
pub const MARCO: u8 = 0;
pub const TARMA: u8 = 1;
pub const CHARACTERS: [&str; 2] = ["MARCO", "TARMA"];

/// Characters they play as (host, guest) by what each one has chosen. If both
/// choose the same one and the room does not allow it (`same_chars`), the host
/// keeps it.
pub fn cast(host: u8, guest: u8, same_chars: bool) -> [u8; 2] {
    let (host, guest) = (host.min(1), guest.min(1));
    if host != guest || same_chars {
        [host, guest]
    } else {
        [host, 1 - host]
    }
}

/// Character selection, before the first frame. Everything goes by player: 0 =
/// P1 (who creates the room), 1 = P2 (who joins).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// What each one has chosen and whether they are ready.
    pub choice: [u8; 2],
    pub ready: [bool; 2],
    /// Broken light: no hit box.
    pub cast: Option<[u8; 2]>,
    /// The room allows playing as the same character.
    pub same_chars: bool,
}

impl Selection {
    /// Who each one would play as right now (or the assignment already
    /// decided).
    pub fn cast_now(&self) -> [u8; 2] {
        self.cast.unwrap_or_else(|| cast(self.choice[0], self.choice[1], self.same_chars))
    }
}

/// Settings of a room: everything that changes the game. Both players play with
/// those of whoever creates it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomSettings {
    /// Lives, difficulty, weapon and cheats (without `swap_players`: each one
    /// plays their own soldier).
    pub tweaks: Tweaks,
    /// Smooth speed (CPU at double) or accurate (the arcade's).
    pub fluid: bool,
    /// Frames of input delay (margin for the network).
    pub delay: u8,
    /// Room cheat: both may choose the same character.
    pub same_chars: bool,
    /// BIOS country (0 Japan, 1 USA, 2 Europe; `None` = that of the loaded
    /// BIOS, which is the same on both sides).
    pub region: Option<u8>,
}

/// Regions that can be chosen in a room.
pub const REGIONS: [Option<u8>; 4] = [None, Some(2), Some(1), Some(0)];

/// Name of a room region.
pub fn region_name(r: Option<u8>) -> &'static str {
    match r {
        Some(0) => tr("Japón", "Japan"),
        Some(1) => tr("EE. UU.", "USA"),
        Some(_) => tr("Europa", "Europe"),
        None => "BIOS",
    }
}

/// Default delay (more than enough on a local network).
pub const DEFAULT_DELAY: u8 = 3;
/// Delays that can be chosen.
pub const DELAYS: [u8; 6] = [2, 3, 4, 6, 8, 10];

impl Default for RoomSettings {
    fn default() -> Self {
        RoomSettings { tweaks: Tweaks::default(), fluid: true, delay: DEFAULT_DELAY, same_chars: false, region: None }
    }
}

impl RoomSettings {
    /// With someone's cheats and speed (without swapping the pads).
    pub fn from_local(tweaks: Tweaks, fluid: bool) -> Self {
        RoomSettings { tweaks: Tweaks { swap_players: false, look: None, ..tweaks }, fluid, delay: DEFAULT_DELAY, same_chars: false, region: None }
    }

    /// Matching CPU speed (`Session::set_cpu_speed`).
    pub fn cpu_speed(&self) -> u32 {
        if self.fluid {
            FLUID_CPU
        } else {
            1
        }
    }

    /// 7 bytes: lives (0 = BIOS), difficulty (0xFF = BIOS), weapon (0 =
    /// pistol), flags (infinite lives, bombs and ammo, invincible, smooth, same
    /// character), delay, region plus one (0 = BIOS) and a spare one.
    pub fn encode(&self) -> [u8; 7] {
        let t = &self.tweaks;
        let flags = u8::from(t.infinite_lives)
            | u8::from(t.infinite_bombs) << 1
            | u8::from(t.infinite_ammo) << 2
            | u8::from(t.invincible) << 3
            | u8::from(self.fluid) << 4
            | u8::from(self.same_chars) << 5;
        [t.lives.unwrap_or(0), t.difficulty.unwrap_or(0xFF), t.weapon.unwrap_or(0), flags, self.delay, self.region.map_or(0, |r| r + 1), 0]
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        let b: &[u8; 7] = b.get(..7)?.try_into().ok()?;
        let f = |k: u8| b[3] & (1 << k) != 0;
        Some(RoomSettings {
            tweaks: Tweaks {
                lives: (1..=99).contains(&b[0]).then_some(b[0]),
                difficulty: (b[1] <= 7).then_some(b[1]),
                weapon: (1..=4).contains(&b[2]).then_some(b[2]),
                infinite_lives: f(0),
                infinite_bombs: f(1),
                infinite_ammo: f(2),
                invincible: f(3),
                swap_players: false,
                look: None,
            },
            fluid: f(4),
            delay: b[4].clamp(1, 30),
            same_chars: f(5),
            region: (1..=3).contains(&b[5]).then(|| b[5] - 1),
        })
    }

    /// "setting: value" lines to show the room.
    pub fn describe(&self) -> Vec<(&'static str, String)> {
        let t = &self.tweaks;
        let yes = |b: bool| if b { tr("Sí", "Yes") } else { "No" }.to_string();
        vec![
            (tr("Velocidad", "Speed"), if self.fluid { tr("Fluida", "Smooth") } else { tr("Precisa", "Accurate") }.to_string()),
            (tr("Región", "Region"), region_name(self.region).to_string()),
            (tr("Vidas al empezar", "Starting lives"), t.lives.map_or("BIOS".to_string(), |n| n.to_string())),
            (tr("Dificultad", "Difficulty"), t.difficulty.map_or("BIOS".to_string(), |n| trf!("Nivel {}", "Level {}", n + 1))),
            (tr("Arma al empezar", "Starting weapon"), weapon_name(t.weapon.unwrap_or(0)).to_string()),
            (tr("Vidas infinitas", "Infinite lives"), yes(t.infinite_lives)),
            (tr("Bombas infinitas", "Infinite bombs"), yes(t.infinite_bombs)),
            (tr("Munición infinita", "Infinite ammo"), yes(t.infinite_ammo)),
            (tr("Invencible", "Invincible"), yes(t.invincible)),
            (tr("Mismo personaje", "Same character"), yes(self.same_chars)),
            (tr("Retraso de red", "Network delay"), format!("{} frames", self.delay)),
        ]
    }
}

/// Name of a weapon (0 pistol, 1 S, 2 F, 3 R, 4 H).
pub fn weapon_name(w: u8) -> &'static str {
    match w {
        1 => tr("Escopeta (S)", "Shotgun (S)"),
        2 => tr("Lanzallamas (F)", "Flame Shot (F)"),
        3 => tr("Lanzacohetes (R)", "Rocket Launcher (R)"),
        4 => tr("Ametralladora pesada (H)", "Heavy Machine Gun (H)"),
        _ => tr("Pistola (original)", "Pistol (original)"),
    }
}

/// Message transport between peers (each `send` is a whole message; they arrive
/// in order and none is lost).
pub trait Transport {
    fn send(&mut self, msg: &[u8]);
    fn recv(&mut self) -> Option<Vec<u8>>;
    /// The connection has been cut.
    fn closed(&self) -> bool {
        false
    }
}

type Queue = Arc<Mutex<VecDeque<Vec<u8>>>>;

/// In-memory transport: two connected ends ([`Loopback::pair`]).
pub struct Loopback {
    tx: Queue,
    rx: Queue,
}

impl Loopback {
    pub fn pair() -> (Loopback, Loopback) {
        let (a, b): (Queue, Queue) = Default::default();
        (Loopback { tx: a.clone(), rx: b.clone() }, Loopback { tx: b, rx: a })
    }
}

impl Transport for Loopback {
    fn send(&mut self, msg: &[u8]) {
        if let Ok(mut q) = self.tx.lock() {
            q.push_back(msg.to_vec());
        }
    }
    fn recv(&mut self) -> Option<Vec<u8>> {
        self.rx.lock().ok()?.pop_front()
    }
}

/// Lockstep state of a peer.
pub struct Lockstep {
    /// Player controlled here (0 or 1).
    pub player: u8,
    /// Frames of delay of the local input.
    pub delay: u32,
    /// Next frame to run.
    next: u32,
    /// Next frame for which the local input is recorded.
    local_next: u32,
    pending: BTreeMap<u32, [Option<Pad>; 2]>,
    /// Own digests still to be compared (frame → digest).
    hashes: BTreeMap<u32, u64>,
    remote_hashes: BTreeMap<u32, u64>,
    /// First frame on which the state did not match.
    pub desync: Option<u32>,
    /// Characters decided (by player: host, guest).
    cast: Option<[u8; 2]>,
}

impl Lockstep {
    /// The first `free` frames (at least `delay`) go with both pads released:
    /// they run without waiting for the other one.
    pub fn new(player: u8, delay: u32, free: u32) -> Self {
        let free = free.max(delay);
        let mut pending = BTreeMap::new();
        for f in 0..free {
            pending.insert(f, [Some(Pad::default()); 2]);
        }
        Lockstep {
            player: player.min(1),
            delay,
            next: 0,
            local_next: free,
            pending,
            hashes: BTreeMap::new(),
            remote_hashes: BTreeMap::new(),
            desync: None,
            cast: None,
        }
    }

    /// Next frame to run.
    pub fn next_frame(&self) -> u32 {
        self.next
    }

    /// Another local input is due: at most `delay` frames ahead of the one
    /// being run (if the other one is slow, it waits instead of accumulating
    /// delay).
    pub fn wants_local(&self) -> bool {
        self.local_next <= self.next + self.delay
    }

    /// Records the local pad (for `delay` frames ahead) and returns the message
    /// to send.
    pub fn local(&mut self, pad: Pad) -> Message {
        let frame = self.local_next;
        self.local_next += 1;
        let pad = Pad(pad.0 & Pad::ALL);
        self.pending.entry(frame).or_default()[usize::from(self.player)] = Some(pad);
        Message::Input { frame, player: self.player, pad }
    }

    /// Handles a message from the other peer. Returns the reply, if any.
    pub fn receive(&mut self, msg: &Message) -> Option<Message> {
        match *msg {
            Message::Input { frame, player, pad } if player != self.player && frame >= self.next => {
                self.pending.entry(frame).or_default()[usize::from(player)] = Some(pad);
                None
            }
            Message::Hash { frame, hash } => {
                self.remote_hashes.insert(frame, hash);
                self.check_hashes();
                None
            }
            Message::Ping { t } => Some(Message::Pong { t }),
            _ => None,
        }
    }

    /// Inputs of the next frame if everyone's are in; once returned, the frame
    /// counts as run.
    pub fn ready(&mut self) -> Option<FrameInputs> {
        let e = self.pending.get(&self.next)?;
        let [Some(a), Some(b)] = *e else { return None };
        self.pending.remove(&self.next);
        // Until the automatic start ends, the players' COIN and START do not
        // count: nobody can start the game alone.
        let keep = if self.next < AUTO_END { Pad::ALL & !(Pad::COIN | Pad::START) } else { Pad::ALL };
        // Whoever plays as Tarma goes in player 2's place (unless both have the
        // same one: then each stays in their own).
        let (a, b) = match self.cast {
            Some([TARMA, MARCO]) => (b, a),
            _ => (a, b),
        };
        let auto = auto_start(self.next);
        self.next += 1;
        Some(FrameInputs { pads: [Pad(a.0 & keep | auto), Pad(b.0 & keep | auto)] })
    }

    /// Sets the characters (host, guest) before the first frame and, if both
    /// have the same one, turns on the look cheat (`tweaks::Tweaks::look`) for
    /// the whole game.
    pub fn set_cast(&mut self, c: [u8; 2]) {
        self.cast = Some(c);
        let look = (c[0] == c[1]).then_some(c[0]);
        crate::tweaks::set(Tweaks { look, ..crate::tweaks::get() });
    }

    /// Frames left of the automatic start (those that can be run in one go).
    pub fn boot_left(&self) -> u32 {
        AUTO_END.saturating_sub(self.next)
    }

    /// Notes the digest of the state at the start of `frame` (=
    /// `next_frame()`); returns the message to send if due.
    pub fn local_hash(&mut self, frame: u32, hash: u64) -> Option<Message> {
        if frame % HASH_EVERY != 0 {
            return None;
        }
        self.hashes.insert(frame, hash);
        self.check_hashes();
        Some(Message::Hash { frame, hash })
    }

    fn check_hashes(&mut self) {
        let both: Vec<u32> = self.hashes.keys().filter(|f| self.remote_hashes.contains_key(f)).copied().collect();
        for f in both {
            let (a, b) = (self.hashes.remove(&f), self.remote_hashes.remove(&f));
            if a != b && self.desync.is_none() {
                self.desync = Some(f);
            }
        }
    }
}

/// A peer with its transport: what the online game loop would do.
pub struct Peer<T: Transport> {
    pub lock: Lockstep,
    pub net: T,
    /// The other one has left ([`Message::Bye`]).
    pub left: bool,
    /// Character selection, until the game starts.
    sel: Selection,
    /// Pad of the previous refresh (the selection works by presses) and whether
    /// the first choice has been sent.
    last_pad: Pad,
    announced: bool,
}

impl<T: Transport> Peer<T> {
    pub fn new(player: u8, delay: u32, net: T) -> Self {
        let sel = Selection { choice: [MARCO, TARMA], ready: [false; 2], cast: None, same_chars: false };
        // Whatever is held on entering does not count as a press.
        Peer { lock: Lockstep::new(player, delay, AUTO_END), net, left: false, sel, last_pad: Pad(Pad::ALL), announced: false }
    }

    /// The room allows choosing the same character.
    pub fn with_same_chars(mut self, same: bool) -> Self {
        self.sel.same_chars = same;
        self
    }

    /// How the character selection is going.
    pub fn selection(&self) -> &Selection {
        &self.sel
    }

    /// The characters are decided: the machine can be turned on and
    /// [`Peer::tick`] called.
    pub fn started(&self) -> bool {
        self.sel.cast.is_some()
    }

    /// This peer's character (the one decided or the one it would get now).
    pub fn character(&self) -> u8 {
        self.sel.cast_now()[usize::from(self.lock.player)]
    }

    /// A refresh of the character selection: stick left (Marco) or right
    /// (Tarma), A or START to confirm and B to go back. Returns whether the
    /// other one has left.
    pub fn tick_pick(&mut self, pad: Pad) -> bool {
        let pressed = Pad(pad.0 & !self.last_pad.0);
        self.last_pad = pad;
        if pressed.has(Pad::LEFT) {
            self.choose(MARCO);
        } else if pressed.has(Pad::RIGHT) {
            self.choose(TARMA);
        }
        if pressed.has(Pad::A | Pad::START) {
            self.set_ready(true);
        } else if pressed.has(Pad::B) {
            self.set_ready(false);
        }
        if !self.announced {
            self.send_pick();
        }
        self.poll();
        self.left || self.net.closed()
    }

    /// Chooses a character (until confirmed).
    pub fn choose(&mut self, c: u8) {
        let p = usize::from(self.lock.player);
        if !self.started() && !self.sel.ready[p] && self.sel.choice[p] != c.min(1) {
            self.sel.choice[p] = c.min(1);
            self.send_pick();
        }
    }

    /// Confirms the choice (or withdraws it).
    pub fn set_ready(&mut self, ready: bool) {
        let p = usize::from(self.lock.player);
        if !self.started() && self.sel.ready[p] != ready {
            self.sel.ready[p] = ready;
            self.send_pick();
            self.try_start();
        }
    }

    fn send_pick(&mut self) {
        let p = usize::from(self.lock.player);
        self.announced = true;
        self.net.send(&Message::Pick { choice: self.sel.choice[p], ready: self.sel.ready[p] }.encode());
    }

    /// The host starts the game when both are ready.
    fn try_start(&mut self) {
        if self.lock.player == 0 && !self.started() && self.sel.ready == [true; 2] {
            let cast = self.sel.cast_now();
            self.net.send(&Message::Start { cast }.encode());
            self.start(cast);
        }
    }

    fn start(&mut self, cast: [u8; 2]) {
        self.sel.cast = Some(cast);
        self.lock.set_cast(cast);
    }

    /// Sends this frame's local pad and handles what was received.
    pub fn send_local(&mut self, pad: Pad) {
        let m = self.lock.local(pad);
        self.net.send(&m.encode());
    }

    /// Handles everything received.
    pub fn poll(&mut self) {
        while let Some(b) = self.net.recv() {
            if let Some(m) = Message::decode(&b) {
                match m {
                    Message::Bye => self.left = true,
                    Message::Pick { choice, ready } if !self.started() => {
                        let o = 1 - usize::from(self.lock.player);
                        self.sel.choice[o] = choice;
                        self.sel.ready[o] = ready;
                        self.try_start();
                    }
                    Message::Start { cast } if self.lock.player != 0 && !self.started() => self.start(cast),
                    _ => {}
                }
                if let Some(r) = self.lock.receive(&m) {
                    self.net.send(&r.encode());
                }
            }
        }
    }

    /// Notes and sends the digest of the state if due.
    pub fn hash(&mut self, hash: u64) {
        let f = self.lock.next_frame();
        if let Some(m) = self.lock.local_hash(f, hash) {
            self.net.send(&m.encode());
        }
    }

    /// A refresh of the game loop: sends the local pad, receives and, if both
    /// inputs are in, runs a frame with `step` (which returns the digest of the
    /// state after the frame).
    pub fn tick(&mut self, local: Pad, mut step: impl FnMut(FrameInputs) -> u64) -> Tick {
        // `delay` frames are always sent ahead: that margin absorbs the
        // variation of the network. This is why at most one frame is run:
        // rushing to make up for a stall would eat the margin and the next late
        // message would stop the game again.
        while self.lock.wants_local() {
            self.send_local(local);
        }
        self.poll();
        let mut stepped = 0;
        if let Some(i) = self.lock.ready() {
            let h = step(i);
            self.hash(h);
            stepped = 1;
        }
        Tick { stepped, ended: self.left || self.net.closed(), desync: self.lock.desync }
    }

    /// Automatic start ([`AUTO_END`]): runs frames with `step` while any are
    /// left and `more` allows it, without waiting for the network. Returns
    /// whether it has finished.
    pub fn boot(&mut self, mut more: impl FnMut() -> bool, mut step: impl FnMut(FrameInputs) -> u64) -> bool {
        while self.lock.boot_left() > 0 && more() {
            let Some(i) = self.lock.ready() else { break };
            let h = step(i);
            self.hash(h);
        }
        self.poll();
        self.lock.boot_left() == 0
    }

    /// Leaves the game (tells the other one).
    pub fn leave(&mut self) {
        self.net.send(&Message::Bye.encode());
        self.poll();
    }
}

/// Result of [`Peer::tick`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    /// Frames run (0 = waiting for the other one).
    pub stepped: u32,
    /// The other one has left or the connection has been cut.
    pub ended: bool,
    /// First frame on which the states did not match.
    pub desync: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_round_trip() {
        for m in [
            Message::Hello { protocol: PROTOCOL, player: 1, rom: 0xDEAD_BEEF_0123, code: 77 },
            Message::Welcome { settings: RoomSettings::default() },
            Message::Reject { reason: Reject::Rom },
            Message::Bye,
            Message::Input { frame: 12345, player: 1, pad: Pad(Pad::A | Pad::LEFT) },
            Message::Hash { frame: 60, hash: u64::MAX - 3 },
            Message::Ping { t: 7 },
            Message::Pong { t: 9 },
            Message::Pick { choice: TARMA, ready: true },
            Message::Start { cast: [TARMA, TARMA] },
        ] {
            assert_eq!(Message::decode(&m.encode()), Some(m));
        }
        assert_eq!(Message::decode(&[]), None);
        assert_eq!(Message::decode(&[2, 0]), None);
    }

    /// Peers already in a game, without the automatic start.
    fn pair(delay: u32) -> (Peer<Loopback>, Peer<Loopback>) {
        let (ta, tb) = Loopback::pair();
        let (mut a, mut b) = (Peer::new(0, delay, ta), Peer::new(1, delay, tb));
        a.lock = Lockstep::new(0, delay, delay);
        b.lock = Lockstep::new(1, delay, delay);
        (a, b)
    }

    /// Two peers over an in-memory transport run the same frames with the same
    /// inputs, even if one goes ahead.
    #[test]
    fn two_peers_agree() {
        let (mut a, mut b) = pair(3);
        let (mut ra, mut rb) = (Vec::new(), Vec::new());
        for f in 0..200u32 {
            // A always sends; B skips some turns (slow network).
            a.send_local(Pad((f % 7) as u16));
            a.poll();
            while let Some(i) = a.lock.ready() {
                ra.push(i);
            }
            if f % 5 != 4 {
                b.send_local(Pad((f % 11) as u16 | Pad::B));
            }
            b.poll();
            while let Some(i) = b.lock.ready() {
                rb.push(i);
            }
            a.poll();
            while let Some(i) = a.lock.ready() {
                ra.push(i);
            }
        }
        let n = ra.len().min(rb.len());
        assert!(n > 100);
        assert_eq!(ra[..n], rb[..n]);
        // Delay: the first 3 frames go released.
        assert_eq!(ra[0], FrameInputs::default());
        assert_eq!(ra[3].pads[0], Pad(0));
        assert_eq!(ra[4].pads[0], Pad(1));
    }

    #[test]
    fn settings_round_trip() {
        let s = RoomSettings {
            tweaks: Tweaks { lives: Some(9), difficulty: Some(0), weapon: Some(4), infinite_bombs: true, invincible: true, ..Tweaks::default() },
            fluid: false,
            delay: 6,
            same_chars: true,
            region: Some(0),
        };
        assert_eq!(RoomSettings::decode(&s.encode()), Some(s));
        assert_eq!(RoomSettings::decode(&RoomSettings::default().encode()), Some(RoomSettings::default()));
        // Swapping the pads does not travel: each one plays their own soldier.
        let t = RoomSettings::from_local(Tweaks { swap_players: true, ..Tweaks::default() }, true);
        assert!(!t.tweaks.swap_players);
    }

    /// `tick` does not advance the local input more than `delay` frames even if
    /// the other one does not answer, and both run the same.
    #[test]
    fn tick_waits_and_agrees() {
        let (mut a, mut b) = pair(3);
        let mut sa = Vec::new();
        for f in 0..20 {
            a.tick(Pad(f), |i| {
                sa.push(i);
                0
            });
        }
        // Without B only the released frames at the start go through.
        assert_eq!(sa.len(), 3);
        let mut sb = Vec::new();
        for f in 0..100u16 {
            let t = b.tick(Pad(f | Pad::B), |i| {
                sb.push(i);
                0
            });
            assert!(!t.ended && t.desync.is_none());
            a.tick(Pad(f), |i| {
                sa.push(i);
                0
            });
        }
        let n = sa.len().min(sb.len());
        assert!(n > 90, "{n}");
        assert_eq!(sa[..n], sb[..n]);
        b.leave();
        assert!(a.tick(Pad(0), |_| 0).ended);
    }

    /// One direction of a simulated network: each message takes its time and
    /// they arrive in order. The test keeps the clock, in microseconds.
    #[derive(Default)]
    struct Wire {
        now: u64,
        last: u64,
        seed: u64,
        /// Minimum latency, variation and what Wi-Fi power saving holds back
        /// (it only delivers every so many microseconds; 0 = no).
        base: u64,
        jitter: u64,
        hold: u64,
        q: VecDeque<(u64, Vec<u8>)>,
    }

    struct Simulated {
        tx: Arc<Mutex<Wire>>,
        rx: Arc<Mutex<Wire>>,
    }

    impl Transport for Simulated {
        fn send(&mut self, msg: &[u8]) {
            let mut w = self.tx.lock().unwrap();
            w.seed ^= w.seed << 13;
            w.seed ^= w.seed >> 7;
            w.seed ^= w.seed << 17;
            let mut at = w.now + w.base + w.seed % (w.jitter + 1);
            if w.hold > 0 {
                at = at.div_ceil(w.hold) * w.hold;
            }
            w.last = w.last.max(at);
            let at = w.last;
            w.q.push_back((at, msg.to_vec()));
        }
        fn recv(&mut self) -> Option<Vec<u8>> {
            let mut w = self.rx.lock().unwrap();
            if w.q.front()?.0 > w.now {
                return None;
            }
            w.q.pop_front().map(|m| m.1)
        }
    }

    /// Plays a minute between two devices on that network (milliseconds) and
    /// returns the frames run and the refreshes lost by the first one, after
    /// one second of margin.
    fn simulate(delay: u32, base: u64, jitter: u64, hold: u64) -> (u32, u32) {
        const FRAME: u64 = 16_896;
        let wire = |seed| Arc::new(Mutex::new(Wire { seed, base: base * 1000, jitter: jitter * 1000, hold: hold * 1000, ..Wire::default() }));
        let (ab, ba) = (wire(0x1234_5678_9ABC), wire(0xFEDC_BA98_7654));
        let ta = Simulated { tx: ab.clone(), rx: ba.clone() };
        let tb = Simulated { tx: ba.clone(), rx: ab.clone() };
        let mut peers = [Peer::new(0, delay, ta), Peer::new(1, delay, tb)];
        for (i, p) in peers.iter_mut().enumerate() {
            p.lock = Lockstep::new(i as u8, delay, delay);
        }
        let mut next = [0, 7_000];
        let (mut frames, mut lost) = (0, 0);
        while next[0] < 61_000_000 {
            let i = usize::from(next[1] < next[0]);
            let now = next[i];
            ab.lock().unwrap().now = now;
            ba.lock().unwrap().now = now;
            let t = peers[i].tick(Pad(0), |_| 0);
            if i == 0 && now > 1_000_000 {
                frames += t.stepped;
                lost += u32::from(t.stepped == 0);
            }
            next[i] += FRAME;
        }
        (frames, lost)
    }

    /// The room's delay absorbs the variation of a normal Wi-Fi: not a single
    /// refresh lost, and it does not run faster than it should either.
    #[test]
    fn delay_absorbs_jitter() {
        for (delay, base, jitter) in [(2, 3, 5), (3, 3, 5), (3, 3, 30), (3, 10, 20), (6, 20, 60)] {
            let (frames, lost) = simulate(delay, base, jitter, 0);
            assert!((3550..=3552).contains(&frames), "{frames} frames");
            assert_eq!(lost, 0, "delay {delay}, network from {base} to {} ms", base + jitter);
        }
        // No short delay can cover a Wi-Fi in power saving: that is why the app
        // keeps it awake (`GameActivity`).
        assert!(simulate(3, 3, 5, 100).1 > 1000);
    }

    #[test]
    fn cast_rules() {
        assert_eq!(cast(TARMA, MARCO, false), [TARMA, MARCO]);
        // Same character without the cheat: the host keeps it.
        assert_eq!(cast(TARMA, TARMA, false), [TARMA, MARCO]);
        assert_eq!(cast(MARCO, MARCO, false), [MARCO, TARMA]);
        assert_eq!(cast(TARMA, TARMA, true), [TARMA, TARMA]);
    }

    /// The host chooses Tarma and the guest Marco: it does not start until both
    /// confirm, the start does not wait for the network, and then the host's
    /// pad goes to place 2 on both machines.
    #[test]
    fn pick_then_boot() {
        let (ta, tb) = Loopback::pair();
        let (mut a, mut b) = (Peer::new(0, 2, ta), Peer::new(1, 2, tb));
        let none = Pad(0);
        a.tick_pick(Pad(Pad::A)); // held on entering: does not count
        b.tick_pick(none);
        assert!(!a.selection().ready[0]);
        a.tick_pick(none);
        a.tick_pick(Pad(Pad::RIGHT));
        b.tick_pick(Pad(Pad::LEFT));
        a.tick_pick(Pad(Pad::A));
        // Once confirmed, the stick changes nothing; B withdraws it.
        a.tick_pick(Pad(Pad::LEFT));
        assert_eq!(a.selection().choice, [TARMA, MARCO]);
        a.tick_pick(Pad(Pad::B));
        assert!(!a.selection().ready[0]);
        a.tick_pick(Pad(Pad::START));
        assert!(!a.started() && !b.started());
        b.tick_pick(none);
        assert_eq!(b.selection().ready, [true, false]);
        b.tick_pick(Pad(Pad::A));
        a.tick_pick(none);
        b.tick_pick(none);
        assert!(a.started() && b.started());
        assert_eq!((a.character(), b.character()), (TARMA, MARCO));
        let (mut ra, mut rb) = (Vec::new(), Vec::new());
        assert!(!a.boot(|| false, |_| 0));
        assert!(a.boot(|| true, |i| { ra.push(i); 0 }));
        assert!(b.boot(|| true, |i| { rb.push(i); 0 }));
        assert_eq!(ra.len(), AUTO_END as usize);
        assert_eq!(ra[AUTO_COINS[0] as usize].pads, [Pad(Pad::COIN); 2]);
        for _ in 0..20 {
            a.tick(Pad(Pad::A), |i| { ra.push(i); 0 });
            b.tick(Pad(Pad::B), |i| { rb.push(i); 0 });
        }
        let n = ra.len().min(rb.len());
        assert!(n > AUTO_END as usize + 10);
        assert_eq!(ra[..n], rb[..n]);
        assert_eq!(ra[n - 1].pads, [Pad(Pad::B), Pad(Pad::A)]);
        crate::tweaks::set(Tweaks::default());
    }

    #[test]
    fn desync_detected() {
        let mut l = Lockstep::new(0, 2, 2);
        l.local_hash(0, 1);
        l.receive(&Message::Hash { frame: 0, hash: 1 });
        assert_eq!(l.desync, None);
        l.local_hash(60, 5);
        l.receive(&Message::Hash { frame: 60, hash: 6 });
        assert_eq!(l.desync, Some(60));
    }
}
