//! Radio messages between the stoplights and the handheld remote, plus the remote's side of the
//! link.
//!
//! - Every stoplight broadcasts its [`Status`] regularly and whenever it changes. The status
//!   says which light it is, what it can do ([`Info`]) and what it shows.
//! - The remote sends a [`Command`] to one light, by its [`LightId`], until that light's status
//!   acknowledges it. Commands carry a sequence number, so a light applies a resent command
//!   only once. Other lights ignore it.
//!
//! Times are [`Duration`]s since boot, passed in by the caller, so the logic has no clock.

use std::fmt;
use std::time::Duration;

pub use stoplight_logic::modes::{Command as Request, Lamps, Mode, ModeSet};
pub use stoplight_logic::{Light, Rgb};

/// Messages with another ID are ignored. Every board must be flashed with the same value.
/// Different from the atomizer's, so the two projects never answer each other.
pub const PAIR_ID: u32 = 0x5354_4C54;

/// Wi-Fi channel every board uses. Once the controller joins a Wi-Fi network for Home Assistant,
/// this has to match the router's channel.
pub const CHANNEL: u8 = 1;

/// Without a status for this long, a light counts as gone.
pub const LINK_TIMEOUT: Duration = Duration::from_secs(3);

/// How often the remote repeats a command that has not been acknowledged.
const RESEND_INTERVAL: Duration = Duration::from_millis(100);
/// Give up on a command after this long, so it can't take effect as a surprise much later.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);

const KIND_COMMAND: u8 = 1;
const KIND_STATUS: u8 = 2;
const COMMAND_LEN: usize = 15;
const STATUS_LEN: usize = 36;

/// Which stoplight a message is from or to: the low four bytes of its Wi-Fi MAC address,
/// so every board has its own without any setup.
pub type LightId = u32;

/// Longest light name, in bytes.
pub const NAME_LEN: usize = 12;

/// A stoplight's name for the remote's screen, such as "Stoplight" or "Lamp". ASCII, cut to
/// [`NAME_LEN`] bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name([u8; NAME_LEN]);

impl Name {
    pub const fn new(name: &str) -> Self {
        let bytes = name.as_bytes();
        let mut out = [0; NAME_LEN];
        let mut i = 0;
        while i < bytes.len() && i < NAME_LEN {
            out[i] = if bytes[i].is_ascii() { bytes[i] } else { b'?' };
            i += 1;
        }
        Self(out)
    }

    pub fn as_str(&self) -> &str {
        let len = self.0.iter().position(|&b| b == 0).unwrap_or(NAME_LEN);
        // Only ASCII is ever stored, but a damaged message could carry anything
        std::str::from_utf8(&self.0[..len]).unwrap_or("?")
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a stoplight can do, so the remote offers only that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub name: Name,
    /// The modes it can run.
    pub modes: ModeSet,
    /// Whether it takes [`Request::Brightness`].
    pub dimmable: bool,
}

/// Remote to one light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub to: LightId,
    pub seq: u32,
    pub request: Request,
}

/// A light to everyone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub from: LightId,
    pub info: Info,
    /// `seq` of the last command this light received.
    pub ack: u32,
    pub mode: Mode,
    /// Which of the red, yellow and green lamps are lit, in the signal modes.
    pub lamps: Lamps,
    /// The main color it shows, for the remote's screen and for lights that copy it.
    pub color: Rgb,
    /// Countdown started or game in progress.
    pub running: bool,
    /// Seconds left on a running countdown, otherwise 0.
    pub remaining_secs: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    Command(Command),
    Status(Status),
}

/// Wire codes for the modes. Append new modes; never reorder, so boards flashed at different
/// times still agree.
const MODES: [Mode; 12] = [
    Mode::Off,
    Mode::Traffic,
    Mode::FlashRed,
    Mode::FlashYellow,
    Mode::Countdown,
    Mode::Manual,
    Mode::RedLightGreenLight,
    Mode::Color,
    Mode::Rainbow,
    Mode::Party,
    Mode::Mirror,
    Mode::Music,
];
const LIGHTS: [Light; 3] = [Light::Red, Light::Yellow, Light::Green];

fn mode_code(mode: Mode) -> u8 {
    MODES.iter().position(|&m| m == mode).unwrap_or(0) as u8
}

fn light_code(light: Light) -> u8 {
    LIGHTS.iter().position(|&l| l == light).unwrap_or(0) as u8
}

fn encode_modes(set: ModeSet) -> u16 {
    MODES
        .iter()
        .enumerate()
        .filter(|(_, &m)| set.contains(m))
        .fold(0, |bits, (code, _)| bits | 1 << code)
}

