//! Battery percentage for a one-cell LiPo, from its voltage, with charging and low-battery states.
//!
//! Accurate to about ±10%: good enough for a remote. While charging, the charger holds the cell
//! about 0.1 V above its resting voltage, so that much is subtracted before the lookup.

use std::time::Duration;

/// Typical resting voltage of a LiPo cell against charge left, from full to empty.
const CURVE: [(u16, u8); 21] = [
    (4_200, 100),
    (4_150, 95),
    (4_110, 90),
    (4_080, 85),
    (4_020, 80),
    (3_980, 75),
    (3_950, 70),
    (3_910, 65),
    (3_870, 60),
    (3_850, 55),
    (3_840, 50),
    (3_820, 45),
    (3_800, 40),
    (3_790, 35),
    (3_770, 30),
    (3_750, 25),
    (3_730, 20),
    (3_710, 15),
    (3_690, 10),
    (3_610, 5),
    (3_300, 0),
];

/// How far the charger lifts the cell above its resting voltage.
pub const CHARGING_OFFSET_MV: u16 = 100;
/// On battery, below this the remote warns and then sleeps until it is plugged in.
pub const LOW_MV: u16 = 3_400;
/// Plugged in and holding at least this long enough means the charger has finished.
const FULL_MV: u16 = 4_170;
const FULL_AFTER: Duration = Duration::from_secs(60);
/// Weight of each new reading in the smoothed voltage.
const SMOOTHING: f32 = 0.1;

/// Charge left, 0 to 100, for a resting cell voltage.
pub fn percent(mv: u16) -> u8 {
    if mv >= CURVE[0].0 {
        return 100;
    }
    for pair in CURVE.windows(2) {
        let ((hi_mv, hi_pct), (lo_mv, lo_pct)) = (pair[0], pair[1]);
        if mv >= lo_mv {
            let t = f32::from(mv - lo_mv) / f32::from(hi_mv - lo_mv);
            return (f32::from(lo_pct) + t * f32::from(hi_pct - lo_pct)).round() as u8;
        }
    }
    0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub percent: u8,
    /// USB is plugged in.
    pub charging: bool,
    /// Plugged in and the charger has finished.
    pub full: bool,
    /// On battery and nearly empty.
    pub low: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Gauge {
    smoothed: Option<f32>,
    shown: Option<u8>,
    usb: bool,
    full_since: Option<Duration>,
}

impl Gauge {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed a battery reading (already scaled back up from the divider) every half second or so.
    pub fn update(&mut self, battery_mv: u16, usb: bool, now: Duration) -> Reading {
        if usb != self.usb {
            // The charger's offset appears or disappears at once, so start over
            self.usb = usb;
            self.smoothed = None;
            self.shown = None;
            self.full_since = None;
        }
        let v = f32::from(battery_mv);
        let smoothed = match self.smoothed {
            Some(s) => s + (v - s) * SMOOTHING,
            None => v,
        };
        self.smoothed = Some(smoothed);
        let mv = smoothed.round() as u16;

        let resting = if usb {
            mv.saturating_sub(CHARGING_OFFSET_MV)
        } else {
            mv
        };
        let pct = percent(resting);
        // While charging the number only goes up, while discharging only down, so it never wobbles
        let shown = match self.shown {
            Some(prev) if usb => prev.max(pct),
            Some(prev) => prev.min(pct),
            None => pct,
        };
        self.shown = Some(shown);

        let full = if usb && mv >= FULL_MV {
            let since = *self.full_since.get_or_insert(now);
            now.saturating_sub(since) >= FULL_AFTER
        } else {
            self.full_since = None;
            false
        };
        Reading {
            percent: if full { 100 } else { shown },
            charging: usb,
            full,
            low: !usb && mv < LOW_MV,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn curve_end_points_and_middle() {
        assert_eq!(percent(4_250), 100);
        assert_eq!(percent(4_200), 100);
        assert_eq!(percent(3_840), 50);
        assert_eq!(percent(3_300), 0);
        assert_eq!(percent(3_000), 0);
        assert_eq!(percent(3_820), 45);
    }

    #[test]
    fn curve_never_goes_up_as_voltage_drops() {
        let mut last = 100;
        for mv in (3_000..=4_300).rev() {
            let p = percent(mv);
            assert!(p <= last, "{mv} mV gave {p}% after {last}%");
            last = p;
        }
    }

    #[test]
    fn charging_subtracts_the_charger_offset() {
        let mut g = Gauge::new();
        let r = g.update(3_940, true, secs(0));
        assert!(r.charging);
        assert_eq!(r.percent, percent(3_840));
    }

    #[test]
    fn charging_never_shows_a_drop() {
        let mut g = Gauge::new();
        let first = g.update(3_950, true, secs(0)).percent;
        for i in 1..50 {
            assert!(g.update(3_900, true, secs(i)).percent >= first);
        }
    }

    #[test]
    fn discharging_never_shows_a_rise() {
        let mut g = Gauge::new();
        let first = g.update(3_850, false, secs(0)).percent;
        for i in 1..50 {
            assert!(g.update(3_950, false, secs(i)).percent <= first);
        }
    }

    #[test]
    fn full_after_a_minute_at_the_top() {
        let mut g = Gauge::new();
        assert!(!g.update(4_190, true, secs(0)).full);
        assert!(!g.update(4_190, true, secs(59)).full);
        let r = g.update(4_190, true, secs(60));
        assert!(r.full);
        assert_eq!(r.percent, 100);
    }

    #[test]
    fn unplugging_starts_over() {
        let mut g = Gauge::new();
        g.update(4_190, true, secs(0));
        g.update(4_190, true, secs(61));
        let r = g.update(4_120, false, secs(62));
        assert!(!r.charging);
        assert!(!r.full);
        assert_eq!(r.percent, percent(4_120));
    }

    #[test]
    fn low_only_on_battery() {
        let mut g = Gauge::new();
        assert!(g.update(3_350, false, secs(0)).low);
        let mut g = Gauge::new();
        assert!(!g.update(3_350, true, secs(0)).low);
    }
}
