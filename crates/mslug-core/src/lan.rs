//! Local network multiplayer: rooms announced over UDP and games over TCP.
//!
//! - Whoever creates the room ([`Host`]) listens on [`GAME_PORT`] (TCP) and
//!   answers on [`FIND_PORT`] (UDP) those looking for rooms, with its name and
//!   settings ([`RoomInfo`]).
//! - Whoever searches ([`Browser`]) asks every half second by broadcast to the
//!   network, to this same machine (two games on the same PC) and to that of
//!   the Android emulator's host (`10.0.2.2`), and gathers the answers.
//! - To join ([`Joining`]) it connects over TCP and sends [`Message::Hello`];
//!   the room answers [`Message::Welcome`] with its settings, or
//!   [`Message::Reject`]. From there on, both play from frame 0 with [`Peer`]
//!   over [`TcpTransport`].
//!
//! Nothing blocks: `poll` is called on each refresh of the interface.

use crate::lang::tr;
use crate::netplay::{Message, Peer, Reject, RoomSettings, Transport, PROTOCOL};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

/// TCP port of the games.
pub const GAME_PORT: u16 = 47210;
/// UDP port where the rooms answer those looking for them.
pub const FIND_PORT: u16 = 47211;
/// Header of the search datagrams.
const MAGIC: &[u8; 4] = b"MSLG";
/// How often it asks again and when a room is considered lost.
const QUERY_EVERY: Duration = Duration::from_millis(500);
const ROOM_TTL: Duration = Duration::from_millis(5000);
/// Time for the greeting after connecting.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Maximum length of a room's name (bytes).
pub const NAME_MAX: usize = 32;

/// Framed messages (2 length bytes, little-endian) over TCP, non-blocking.
pub struct TcpTransport {
    s: TcpStream,
    rbuf: Vec<u8>,
    wbuf: Vec<u8>,
    closed: bool,
}

impl TcpTransport {
    pub fn new(s: TcpStream) -> io::Result<Self> {
        s.set_nodelay(true)?;
        s.set_nonblocking(true)?;
        Ok(TcpTransport { s, rbuf: Vec::new(), wbuf: Vec::new(), closed: false })
    }

    fn flush(&mut self) {
        while !self.wbuf.is_empty() && !self.closed {
            match self.s.write(&self.wbuf) {
                Ok(0) => self.closed = true,
                Ok(n) => {
                    self.wbuf.drain(..n);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.closed = true,
            }
        }
    }

    fn fill(&mut self) {
        let mut b = [0u8; 4096];
        while !self.closed {
            match self.s.read(&mut b) {
                Ok(0) => self.closed = true,
                Ok(n) => self.rbuf.extend_from_slice(&b[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.closed = true,
            }
        }
    }

    /// Address of the other end.
    pub fn peer_addr(&self) -> Option<SocketAddr> {
        self.s.peer_addr().ok()
    }
}

impl Transport for TcpTransport {
    fn send(&mut self, msg: &[u8]) {
        let n = msg.len().min(u16::MAX as usize) as u16;
        self.wbuf.extend(n.to_le_bytes());
        self.wbuf.extend_from_slice(&msg[..n as usize]);
        self.flush();
    }

    fn recv(&mut self) -> Option<Vec<u8>> {
        self.flush();
        if self.rbuf.len() < 2 {
            self.fill();
        }
        let n = usize::from(u16::from_le_bytes(self.rbuf.get(..2)?.try_into().ok()?));
        if self.rbuf.len() < 2 + n {
            self.fill();
            if self.rbuf.len() < 2 + n {
                return None;
            }
        }
        let m = self.rbuf[2..2 + n].to_vec();
        self.rbuf.drain(..2 + n);
        Some(m)
    }

    fn closed(&self) -> bool {
        // What has already arrived can be read even after it is closed.
        self.closed && self.rbuf.len() < 2
    }
}

/// What a room tells about itself to whoever searches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomInfo {
    /// Random identifier (so as not to repeat the room if it answers over two
    /// paths).
    pub id: u32,
    pub name: String,
    /// TCP port of the game.
    pub port: u16,
    pub settings: RoomSettings,
    pub protocol: u16,
    /// Digests of the ROM and the BIOSes and of the port's code.
    pub rom: u64,
    pub code: u64,
    /// Already playing with someone.
    pub full: bool,
}

impl RoomInfo {
    fn encode(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(64);
        v.extend_from_slice(MAGIC);
        v.push(2);
        v.extend(self.protocol.to_le_bytes());
        v.extend(self.id.to_le_bytes());
        v.extend(self.port.to_le_bytes());
        v.extend(self.rom.to_le_bytes());
        v.extend(self.code.to_le_bytes());
        v.push(u8::from(self.full));
        v.extend(self.settings.encode());
        let name = truncate(&self.name, NAME_MAX);
        v.push(name.len() as u8);
        v.extend_from_slice(name.as_bytes());
        v
    }

    fn decode(b: &[u8]) -> Option<Self> {
        if b.get(..4)? != MAGIC || *b.get(4)? != 2 {
            return None;
        }
        let u16_at = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?));
        let u32_at = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
        let u64_at = |i: usize| Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?));
        let settings = RoomSettings::decode(b.get(30..37)?)?;
        let n = usize::from(*b.get(37)?);
        let name = String::from_utf8_lossy(b.get(38..38 + n)?).into_owned();
        Some(RoomInfo {
            protocol: u16_at(5)?,
            id: u32_at(7)?,
            port: u16_at(11)?,
            rom: u64_at(13)?,
            code: u64_at(21)?,
            full: *b.get(29)? != 0,
            settings,
            name,
        })
    }

    /// Why it cannot be joined from here (`None` = it can).
    pub fn problem(&self, rom: u64, code: u64) -> Option<Reject> {
        if self.full {
            Some(Reject::Full)
        } else if self.protocol != PROTOCOL {
            Some(Reject::Protocol)
        } else if self.rom != rom {
            Some(Reject::Rom)
        } else if self.code != code {
            Some(Reject::Code)
        } else {
            None
        }
    }
}