fn decode_modes(bits: u16) -> ModeSet {
    let modes: Vec<Mode> = MODES
        .iter()
        .enumerate()
        .filter(|(code, _)| bits & 1 << code != 0)
        .map(|(_, &m)| m)
        .collect();
    ModeSet::of(&modes)
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

impl Message {
    /// Both kinds start with the pair ID (4 bytes), the kind (1) and a sequence number (4).
    ///
    /// - Command, 15 bytes: then the light it is for (4), the request kind (1) and its argument (1).
    /// - Status, 36 bytes: then the light it is from (4), mode (1), lamp bits (1), running (1),
    ///   seconds left (2), color (3), the modes it can run (2), flags (1) and its name (12).
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(STATUS_LEN);
        b.extend_from_slice(&PAIR_ID.to_le_bytes());
        match *self {
            Message::Command(c) => {
                let (kind, arg) = match c.request {
                    Request::Select(mode) => (0, mode_code(mode)),
                    Request::NextMode => (1, 0),
                    Request::Action => (2, 0),
                    Request::Show(light) => (3, light_code(light)),
                    Request::Brightness => (4, 0),
                };
                b.push(KIND_COMMAND);
                b.extend_from_slice(&c.seq.to_le_bytes());
                b.extend_from_slice(&c.to.to_le_bytes());
                b.extend_from_slice(&[kind, arg]);
            }
            Message::Status(s) => {
                b.push(KIND_STATUS);
                b.extend_from_slice(&s.ack.to_le_bytes());
                b.extend_from_slice(&s.from.to_le_bytes());
                b.push(mode_code(s.mode));
                b.push(
                    u8::from(s.lamps.red)
                        | u8::from(s.lamps.yellow) << 1
                        | u8::from(s.lamps.green) << 2,
                );
                b.push(u8::from(s.running));
                b.extend_from_slice(&s.remaining_secs.to_le_bytes());
                b.extend_from_slice(&[s.color.r, s.color.g, s.color.b]);
                b.extend_from_slice(&encode_modes(s.info.modes).to_le_bytes());
                b.push(u8::from(s.info.dimmable));
                b.extend_from_slice(&s.info.name.0);
            }
        }
        b
    }

    /// Returns `None` for anything that isn't a message from this project's boards, including
    /// the shorter messages of boards flashed before lights had IDs.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 9 || u32_at(bytes, 0) != PAIR_ID {
            return None;
        }
        let seq = u32_at(bytes, 5);
        match bytes[4] {
            KIND_COMMAND if bytes.len() == COMMAND_LEN => {
                let request = match bytes[13] {
                    0 => Request::Select(*MODES.get(usize::from(bytes[14]))?),
                    1 => Request::NextMode,
                    2 => Request::Action,
                    3 => Request::Show(*LIGHTS.get(usize::from(bytes[14]))?),
                    4 => Request::Brightness,
                    _ => return None,
                };
                Some(Message::Command(Command {
                    to: u32_at(bytes, 9),
                    seq,
                    request,
                }))
            }
            KIND_STATUS if bytes.len() == STATUS_LEN => {
                let mut name = [0; NAME_LEN];
                name.copy_from_slice(&bytes[24..36]);
                Some(Message::Status(Status {
                    from: u32_at(bytes, 9),
                    ack: seq,
                    mode: *MODES.get(usize::from(bytes[13]))?,
                    lamps: Lamps {
                        red: bytes[14] & 1 != 0,
                        yellow: bytes[14] & 2 != 0,
                        green: bytes[14] & 4 != 0,
                    },
                    running: bytes[15] != 0,
                    remaining_secs: u16::from_le_bytes([bytes[16], bytes[17]]),
                    color: Rgb::new(bytes[18], bytes[19], bytes[20]),
                    info: Info {
                        modes: decode_modes(u16::from_le_bytes([bytes[21], bytes[22]])),
                        dimmable: bytes[23] & 1 != 0,
                        name: Name(name),
                    },
                }))
            }
            _ => None,
        }
    }
}

/// What a light does with incoming commands: applies those addressed to it, each once.
#[derive(Debug, Clone)]
pub struct Inbox {
    id: LightId,
    last: Option<u32>,
}

impl Inbox {
    pub const fn new(id: LightId) -> Self {
        Self { id, last: None }
    }

    pub fn id(&self) -> LightId {
        self.id
    }

    /// `seq` of the last command for this light, for [`Status::ack`].
    pub fn ack(&self) -> u32 {
        self.last.unwrap_or(0)
    }

