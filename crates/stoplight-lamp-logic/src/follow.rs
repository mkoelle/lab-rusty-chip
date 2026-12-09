//! Copying another stoplight, for [`Mode::Mirror`](stoplight_logic::modes::Mode::Mirror): the lamp
//! shows what the last status from its leader showed, and goes dark once the leader has been
//! quiet for a while.
//!
//! The leader is the first light heard that isn't copying anything itself, and the lamp stays
//! with it while it keeps talking. Lights that copy are left out, so two lamps can't end up
//! copying each other.

use core::time::Duration;

/// Without a status for this long, the leader counts as gone. Matches the remote's link
/// timeout, so both notice at the same time.
pub const LEADER_TIMEOUT: Duration = Duration::from_secs(3);

/// Follows one leader at a time. `T` is what the lamp keeps of each status.
#[derive(Debug, Clone)]
pub struct Follower<T> {
    timeout: Duration,
    /// The leader's ID, what it showed and when.
    last: Option<(u32, T, Duration)>,
}

impl<T: Copy> Follower<T> {
    pub const fn new(timeout: Duration) -> Self {
        Self {
            timeout,
            last: None,
        }
    }

    /// Records what light `from` shows, heard at `now`. Ignored while another light leads.
    /// Leave out lights that are copying another light themselves.
    pub fn heard(&mut self, from: u32, shown: T, now: Duration) {
        let free = match self.last {
            Some((leader, _, _)) => leader == from || !self.linked(now),
            None => true,
        };
        if free {
            self.last = Some((from, shown, now));
        }
    }

    /// Whether the leader has sent a status within the timeout.
    pub fn linked(&self, now: Duration) -> bool {
        self.last
            .is_some_and(|(_, _, at)| now.saturating_sub(at) < self.timeout)
    }

    /// The light being copied, while it keeps talking.
    pub fn leader(&self, now: Duration) -> Option<u32> {
        self.last
            .filter(|_| self.linked(now))
            .map(|(leader, _, _)| leader)
    }

    /// What the leader shows, or `None` once it has gone quiet.
    pub fn shown(&self, now: Duration) -> Option<T> {
        self.last
            .filter(|_| self.linked(now))
            .map(|(_, shown, _)| shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIG: u32 = 1;
    const OTHER: u32 = 2;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn lit(n: u8) -> Option<u8> {
        Some(n)
    }

    #[test]
    fn dark_until_a_status_arrives() {
        let f = Follower::<u8>::new(LEADER_TIMEOUT);
        assert!(!f.linked(s(0)));
        assert_eq!(f.shown(s(10)), None);
        assert_eq!(f.leader(s(10)), None);
    }

    #[test]
    fn shows_the_latest_status() {
        let mut f = Follower::<u8>::new(LEADER_TIMEOUT);
        f.heard(BIG, 1, s(1));
        assert_eq!(f.shown(s(1)), lit(1));
        f.heard(BIG, 2, s(2));
        assert_eq!(f.shown(s(3)), lit(2));
        assert_eq!(f.leader(s(3)), Some(BIG));
    }

    #[test]
    fn sticks_with_one_leader() {
        let mut f = Follower::<u8>::new(LEADER_TIMEOUT);
        f.heard(BIG, 1, s(1));
        f.heard(OTHER, 9, s(2));
        assert_eq!(f.shown(s(2)), lit(1));
        assert_eq!(f.leader(s(2)), Some(BIG));
    }

    #[test]
    fn goes_dark_then_takes_the_next_light_heard() {
        let mut f = Follower::<u8>::new(LEADER_TIMEOUT);
        f.heard(BIG, 1, s(5));
        assert_eq!(f.shown(s(7)), lit(1));
        assert!(!f.linked(s(8)));
        assert_eq!(f.shown(s(8)), None);
        f.heard(OTHER, 9, s(9));
        assert_eq!(f.shown(s(9)), lit(9));
        assert_eq!(f.leader(s(9)), Some(OTHER));
    }
}
