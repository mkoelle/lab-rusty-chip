//! The Spectra Symbol rotary SoftPot: a 10 kΩ track bent into a 353° ring, read by its wiper.
//!
//! Wiring keeps "not touched" apart from every position: each end of the track goes to its supply
//! through 1 kΩ, so a touch always reads between about 0.28 V and 3.0 V, and a 100 kΩ pull-down on
//! the wiper reads close to 0 V when nothing presses the ring.

use std::time::Duration;

/// Degrees of track between the two ends. The remaining 7° is where the tail leaves the ring.
pub const ACTIVE_DEGREES: f32 = 353.0;

/// Readings must agree this many frames in a row before a touch starts or ends.
const SETTLE_FRAMES: u8 = 3;
/// Sliding this far counts as one scroll step, and gives one haptic click.
const STEP_DEGREES: f32 = 24.0;
/// A touch shorter than this that moves less than [`TAP_MOVE_DEGREES`] is a tap.
const TAP_TIME: Duration = Duration::from_millis(500);
const TAP_MOVE_DEGREES: f32 = 8.0;
/// Weight of each new reading in the smoothed angle.
const SMOOTHING: f32 = 0.4;

/// Measured once per remote and set in the firmware.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingConfig {
    /// Wiper readings below this count as "not touched".
    pub touch_mv: u16,
    /// Reading with a finger at the start of the track (0°).
    pub start_mv: u16,
    /// Reading with a finger at the end of the track (353°).
    pub end_mv: u16,
    /// Swap if sliding clockwise scrolls the wrong way.
    pub reversed: bool,
}