    /// The request to apply, if `command` is for this light and new. `answer` is set when the
    /// command is for this light at all, new or resent: the light should send its status
    /// right away, so the remote stops resending.
    pub fn receive(&mut self, command: Command) -> Received {
        if command.to != self.id {
            return Received::default();
        }
        let new = self.last != Some(command.seq);
        self.last = Some(command.seq);
        Received {
            request: new.then_some(command.request),
            answer: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Received {
    pub request: Option<Request>,
    pub answer: bool,
}

#[derive(Debug, Clone, Copy)]
struct Pending {
    command: Command,
    next_send: Duration,
    give_up: Duration,
}

/// What the link is doing with the last command, for the display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Idle,
    Sending,
    NoReply,
}

/// The remote's side of the link: the command in flight.
#[derive(Debug)]
pub struct Link {
    seq: u32,
    pending: Option<Pending>,
}

impl Link {
    /// `first_seq` should be random, so a restarted remote doesn't reuse its last sequence number.
    pub const fn new(first_seq: u32) -> Self {
        Self {
            seq: first_seq,
            pending: None,
        }
    }

    /// Queue a request for light `to`. It replaces any request still in flight.
    pub fn send(&mut self, to: LightId, request: Request, now: Duration) {
        self.seq = self.seq.wrapping_add(1);
        self.pending = Some(Pending {
            command: Command {
                to,
                seq: self.seq,
                request,
            },
            next_send: now,
            give_up: now + COMMAND_TIMEOUT,
        });
    }

    /// Returns `true` when this status acknowledges the request in flight.
    pub fn status_received(&mut self, status: &Status, now: Duration) -> bool {
        let acked = self
            .pending
            .is_some_and(|p| p.command.to == status.from && p.command.seq == status.ack);
        if acked || self.pending.is_some_and(|p| now >= p.give_up) {
            self.pending = None;
        }
        acked
    }

    /// Call every frame. Returns a command when one is due to be sent.
    pub fn poll(&mut self, now: Duration) -> Option<Command> {
        let pending = self.pending.as_mut()?;
        if now >= pending.give_up || now < pending.next_send {
            return None;
        }
        pending.next_send = now + RESEND_INTERVAL;
        Some(pending.command)
    }

    pub fn delivery(&self, now: Duration) -> Delivery {
        match self.pending {
            None => Delivery::Idle,
            Some(p) if now < p.give_up => Delivery::Sending,
            Some(_) => Delivery::NoReply,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAMP: LightId = 0xA1B2_C3D4;
    const BIG: LightId = 0x0102_0304;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn info() -> Info {
        Info {
            name: Name::new("Stoplight"),
            modes: ModeSet::SIGNAL,
            dimmable: false,
        }
    }

    fn status(from: LightId, ack: u32) -> Status {
        Status {
            from,
            info: info(),
            ack,
            mode: Mode::Traffic,
            lamps: Lamps::only(Light::Green),
            color: Lamps::only(Light::Green).color(),
            running: false,
            remaining_secs: 0,
        }
    }

    #[test]
    fn every_request_survives_encoding() {
        let mut requests = vec![Request::NextMode, Request::Action, Request::Brightness];
        requests.extend(MODES.iter().map(|&m| Request::Select(m)));
        requests.extend(LIGHTS.iter().map(|&l| Request::Show(l)));
        for (i, request) in requests.into_iter().enumerate() {
            let m = Message::Command(Command {
                to: LAMP,
                seq: 0xDEAD_0000 + i as u32,
                request,
            });
            assert_eq!(m.encode().len(), COMMAND_LEN);
            assert_eq!(Message::decode(&m.encode()), Some(m));
        }
    }

    #[test]
    fn status_survives_encoding() {
        for (i, &mode) in MODES.iter().enumerate() {
            let m = Message::Status(Status {
                from: LAMP + i as u32,
                info: Info {
                    name: Name::new("Lamp"),
                    modes: if i % 2 == 0 {
                        ModeSet::ALL
                    } else {
                        ModeSet::SIGNAL
                    },
                    dimmable: i % 2 == 0,
                },
                ack: i as u32,
                mode,
                lamps: Lamps {
                    red: i % 2 == 0,
                    yellow: i % 3 == 0,
                    green: true,
                },
                color: Rgb::new(i as u8, 2, 250),
                running: i % 2 == 1,
                remaining_secs: 299 - i as u16,
            });
            assert_eq!(m.encode().len(), STATUS_LEN);
            assert_eq!(Message::decode(&m.encode()), Some(m));
        }
    }

    #[test]
    fn every_mode_has_a_wire_code() {
        for m in Mode::ALL {
            assert!(MODES.contains(&m), "{m:?}");
        }
        assert_eq!(decode_modes(encode_modes(ModeSet::ALL)), ModeSet::ALL);
        assert_eq!(decode_modes(encode_modes(ModeSet::SIGNAL)), ModeSet::SIGNAL);
    }

    #[test]
    fn names_are_cut_and_shown() {
        assert_eq!(Name::new("Lamp").as_str(), "Lamp");
        assert_eq!(Name::new("Kitchen stoplight").as_str(), "Kitchen stop");
        assert_eq!(Name::new("").as_str(), "");
        assert_eq!(Name::new("Café").as_str(), "Caf??");
    }

    #[test]
    fn foreign_old_and_damaged_messages_are_ignored() {
        let good = Message::Status(status(BIG, 1)).encode();
        let mut other_pair = good.clone();
        other_pair[0] ^= 1;
        assert_eq!(Message::decode(&other_pair), None);
        assert_eq!(Message::decode(&good[..35]), None);
        assert_eq!(Message::decode(&good[..14]), None, "the old 14-byte format");
        let mut bad_mode = good.clone();
        bad_mode[13] = 200;
        assert_eq!(Message::decode(&bad_mode), None);
        let mut bad_kind = good;
        bad_kind[4] = 9;
        assert_eq!(Message::decode(&bad_kind), None);
        assert_eq!(Message::decode(&[]), None);
    }

    #[test]
    fn differs_from_the_atomizer_pair() {
        assert_ne!(PAIR_ID, 0x4D49_5354);
    }

    #[test]
    fn a_light_applies_its_own_commands_once() {
        let mut inbox = Inbox::new(LAMP);
        let c = Command {
            to: LAMP,
            seq: 7,
            request: Request::Action,
        };
        assert_eq!(
            inbox.receive(c),
            Received {
                request: Some(Request::Action),
                answer: true
            }
        );
        assert_eq!(inbox.ack(), 7);
        assert_eq!(
            inbox.receive(c),
            Received {
                request: None,
                answer: true
            },
            "a resend is answered but not applied again"
        );
        let other = Command {
            to: BIG,
            seq: 8,
            ..c
        };
        assert_eq!(inbox.receive(other), Received::default());
        assert_eq!(inbox.ack(), 7);
    }

    #[test]
    fn a_new_light_applies_the_first_command_whatever_its_number() {
        let mut inbox = Inbox::new(LAMP);
        let c = Command {
            to: LAMP,
            seq: 0,
            request: Request::NextMode,
        };
        assert_eq!(inbox.receive(c).request, Some(Request::NextMode));
    }

    #[test]
    fn resends_until_acknowledged() {
        let mut link = Link::new(10);
        link.send(BIG, Request::Action, ms(0));
        let first = link.poll(ms(0)).unwrap();
        assert_eq!((first.seq, first.to), (11, BIG));
        assert_eq!(link.poll(ms(50)), None);
        assert_eq!(link.poll(ms(100)), Some(first));
        assert_eq!(link.delivery(ms(100)), Delivery::Sending);
        assert!(link.status_received(&status(BIG, 11), ms(150)));
        assert_eq!(link.poll(ms(200)), None);
        assert_eq!(link.delivery(ms(200)), Delivery::Idle);
    }

    #[test]
    fn only_the_addressed_light_can_acknowledge() {
        let mut link = Link::new(10);
        link.send(LAMP, Request::Action, ms(0));
        assert!(!link.status_received(&status(BIG, 11), ms(20)));
        assert!(link.poll(ms(100)).is_some());
        assert!(link.status_received(&status(LAMP, 11), ms(120)));
    }

    #[test]
    fn an_old_ack_does_not_count() {
        let mut link = Link::new(10);
        link.send(BIG, Request::NextMode, ms(0));
        assert!(!link.status_received(&status(BIG, 10), ms(20)));
        assert!(link.poll(ms(100)).is_some());
    }

    #[test]
    fn gives_up_after_two_seconds() {
        let mut link = Link::new(0);
        link.send(BIG, Request::Show(Light::Red), ms(0));
        link.poll(ms(0));
        assert_eq!(link.poll(ms(2_000)), None);
        assert_eq!(link.delivery(ms(2_000)), Delivery::NoReply);
    }

    #[test]
    fn a_new_request_replaces_the_one_in_flight() {
        let mut link = Link::new(0);
        link.send(BIG, Request::NextMode, ms(0));
        link.send(LAMP, Request::Action, ms(10));
        let c = link.poll(ms(10)).unwrap();
        assert_eq!((c.request, c.to, c.seq), (Request::Action, LAMP, 2));
    }
}
