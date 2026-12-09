//! Radio messages between the stoplight controller and its handheld remote, plus the remote's
//! side of the link.
//!
//! - The remote sends a [`Command`] until the controller's [`Status`] acknowledges it.
//!   Commands carry a sequence number, so the controller applies a resent command only once.
//! - The controller broadcasts its [`Status`] regularly and whenever it changes.
//!
//! Times are [`Duration`]s since boot, passed in by the caller, so the logic has no clock.

use std::time::Duration;

pub use stoplight_logic::modes::{Command as Request, Lamps, Mode};
pub use stoplight_logic::Light;

/// Messages with another ID are ignored. Both boards must be flashed with the same value.
/// Different from the atomizer's, so the two projects never answer each other.
pub const PAIR_ID: u32 = 0x5354_4C54;

/// Wi-Fi channel both boards use. Once the controller joins a Wi-Fi network for Home Assistant,
/// this has to match the router's channel.
pub const CHANNEL: u8 = 1;

/// How often the remote repeats a command that has not been acknowledged.
const RESEND_INTERVAL: Duration = Duration::from_millis(100);
/// Give up on a command after this long, so it can't take effect as a surprise much later.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);
/// Without a status for this long, the link counts as lost.
const LINK_TIMEOUT: Duration = Duration::from_secs(3);

const MESSAGE_LEN: usize = 14;
const KIND_COMMAND: u8 = 1;
const KIND_STATUS: u8 = 2;

/// Remote to controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub seq: u32,
    pub request: Request,
}

/// Controller to remote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// `seq` of the last command the controller received.
    pub ack: u32,
    pub mode: Mode,
    pub lamps: Lamps,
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

const MODES: [Mode; 7] = [
    Mode::Off,
    Mode::Traffic,
    Mode::FlashRed,
    Mode::FlashYellow,
    Mode::Countdown,
    Mode::Manual,
    Mode::RedLightGreenLight,
];
const LIGHTS: [Light; 3] = [Light::Red, Light::Yellow, Light::Green];

fn mode_code(mode: Mode) -> u8 {
    MODES.iter().position(|&m| m == mode).unwrap_or(0) as u8
}

fn light_code(light: Light) -> u8 {
    LIGHTS.iter().position(|&l| l == light).unwrap_or(0) as u8
}

impl Message {
    /// Layout: pair ID (4 bytes), kind (1), sequence number (4), then 5 bytes of payload.
    /// Command payload: request kind, argument. Status payload: mode, lamp bits, running,
    /// seconds left (2).
    pub fn encode(&self) -> [u8; MESSAGE_LEN] {
        let mut bytes = [0; MESSAGE_LEN];
        bytes[0..4].copy_from_slice(&PAIR_ID.to_le_bytes());
        match *self {
            Message::Command(c) => {
                bytes[4] = KIND_COMMAND;
                bytes[5..9].copy_from_slice(&c.seq.to_le_bytes());
                let (kind, arg) = match c.request {
                    Request::Select(mode) => (0, mode_code(mode)),
                    Request::NextMode => (1, 0),
                    Request::Action => (2, 0),
                    Request::Show(light) => (3, light_code(light)),
                };
                bytes[9] = kind;
                bytes[10] = arg;
            }
            Message::Status(s) => {
                bytes[4] = KIND_STATUS;
                bytes[5..9].copy_from_slice(&s.ack.to_le_bytes());
                bytes[9] = mode_code(s.mode);
                bytes[10] = u8::from(s.lamps.red)
                    | u8::from(s.lamps.yellow) << 1
                    | u8::from(s.lamps.green) << 2;
                bytes[11] = u8::from(s.running);
                bytes[12..14].copy_from_slice(&s.remaining_secs.to_le_bytes());
            }
        }
        bytes
    }

    /// Returns `None` for anything that isn't a message from this pair of boards.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; MESSAGE_LEN] = bytes.try_into().ok()?;
        let pair = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if pair != PAIR_ID {
            return None;
        }
        let seq = u32::from_le_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]);
        match bytes[4] {
            KIND_COMMAND => {
                let request = match bytes[9] {
                    0 => Request::Select(*MODES.get(usize::from(bytes[10]))?),
                    1 => Request::NextMode,
                    2 => Request::Action,
                    3 => Request::Show(*LIGHTS.get(usize::from(bytes[10]))?),
                    _ => return None,
                };
                Some(Message::Command(Command { seq, request }))
            }
            KIND_STATUS => Some(Message::Status(Status {
                ack: seq,
                mode: *MODES.get(usize::from(bytes[9]))?,
                lamps: Lamps {
                    red: bytes[10] & 1 != 0,
                    yellow: bytes[10] & 2 != 0,
                    green: bytes[10] & 4 != 0,
                },
                running: bytes[11] != 0,
                remaining_secs: u16::from_le_bytes([bytes[12], bytes[13]]),
            })),
            _ => None,
        }
    }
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