/// Address of this machine on the local network (to show it in the room). Sends
/// nothing: it only asks the system which interface it would use.
pub fn local_ip() -> Option<IpAddr> {
    let u = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    u.connect((Ipv4Addr::new(192, 168, 255, 255), 9)).ok()?;
    let ip = u.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

/// Cuts `s` to `max` bytes without splitting a character.
pub fn truncate(s: &str, max: usize) -> &str {
    let mut n = s.len().min(max);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    &s[..n]
}

/// Online game ready: the peer, which player is played here and the room's
/// settings.
pub struct Joined {
    pub peer: Peer<TcpTransport>,
    pub player: u8,
    pub settings: RoomSettings,
    /// Address of the other one (to show it).
    pub other: Option<SocketAddr>,
}

/// Open room: waits for the second player.
pub struct Host {
    listener: TcpListener,
    udp: Option<UdpSocket>,
    pub info: RoomInfo,
    /// Connections that have not greeted yet.
    pending: Vec<(TcpTransport, Instant)>,
    /// Last rejection (to show it).
    pub last_reject: Option<(Reject, Option<SocketAddr>)>,
}

impl Host {
    /// Opens the room. Fails if the port is already in use (another room on
    /// this machine).
    pub fn open(name: &str, settings: RoomSettings, rom: u64, code: u64) -> io::Result<Host> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, GAME_PORT))?;
        listener.set_nonblocking(true)?;
        // Without the search port the room still works, but it can only be
        // joined by typing the address.
        let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, FIND_PORT)).and_then(|u| u.set_nonblocking(true).map(|()| u)).ok();
        let id = random_id();
        let info = RoomInfo {
            id,
            name: truncate(name.trim(), NAME_MAX).to_string(),
            port: GAME_PORT,
            settings,
            protocol: PROTOCOL,
            rom,
            code,
            full: false,
        };
        Ok(Host { listener, udp, info, pending: Vec::new(), last_reject: None })
    }

    /// Answers those searching, accepts connections and, when someone valid
    /// greets, returns the game (the host is player 1).
    pub fn poll(&mut self) -> Option<Joined> {
        if let Some(u) = &self.udp {
            let mut b = [0u8; 512];
            while let Ok((n, from)) = u.recv_from(&mut b) {
                if b[..n].starts_with(MAGIC) && b.get(4) == Some(&1) {
                    let _ = u.send_to(&self.info.encode(), from);
                }
            }
        }
        while let Ok((s, _)) = self.listener.accept() {
            if let Ok(t) = TcpTransport::new(s) {
                self.pending.push((t, Instant::now()));
            }
        }
        let mut i = 0;
        while i < self.pending.len() {
            let (t, since) = &mut self.pending[i];
            let mut verdict = None;
            if let Some(b) = t.recv() {
                verdict = Some(match Message::decode(&b) {
                    Some(Message::Hello { protocol, rom, code, .. }) => {
                        if protocol != PROTOCOL {
                            Err(Reject::Protocol)
                        } else if rom != self.info.rom {
                            Err(Reject::Rom)
                        } else if code != self.info.code {
                            Err(Reject::Code)
                        } else {
                            Ok(())
                        }
                    }
                    _ => Err(Reject::Other),
                });
            } else if t.closed() || since.elapsed() > HELLO_TIMEOUT {
                self.pending.swap_remove(i);
                continue;
            }
            match verdict {
                None => i += 1,
                Some(Err(r)) => {
                    let (mut t, _) = self.pending.swap_remove(i);
                    self.last_reject = Some((r, t.peer_addr()));
                    t.send(&Message::Reject { reason: r }.encode());
                }
                Some(Ok(())) => {
                    let (mut t, _) = self.pending.swap_remove(i);
                    t.send(&Message::Welcome { settings: self.info.settings }.encode());
                    let other = t.peer_addr();
                    // To latecomers: full.
                    for (mut o, _) in self.pending.drain(..) {
                        o.send(&Message::Reject { reason: Reject::Full }.encode());
                    }
                    self.info.full = true;
                    let peer = Peer::new(0, u32::from(self.info.settings.delay), t).with_same_chars(self.info.settings.same_chars);
                    return Some(Joined { peer, player: 0, settings: self.info.settings, other });
                }
            }
        }
        None
    }
}

