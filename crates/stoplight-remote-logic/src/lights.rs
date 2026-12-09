//! Which stoplights the remote can hear, and which one it talks to.
//!
//! Every light broadcasts its status twice a second. The remote talks to the light the user last
//! chose, while it can hear it. Otherwise it talks to the light it is already on, or else the
//! first one it hears, so with a single light nothing ever needs choosing.

use std::time::Duration;

use stoplight_link::{LightId, Status, LINK_TIMEOUT};

/// More lights than this are ignored, to bound memory.
const MAX_LIGHTS: usize = 8;

#[derive(Debug, Clone, Default)]
pub struct Lights {
    /// Each light's latest status and when it arrived, in the order first heard.
    heard: Vec<(Status, Duration)>,
    /// The light the user chose, kept across sleeps by the firmware.
    chosen: Option<LightId>,
    /// The light the remote is talking to.
    current: Option<LightId>,
}

impl Lights {
    pub fn new(chosen: Option<LightId>) -> Self {
        Self {
            chosen,
            ..Self::default()
        }
    }

    pub fn heard(&mut self, status: Status, now: Duration) {
        self.heard
            .retain(|(_, at)| now.saturating_sub(*at) < LINK_TIMEOUT);
        if let Some(entry) = self.heard.iter_mut().find(|(s, _)| s.from == status.from) {
            *entry = (status, now);
        } else if self.heard.len() < MAX_LIGHTS {
            self.heard.push((status, now));
        }
    }

    /// Every light heard recently, in the order first heard.
    pub fn available(&self, now: Duration) -> Vec<Status> {
        self.heard
            .iter()
            .filter(|(_, at)| now.saturating_sub(*at) < LINK_TIMEOUT)
            .map(|(s, _)| *s)
            .collect()
    }

    /// The latest status of the light the remote talks to, which this picks as described at the
    /// top. `None` while no light can be heard.
    pub fn target(&mut self, now: Duration) -> Option<Status> {
        let fresh = |id: Option<LightId>| {
            let id = id?;
            self.available(now).into_iter().find(|s| s.from == id)
        };
        let status = fresh(self.chosen)
            .or_else(|| fresh(self.current))
            .or_else(|| self.available(now).into_iter().next());
        self.current = status.map(|s| s.from);
        status
    }

    /// The user picked this light: talk to it from now on, and come back to it whenever it can
    /// be heard.
    pub fn choose(&mut self, id: LightId) {
        self.chosen = Some(id);
        self.current = Some(id);
    }

    pub fn chosen(&self) -> Option<LightId> {
        self.chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stoplight_link::{Info, Lamps, Mode, ModeSet, Name, Rgb};

    const BIG: LightId = 1;
    const LAMP: LightId = 2;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn status(from: LightId) -> Status {
        Status {
            from,
            info: Info {
                name: Name::new("x"),
                modes: ModeSet::SIGNAL,
                dimmable: false,
            },
            ack: 0,
            mode: Mode::Traffic,
            lamps: Lamps::OFF,
            color: Rgb::OFF,
            running: false,
            remaining_secs: 0,
        }
    }

    fn target(lights: &mut Lights, now: u64) -> Option<LightId> {
        lights.target(ms(now)).map(|s| s.from)
    }

    #[test]
    fn nothing_until_a_light_is_heard() {
        let mut l = Lights::new(None);
        assert_eq!(target(&mut l, 0), None);
        assert!(l.available(ms(0)).is_empty());
    }

    #[test]
    fn a_single_light_is_picked_by_itself() {
        let mut l = Lights::new(None);
        l.heard(status(LAMP), ms(10));
        assert_eq!(target(&mut l, 20), Some(LAMP));
    }

    #[test]
    fn stays_on_the_current_light_when_another_appears() {
        let mut l = Lights::new(None);
        l.heard(status(BIG), ms(0));
        assert_eq!(target(&mut l, 0), Some(BIG));
        l.heard(status(LAMP), ms(100));
        assert_eq!(target(&mut l, 100), Some(BIG));
        assert_eq!(l.available(ms(100)).len(), 2);
    }

    #[test]
    fn prefers_the_chosen_light_whenever_it_is_heard() {
        let mut l = Lights::new(Some(LAMP));
        l.heard(status(BIG), ms(0));
        assert_eq!(
            target(&mut l, 0),
            Some(BIG),
            "the chosen light isn't heard yet"
        );
        l.heard(status(LAMP), ms(200));
        assert_eq!(target(&mut l, 200), Some(LAMP));
    }

    #[test]
    fn falls_back_when_the_light_goes_quiet() {
        let mut l = Lights::new(None);
        l.heard(status(BIG), ms(0));
        l.heard(status(LAMP), ms(0));
        l.choose(LAMP);
        l.heard(status(BIG), ms(2_900));
        assert_eq!(target(&mut l, 2_900), Some(LAMP));
        l.heard(status(BIG), ms(3_100));
        assert_eq!(target(&mut l, 3_100), Some(BIG));
        assert_eq!(l.chosen(), Some(LAMP), "still preferred when it comes back");
        l.heard(status(LAMP), ms(4_000));
        assert_eq!(target(&mut l, 4_000), Some(LAMP));
    }

    #[test]
    fn keeps_the_latest_status_of_each_light() {
        let mut l = Lights::new(None);
        l.heard(status(BIG), ms(0));
        let mut newer = status(BIG);
        newer.mode = Mode::Off;
        l.heard(newer, ms(500));
        assert_eq!(l.available(ms(500)), vec![newer]);
    }

    #[test]
    fn ignores_lights_past_the_limit() {
        let mut l = Lights::new(None);
        for id in 0..20 {
            l.heard(status(id), ms(0));
        }
        assert_eq!(l.available(ms(0)).len(), MAX_LIGHTS);
    }
}