/// The remote's side of the link: the command in flight and the last status heard.
#[derive(Debug)]
pub struct Link {
    seq: u32,
    pending: Option<Pending>,
    status: Option<(Status, Duration)>,
}

impl Link {
    /// `first_seq` should be random, so a restarted remote doesn't reuse its last sequence number.
    pub const fn new(first_seq: u32) -> Self {
        Self {
            seq: first_seq,
            pending: None,
            status: None,
        }
    }

    /// Queue a request. It replaces any request still in flight.
    pub fn send(&mut self, request: Request, now: Duration) {
        self.seq = self.seq.wrapping_add(1);
        self.pending = Some(Pending {
            command: Command {
                seq: self.seq,
                request,
            },
            next_send: now,
            give_up: now + COMMAND_TIMEOUT,
        });
    }

    /// Returns `true` when this status acknowledges the request in flight.
    pub fn status_received(&mut self, status: Status, now: Duration) -> bool {
        self.status = Some((status, now));
        let acked = self.pending.is_some_and(|p| p.command.seq == status.ack);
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

    /// The last status, unless it is too old to trust.
    pub fn status(&self, now: Duration) -> Option<Status> {
        self.status
            .filter(|(_, received)| now.saturating_sub(*received) < LINK_TIMEOUT)
            .map(|(status, _)| status)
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

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn status(ack: u32) -> Status {
        Status {
            ack,
            mode: Mode::Traffic,
            lamps: Lamps::only(Light::Green),
            running: false,
            remaining_secs: 0,
        }
    }

    #[test]
    fn every_request_survives_encoding() {
        let mut requests = vec![Request::NextMode, Request::Action];
        requests.extend(MODES.iter().map(|&m| Request::Select(m)));
        requests.extend(LIGHTS.iter().map(|&l| Request::Show(l)));
        for (i, request) in requests.into_iter().enumerate() {
            let m = Message::Command(Command {
                seq: 0xDEAD_0000 + i as u32,
                request,
            });
            assert_eq!(Message::decode(&m.encode()), Some(m));
        }
    }

    #[test]
    fn status_survives_encoding() {
        for (i, &mode) in MODES.iter().enumerate() {
            let m = Message::Status(Status {
                ack: i as u32,
                mode,
                lamps: Lamps {
                    red: i % 2 == 0,
                    yellow: i % 3 == 0,
                    green: true,
                },
                running: i % 2 == 1,
                remaining_secs: 299 - i as u16,
            });
            assert_eq!(Message::decode(&m.encode()), Some(m));
        }
    }

    #[test]
    fn foreign_and_damaged_messages_are_ignored() {
        let good = Message::Status(status(1)).encode();
        let mut other_pair = good;
        other_pair[0] ^= 1;
        assert_eq!(Message::decode(&other_pair), None);
        assert_eq!(Message::decode(&good[..13]), None);
        let mut bad_mode = good;
        bad_mode[9] = 200;
        assert_eq!(Message::decode(&bad_mode), None);
        let mut bad_kind = good;
        bad_kind[4] = 9;
        assert_eq!(Message::decode(&bad_kind), None);
    }

    #[test]
    fn differs_from_the_atomizer_pair() {
        assert_ne!(PAIR_ID, 0x4D49_5354);
    }

    #[test]
    fn resends_until_acknowledged() {
        let mut link = Link::new(10);
        link.send(Request::Action, ms(0));
        let first = link.poll(ms(0)).unwrap();
        assert_eq!(first.seq, 11);
        assert_eq!(link.poll(ms(50)), None);
        assert_eq!(link.poll(ms(100)), Some(first));
        assert_eq!(link.delivery(ms(100)), Delivery::Sending);
        assert!(link.status_received(status(11), ms(150)));
        assert_eq!(link.poll(ms(200)), None);
        assert_eq!(link.delivery(ms(200)), Delivery::Idle);
    }

    #[test]
    fn an_old_ack_does_not_count() {
        let mut link = Link::new(10);
        link.send(Request::NextMode, ms(0));
        assert!(!link.status_received(status(10), ms(20)));
        assert!(link.poll(ms(100)).is_some());
    }

    #[test]
    fn gives_up_after_two_seconds() {
        let mut link = Link::new(0);
        link.send(Request::Show(Light::Red), ms(0));
        link.poll(ms(0));
        assert_eq!(link.poll(ms(2_000)), None);
        assert_eq!(link.delivery(ms(2_000)), Delivery::NoReply);
    }

    #[test]
    fn a_new_request_replaces_the_one_in_flight() {
        let mut link = Link::new(0);
        link.send(Request::NextMode, ms(0));
        link.send(Request::Action, ms(10));
        let c = link.poll(ms(10)).unwrap();
        assert_eq!(c.request, Request::Action);
        assert_eq!(c.seq, 2);
    }

    #[test]
    fn status_goes_stale_after_three_seconds() {
        let mut link = Link::new(0);
        link.status_received(status(0), ms(1_000));
        assert!(link.status(ms(3_999)).is_some());
        assert!(link.status(ms(4_000)).is_none());
    }
}