/// Random number without dependencies (time and stack address).
fn random_id() -> u32 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let x = &t as *const u64 as u64;
    let mut h = t ^ x.rotate_left(32) ^ u64::from(std::process::id());
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h as u32
}

/// Room found and where it is.
#[derive(Clone, Debug)]
pub struct Found {
    pub info: RoomInfo,
    pub addr: SocketAddr,
    seen: Instant,
}

/// Looks for rooms on the local network.
pub struct Browser {
    udp: UdpSocket,
    last: Option<Instant>,
    rooms: Vec<Found>,
    /// Addresses asked besides the broadcast.
    pub extra: Vec<IpAddr>,
}

impl Browser {
    pub fn new() -> io::Result<Browser> {
        let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        udp.set_nonblocking(true)?;
        udp.set_broadcast(true)?;
        let extra = vec![IpAddr::V4(Ipv4Addr::LOCALHOST), IpAddr::V4(Ipv4Addr::new(10, 0, 2, 2))];
        Ok(Browser { udp, last: None, rooms: Vec::new(), extra })
    }

    /// Asks if it is time and collects answers.
    pub fn poll(&mut self) {
        if self.last.is_none_or(|t| t.elapsed() >= QUERY_EVERY) {
            self.last = Some(Instant::now());
            let q = [MAGIC[0], MAGIC[1], MAGIC[2], MAGIC[3], 1];
            let _ = self.udp.send_to(&q, (Ipv4Addr::BROADCAST, FIND_PORT));
            for a in &self.extra {
                let _ = self.udp.send_to(&q, (*a, FIND_PORT));
            }
        }
        let mut b = [0u8; 512];
        while let Ok((n, from)) = self.udp.recv_from(&mut b) {
            let Some(info) = RoomInfo::decode(&b[..n]) else { continue };
            let addr = SocketAddr::new(from.ip(), info.port);
            match self.rooms.iter_mut().find(|r| r.info.id == info.id) {
                // The same room over another path: the first address stays.
                Some(r) => {
                    r.info = info;
                    r.seen = Instant::now();
                }
                None => self.rooms.push(Found { info, addr, seen: Instant::now() }),
            }
        }
        self.rooms.retain(|r| r.seen.elapsed() < ROOM_TTL);
    }

    pub fn rooms(&self) -> &[Found] {
        &self.rooms
    }
}

/// Joining a room.
pub struct Joining {
    t: TcpTransport,
    since: Instant,
    addr: SocketAddr,
}

/// How [`Joining::poll`] is going.
pub enum JoinState {
    Waiting,
    Joined(Joined),
    Rejected(Reject),
    Failed(String),
}

impl Joining {
    /// Connects (waits 3 s at most) and greets.
    pub fn start(addr: SocketAddr, rom: u64, code: u64) -> io::Result<Joining> {
        let s = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
        let mut t = TcpTransport::new(s)?;
        t.send(&Message::Hello { protocol: PROTOCOL, player: 1, rom, code }.encode());
        Ok(Joining { t, since: Instant::now(), addr })
    }