impl Default for RingConfig {
    /// For 1 kΩ at each end of the track, from 3.3 V.
    fn default() -> Self {
        Self {
            touch_mv: 150,
            start_mv: 275,
            end_mv: 3_025,
            reversed: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RingEvent {
    /// Slid one step: +1 clockwise, -1 counter-clockwise.
    Step(i8),
    /// Tapped and released at this angle, 0 to [`ACTIVE_DEGREES`].
    Tap(f32),
}

#[derive(Debug, Clone)]
pub struct Ring {
    config: RingConfig,
    touching: bool,
    /// Frames the raw reading has disagreed with `touching`.
    flip_frames: u8,
    angle: f32,
    /// Angle where the next step is measured from.
    anchor: f32,
    start_angle: f32,
    started: Duration,
    moved: f32,
}

impl Ring {
    pub fn new(config: RingConfig) -> Self {
        Self {
            config,
            touching: false,
            flip_frames: 0,
            angle: 0.0,
            anchor: 0.0,
            start_angle: 0.0,
            started: Duration::ZERO,
            moved: 0.0,
        }
    }

    pub fn touching(&self) -> bool {
        self.touching
    }

    /// Converts a touched reading to degrees along the track.
    pub fn angle_of(&self, mv: u16) -> f32 {
        let (lo, hi) = (
            f32::from(self.config.start_mv),
            f32::from(self.config.end_mv),
        );
        let t = ((f32::from(mv) - lo) / (hi - lo)).clamp(0.0, 1.0);
        let t = if self.config.reversed { 1.0 - t } else { t };
        t * ACTIVE_DEGREES
    }

    /// Feed one wiper reading per frame.
    pub fn update(&mut self, mv: u16, now: Duration) -> Option<RingEvent> {
        let pressed = mv >= self.config.touch_mv;
        if pressed != self.touching {
            self.flip_frames += 1;
            if self.flip_frames < SETTLE_FRAMES {
                return None;
            }
            self.flip_frames = 0;
            self.touching = pressed;
            if pressed {
                let a = self.angle_of(mv);
                (self.angle, self.anchor, self.start_angle) = (a, a, a);
                self.started = now;
                self.moved = 0.0;
                return None;
            }
            let quick = now.saturating_sub(self.started) < TAP_TIME;
            return (quick && self.moved < TAP_MOVE_DEGREES).then_some(RingEvent::Tap(self.angle));
        }
        self.flip_frames = 0;
        if !self.touching {
            return None;
        }
        self.angle += (self.angle_of(mv) - self.angle) * SMOOTHING;
        self.moved = self.moved.max((self.angle - self.start_angle).abs());
        let delta = self.angle - self.anchor;
        if delta.abs() >= STEP_DEGREES {
            let step = delta.signum();
            self.anchor += step * STEP_DEGREES;
            return Some(RingEvent::Step(step as i8));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Reading for a finger at `deg` degrees, with the default config.
    fn mv_at(deg: f32) -> u16 {
        let c = RingConfig::default();
        (f32::from(c.start_mv) + deg / ACTIVE_DEGREES * f32::from(c.end_mv - c.start_mv)) as u16
    }

    /// Feeds `frames` readings 10 ms apart, collecting events.
    fn feed(ring: &mut Ring, t: &mut u64, mv: u16, frames: usize) -> Vec<RingEvent> {
        let mut events = Vec::new();
        for _ in 0..frames {
            *t += 10;
            events.extend(ring.update(mv, ms(*t)));
        }
        events
    }

    #[test]
    fn ends_map_to_zero_and_full_travel() {
        let ring = Ring::new(RingConfig::default());
        assert_eq!(ring.angle_of(275), 0.0);
        assert!((ring.angle_of(3_025) - ACTIVE_DEGREES).abs() < 0.01);
        assert_eq!(ring.angle_of(4_000), ACTIVE_DEGREES);
    }

    #[test]
    fn reversed_swaps_the_ends() {
        let ring = Ring::new(RingConfig {
            reversed: true,
            ..RingConfig::default()
        });
        assert_eq!(ring.angle_of(275), ACTIVE_DEGREES);
    }

    #[test]
    fn a_short_press_in_place_is_a_tap() {
        let mut ring = Ring::new(RingConfig::default());
        let mut t = 0;
        assert!(feed(&mut ring, &mut t, mv_at(90.0), 10).is_empty());
        assert!(ring.touching());
        let events = feed(&mut ring, &mut t, 0, 5);
        assert_eq!(events.len(), 1);
        let RingEvent::Tap(angle) = events[0] else {
            panic!("{events:?}")
        };
        assert!((angle - 90.0).abs() < 1.0, "{angle}");
    }

    #[test]
    fn a_long_press_is_not_a_tap() {
        let mut ring = Ring::new(RingConfig::default());
        let mut t = 0;
        feed(&mut ring, &mut t, mv_at(90.0), 80);
        assert!(feed(&mut ring, &mut t, 0, 5).is_empty());
    }

    #[test]
    fn sliding_gives_one_step_per_24_degrees() {
        let mut ring = Ring::new(RingConfig::default());
        let mut t = 0;
        let mut events = feed(&mut ring, &mut t, mv_at(100.0), 5);
        for deg in (101..=200).map(|d| d as f32) {
            events.extend(feed(&mut ring, &mut t, mv_at(deg), 1));
        }
        events.extend(feed(&mut ring, &mut t, mv_at(200.0), 20));
        let steps: Vec<_> = events
            .iter()
            .filter(|e| **e == RingEvent::Step(1))
            .collect();
        assert_eq!(steps.len(), 4, "{events:?}");
        // Releasing after a slide is not a tap
        assert!(feed(&mut ring, &mut t, 0, 5).is_empty());
    }

    #[test]
    fn sliding_back_steps_backward() {
        let mut ring = Ring::new(RingConfig::default());
        let mut t = 0;
        feed(&mut ring, &mut t, mv_at(200.0), 5);
        let mut events = Vec::new();
        for deg in (150..200).rev().map(|d| d as f32) {
            events.extend(feed(&mut ring, &mut t, mv_at(deg), 1));
        }
        events.extend(feed(&mut ring, &mut t, mv_at(150.0), 20));
        assert_eq!(events, vec![RingEvent::Step(-1), RingEvent::Step(-1)]);
    }

    #[test]
    fn brief_dropouts_do_not_end_a_slide() {
        let mut ring = Ring::new(RingConfig::default());
        let mut t = 0;
        feed(&mut ring, &mut t, mv_at(100.0), 5);
        feed(&mut ring, &mut t, 0, 2);
        assert!(ring.touching());
    }

    #[test]
    fn noise_below_the_threshold_is_not_a_touch() {
        let mut ring = Ring::new(RingConfig::default());
        let mut t = 0;
        assert!(feed(&mut ring, &mut t, 120, 50).is_empty());
        assert!(!ring.touching());
    }
}
