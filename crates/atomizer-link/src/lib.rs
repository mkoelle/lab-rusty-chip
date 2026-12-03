//! Radio messages between the atomizer controller and its handheld remote, plus the remote's logic.
//!
//! - The remote sends a [`Command`] until the controller's [`Status`] acknowledges it.
//! - Commands say "on" or "off", never "toggle", and carry a sequence number,
//!   so the controller can apply a resent command only once.
//! - The controller broadcasts its [`Status`] regularly. The remote only displays it.
//!
//! Times are [`Duration`]s since boot, passed in by the caller, so the logic has no clock.

use std::time::Duration;

use atomizer_logic::Mode;

/// Messages with another ID are ignored. Both boards must be flashed with the same value.
/// Change it if someone else nearby runs this project.
pub const PAIR_ID: u32 = 0x4D49_5354;

/// Wi-Fi channel both boards use.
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
    pub on: bool,
}

/// Controller to remote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// `seq` of the last command the controller received.
    pub ack: u32,
    pub mode: Mode,
    /// How long the mist has been on.
    pub on_secs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    Command(Command),
    Status(Status),
}

impl Message {
    /// Layout: pair ID (4 bytes), kind (1), sequence number (4), mode (1), seconds (4).
    pub fn encode(&self) -> [u8; MESSAGE_LEN] {
        let (kind, seq, mode, secs) = match *self {
            Message::Command(c) => (KIND_COMMAND, c.seq, u8::from(c.on), 0),
            Message::Status(s) => {
                let mode = match s.mode {
                    Mode::Off => 0,
                    Mode::On => 1,
                    Mode::Timed => 2,
                };
                (KIND_STATUS, s.ack, mode, s.on_secs)
            }
        };
        let mut bytes = [0; MESSAGE_LEN];
        bytes[0..4].copy_from_slice(&PAIR_ID.to_le_bytes());
        bytes[4] = kind;
        bytes[5..9].copy_from_slice(&seq.to_le_bytes());
        bytes[9] = mode;
        bytes[10..14].copy_from_slice(&secs.to_le_bytes());
        bytes
    }