    pub fn poll(mut self) -> (Option<Joining>, JoinState) {
        match self.t.recv().as_deref().map(Message::decode) {
            Some(Some(Message::Welcome { settings })) => {
                let other = Some(self.addr);
                let peer = Peer::new(1, u32::from(settings.delay), self.t).with_same_chars(settings.same_chars);
                (None, JoinState::Joined(Joined { peer, player: 1, settings, other }))
            }
            Some(Some(Message::Reject { reason })) => (None, JoinState::Rejected(reason)),
            Some(_) => (None, JoinState::Failed(tr("La sala ha contestado algo que no se entiende.", "The room sent an answer that makes no sense.").into())),
            None if self.t.closed() => (None, JoinState::Failed(tr("La sala ha cerrado la conexión.", "The room closed the connection.").into())),
            None if self.since.elapsed() > HELLO_TIMEOUT => (None, JoinState::Failed(tr("La sala no contesta.", "The room is not answering.").into())),
            None => (Some(self), JoinState::Waiting),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netplay::Transport;
    use crate::Pad;
    use crate::tweaks::Tweaks;

    #[test]
    fn room_info_round_trip() {
        let r = RoomInfo {
            id: 0xABCD_1234,
            name: "Sala de prueba · ñ".into(),
            port: GAME_PORT,
            settings: RoomSettings { tweaks: Tweaks { lives: Some(5), ..Tweaks::default() }, fluid: false, delay: 4, same_chars: true, region: Some(1) },
            protocol: PROTOCOL,
            rom: 1,
            code: 2,
            full: true,
        };
        assert_eq!(RoomInfo::decode(&r.encode()), Some(r));
        assert_eq!(truncate("añb", 2), "a");
    }

    /// linear interpolation between points
    #[test]
    #[ignore]
    fn host_find_join_play() {
        let settings = RoomSettings { delay: 2, ..RoomSettings::default() };
        let mut host = Host::open("prueba", settings, 7, 9).unwrap();
        let mut br = Browser::new().unwrap();
        let t0 = Instant::now();
        let found = loop {
            host.poll();
            br.poll();
            if let Some(f) = br.rooms().first() {
                break f.clone();
            }
            assert!(t0.elapsed() < Duration::from_secs(5), "the room does not show up");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(found.info.name, "prueba");
        assert_eq!(found.info.problem(7, 9), None);
        assert_eq!(found.info.problem(8, 9), Some(Reject::Rom));
        // With another ROM, rejection.
        let mut j = Some(Joining::start(found.addr, 8, 9).unwrap());
        let r = loop {
            host.poll();
            let (next, st) = j.take().unwrap().poll();
            match st {
                JoinState::Waiting => j = next,
                st => break st,
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(matches!(r, JoinState::Rejected(Reject::Rom)));
        // With the right one, it joins.
        let mut j = Some(Joining::start(found.addr, 7, 9).unwrap());
        let (mut a, mut b) = loop {
            let h = host.poll();
            let (next, st) = j.take().unwrap().poll();
            match (st, h) {
                (JoinState::Waiting, None) => j = next,
                (JoinState::Joined(b), Some(a)) => break (a, b),
                (JoinState::Joined(b), None) => {
                    let a = loop {
                        if let Some(a) = host.poll() {
                            break a;
                        }
                    };
                    break (a, b);
                }
                (JoinState::Waiting, Some(a)) => {
                    let mut jj = next.unwrap();
                    let b = loop {
                        let (n, st) = jj.poll();
                        match st {
                            JoinState::Joined(b) => break b,
                            JoinState::Waiting => jj = n.unwrap(),
                            _ => panic!("cannot join"),
                        }
                    };
                    break (a, b);
                }
                _ => panic!("cannot join"),
            }
        };
        assert_eq!((a.player, b.player), (0, 1));
        assert_eq!(b.settings, settings);
        // Well beyond the automatic start (which does not use the network).
        const N: usize = crate::netplay::AUTO_END as usize + 200;
        let (mut ra, mut rb) = (Vec::new(), Vec::new());
        let t0 = Instant::now();
        while (ra.len() < N || rb.len() < N) && t0.elapsed() < Duration::from_secs(10) {
            a.peer.tick(Pad(ra.len() as u16 & 0xFF), |i| {
                ra.push(i);
                0
            });
            b.peer.tick(Pad(Pad::B), |i| {
                rb.push(i);
                0
            });
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(ra[..N], rb[..N]);
        b.peer.leave();
        drop(b);
        let t0 = Instant::now();
        while !a.peer.tick(Pad(0), |_| 0).ended {
            assert!(t0.elapsed() < Duration::from_secs(2));
        }
        assert!(a.peer.net.closed() || a.peer.left);
    }
}