    /// Returns `None` for anything that isn't a message from this pair of boards.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; MESSAGE_LEN] = bytes.try_into().ok()?;
        let read_u32 = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        if read_u32(0) != PAIR_ID {
            return None;
        }
        let seq = read_u32(5);
        let mode = match bytes[9] {
            0 => Mode::Off,
            1 => Mode::On,
            2 => Mode::Timed,
            _ => return None,
        };
        match bytes[4] {
            KIND_COMMAND => Some(Message::Command(Command {
                seq,
                on: mode != Mode::Off,
            })),
            KIND_STATUS => Some(Message::Status(Status {
                ack: seq,
                mode,
                on_secs: read_u32(10),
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

/// The remote's state: what the controller last reported and the command in flight.
#[derive(Debug)]
pub struct Remote {
    seq: u32,
    pending: Option<Pending>,
    status: Option<(Status, Duration)>,
}

impl Remote {
    /// `first_seq` should be random, so a restarted remote doesn't reuse its last sequence number.
    pub const fn new(first_seq: u32) -> Self {
        Self {
            seq: first_seq,
            pending: None,
            status: None,
        }
    }

    /// Turn the mist on if it is off, and off otherwise. Without a link, always ask for off.
    pub fn button_pressed(&mut self, now: Duration) {
        let on = self
            .current_status(now)
            .is_some_and(|s| match self.pending {
                Some(p) => !p.command.on,
                None => s.mode == Mode::Off,
            });
        self.seq = self.seq.wrapping_add(1);
        self.pending = Some(Pending {
            command: Command { seq: self.seq, on },
            next_send: now,
            give_up: now + COMMAND_TIMEOUT,
        });
    }

    pub fn status_received(&mut self, status: Status, now: Duration) {
        self.status = Some((status, now));
        if self.pending.is_some_and(|p| p.command.seq == status.ack) {
            self.pending = None;
        }
    }

    /// Call every frame. Returns a command when one is due to be sent.
    pub fn poll(&mut self, now: Duration) -> Option<Command> {
        let pending = self.pending.as_mut()?;
        if now >= pending.give_up {
            self.pending = None;
            return None;
        }
        if now < pending.next_send {
            return None;
        }
        pending.next_send = now + RESEND_INTERVAL;
        Some(pending.command)
    }

    /// Text for a three-line display, at most 21 characters wide.
    pub fn lines(&self, now: Duration) -> [String; 3] {
        let Some(status) = self.current_status(now) else {
            return ["NO LINK".into(), String::new(), String::new()];
        };
        let mode = match status.mode {
            Mode::Off => "MIST OFF",
            Mode::On => "MIST ON",
            Mode::Timed => "MIST TIMED",
        };
        let s = status.on_secs;
        [
            mode.into(),
            format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
            "Link OK".into(),
        ]
    }

    /// The last status, unless it is too old to trust.
    fn current_status(&self, now: Duration) -> Option<Status> {
        self.status
            .filter(|(_, received)| now.saturating_sub(*received) < LINK_TIMEOUT)
            .map(|(status, _)| status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFF: Status = Status {
        ack: 0,
        mode: Mode::Off,
        on_secs: 0,
    };

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn messages_survive_the_round_trip() {
        for message in [
            Message::Command(Command { seq: 7, on: true }),
            Message::Command(Command {
                seq: u32::MAX,
                on: false,
            }),
            Message::Status(Status {
                ack: 9,
                mode: Mode::Timed,
                on_secs: 4000,
            }),
            Message::Status(OFF),
        ] {
            assert_eq!(Message::decode(&message.encode()), Some(message));
        }
    }

    #[test]
    fn foreign_messages_are_ignored() {
        let mut other_pair = Message::Status(OFF).encode();
        other_pair[0] ^= 1;
        assert_eq!(Message::decode(&other_pair), None);
        assert_eq!(Message::decode(b"hello"), None);
        assert_eq!(Message::decode(&[]), None);
    }

    #[test]
    fn button_asks_for_the_opposite_state() {
        let mut r = Remote::new(100);
        r.status_received(OFF, ms(0));
        r.button_pressed(ms(0));
        assert_eq!(r.poll(ms(0)), Some(Command { seq: 101, on: true }));

        let on = Status {
            ack: 101,
            mode: Mode::On,
            ..OFF
        };
        r.status_received(on, ms(50));
        r.button_pressed(ms(60));
        assert_eq!(
            r.poll(ms(60)),
            Some(Command {
                seq: 102,
                on: false
            })
        );
    }

    #[test]
    fn second_press_before_acknowledge_reverses_the_first() {
        let mut r = Remote::new(0);
        r.status_received(OFF, ms(0));
        r.button_pressed(ms(0));
        r.button_pressed(ms(10));
        assert_eq!(r.poll(ms(10)), Some(Command { seq: 2, on: false }));
    }

    #[test]
    fn command_repeats_until_acknowledged() {
        let mut r = Remote::new(0);
        r.status_received(OFF, ms(0));
        r.button_pressed(ms(0));
        assert!(r.poll(ms(0)).is_some());
        assert!(r.poll(ms(50)).is_none());
        assert!(r.poll(ms(100)).is_some());

        r.status_received(OFF, ms(150));
        assert!(
            r.poll(ms(200)).is_some(),
            "old status is not an acknowledge"
        );

        r.status_received(Status { ack: 1, ..OFF }, ms(250));
        assert!(r.poll(ms(400)).is_none());
    }

    #[test]
    fn unacknowledged_command_is_dropped() {
        let mut r = Remote::new(0);
        r.button_pressed(ms(0));
        assert!(r.poll(ms(1900)).is_some());
        assert!(r.poll(ms(2000)).is_none());
        assert!(r.poll(ms(3000)).is_none());
    }

    #[test]
    fn without_link_every_press_asks_for_off() {
        let mut r = Remote::new(0);
        for _ in 0..2 {
            r.button_pressed(ms(0));
            assert!(!r.poll(ms(0)).unwrap().on);
        }
    }

    #[test]
    fn display_shows_state_and_time() {
        let mut r = Remote::new(0);
        assert_eq!(r.lines(ms(0))[0], "NO LINK");

        let on = Status {
            mode: Mode::On,
            on_secs: 3754,
            ..OFF
        };
        r.status_received(on, ms(0));
        assert_eq!(r.lines(ms(0)), ["MIST ON", "01:02:34", "Link OK"]);
        assert_eq!(r.lines(ms(3000))[0], "NO LINK");
    }
}
