//! Modes for the stoplights: a traffic cycle, flashing, a countdown timer, manual control and
//! Red Light, Green Light, plus color modes that only the printed RGB lamp can show.
//!
//! The firmware turns buttons, the remote and later Home Assistant into [`Command`]s,
//! calls [`Controller::tick`] with the time since boot, and switches the lamps to match.
//!
//! [`Controller`] runs the [signal modes](ModeSet::SIGNAL). Each of them changes the lamps at most
//! a few times a second, which suits the mains stoplight's mechanical relays.

use core::fmt;
use core::time::Duration;

use crate::{Light, Rgb};

/// Which lamps are lit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lamps {
    pub red: bool,
    pub yellow: bool,
    pub green: bool,
}

impl Lamps {
    pub const OFF: Lamps = Lamps {
        red: false,
        yellow: false,
        green: false,
    };

    /// Only `light` is lit.
    pub const fn only(light: Light) -> Self {
        Lamps {
            red: matches!(light, Light::Red),
            yellow: matches!(light, Light::Yellow),
            green: matches!(light, Light::Green),
        }
    }

    /// A color for the remote's screen: the lit lamp's, red first if several are lit, or
    /// [`Rgb::OFF`].
    pub const fn color(self) -> Rgb {
        if self.red {
            Rgb::new(255, 0, 0)
        } else if self.yellow {
            Rgb::new(255, 190, 0)
        } else if self.green {
            Rgb::new(0, 220, 80)
        } else {
            Rgb::OFF
        }
    }
}

impl fmt::Display for Lamps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == Lamps::OFF {
            return f.write_str("off");
        }
        let mut first = true;
        for (lit, name) in [
            (self.red, "red"),
            (self.yellow, "yellow"),
            (self.green, "green"),
        ] {
            if lit {
                if !first {
                    f.write_str("+")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Everything off.
    Off,
    /// Green, yellow, red, repeating.
    Traffic,
    /// Red blinking once a second, like a signal at night.
    FlashRed,
    /// Yellow blinking once a second.
    FlashYellow,
    /// Talk or work timer: green, then yellow near the end, then blinking red once time is up.
    Countdown,
    /// The lamp chosen by hand, or by the remote or Home Assistant.
    Manual,
    /// Red Light, Green Light: random green and red times, with a referee override.
    RedLightGreenLight,
    /// RGB lamp only: every lens one color, picked from a list with the action.
    Color,
    /// RGB lamp only: the lenses drift through the rainbow.
    Rainbow,
    /// RGB lamp only: random colors, several times a second.
    Party,
    /// RGB lamp with a microphone only: colors step on the beat and the lenses pulse with the
    /// music.
    Music,
    /// RGB lamp only: shows what another stoplight shows.
    Mirror,
}

impl Mode {
    /// Every mode, in the order menus list them and a mode button steps through them.
    pub const ALL: [Mode; 12] = [
        Mode::Traffic,
        Mode::FlashRed,
        Mode::FlashYellow,
        Mode::Countdown,
        Mode::RedLightGreenLight,
        Mode::Manual,
        Mode::Color,
        Mode::Rainbow,
        Mode::Party,
        Mode::Music,
        Mode::Mirror,
        Mode::Off,
    ];

    /// Position in [`Mode::ALL`].
    pub const fn index(self) -> usize {
        let mut i = 0;
        while i < Self::ALL.len() {
            if Self::ALL[i] as u8 == self as u8 {
                return i;
            }
            i += 1;
        }
        0
    }

    pub const fn name(self) -> &'static str {
        match self {
            Mode::Off => "Off",
            Mode::Traffic => "Traffic",
            Mode::FlashRed => "Flashing red",
            Mode::FlashYellow => "Flashing yellow",
            Mode::Countdown => "Countdown",
            Mode::Manual => "Manual",
            Mode::RedLightGreenLight => "Red Light, Green Light",
            Mode::Color => "Color",
            Mode::Rainbow => "Rainbow",
            Mode::Party => "Party",
            Mode::Music => "Music party",
            Mode::Mirror => "Copy other light",
        }
    }
}

/// A set of modes: the ones a stoplight can run, which it tells the remote so the remote
/// lists only those.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModeSet(u16);

impl ModeSet {
    pub const EMPTY: ModeSet = ModeSet(0);
    /// Every mode.
    pub const ALL: ModeSet = ModeSet::of(&Mode::ALL);
    /// The modes [`Controller`] runs: red, yellow and green lamps that change at most a few
    /// times a second. All the mains stoplight can do.
    pub const SIGNAL: ModeSet = ModeSet::of(&[
        Mode::Traffic,
        Mode::FlashRed,
        Mode::FlashYellow,
        Mode::Countdown,
        Mode::RedLightGreenLight,
        Mode::Manual,
        Mode::Off,
    ]);

    pub const fn of(modes: &[Mode]) -> Self {
        let mut bits = 0;
        let mut i = 0;
        while i < modes.len() {
            bits |= 1 << modes[i].index();
            i += 1;
        }
        Self(bits)
    }

    /// This set with `mode` added.
    pub const fn with(self, mode: Mode) -> Self {
        Self(self.0 | 1 << mode.index())
    }

    /// This set without `mode`.
    pub const fn without(self, mode: Mode) -> Self {
        Self(self.0 & !(1 << mode.index()))
    }

    pub const fn contains(self, mode: Mode) -> bool {
        self.0 & (1 << mode.index()) != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The modes in the set, in [`Mode::ALL`] order.
    pub fn iter(self) -> impl Iterator<Item = Mode> {
        Mode::ALL.into_iter().filter(move |&m| self.contains(m))
    }

    /// The mode after `mode` in [`Mode::ALL`] order that is in the set, back to the first after
    /// the last. `mode` itself if the set is empty.
    pub fn next_after(self, mode: Mode) -> Mode {
        let n = Mode::ALL.len();
        (1..=n)
            .map(|step| Mode::ALL[(mode.index() + step) % n])
            .find(|&m| self.contains(m))
            .unwrap_or(mode)
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Timings for every mode. Later these come from Home Assistant or the remote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub traffic_green: Duration,
    pub traffic_yellow: Duration,
    pub traffic_red: Duration,
    /// Blink period for the flashing modes and for countdown overtime.
    pub flash_period: Duration,
    pub countdown: Duration,
    /// Yellow comes on when this much time is left.
    pub countdown_warning: Duration,
    pub game_green_min: Duration,
    pub game_green_max: Duration,
    /// Warning yellow between green and red; zero skips it (hard mode).
    pub game_yellow: Duration,
    pub game_red_min: Duration,
    pub game_red_max: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            traffic_green: Duration::from_secs(5),
            traffic_yellow: Duration::from_secs(2),
            traffic_red: Duration::from_secs(5),
            flash_period: Duration::from_secs(1),
            countdown: Duration::from_secs(5 * 60),
            countdown_warning: Duration::from_secs(60),
            game_green_min: Duration::from_secs(2),
            game_green_max: Duration::from_secs(8),
            game_yellow: Duration::from_millis(800),
            game_red_min: Duration::from_secs(2),
            game_red_max: Duration::from_secs(5),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Switch to this mode.
    Select(Mode),
    /// Step to the next mode the stoplight can run.
    NextMode,
    /// The mode's own action: next lamp in manual, start or stop the countdown,
    /// start the game or call red during it.
    Action,
    /// Show one lamp, switching to manual.
    Show(Light),
    /// Step the brightness, on a stoplight that can dim. The mains stoplight ignores it.
    Brightness,
}

/// Small xorshift generator, so game times are hard to predict without pulling in a crate.
#[derive(Debug, Clone)]
struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(if seed == 0 { 0x9E37_79B9 } else { seed })
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// A duration between `min` and `max`, in whole milliseconds.
    fn between(&mut self, min: Duration, max: Duration) -> Duration {
        let (lo, hi) = (min.as_millis() as u32, max.as_millis() as u32);
        if hi <= lo {
            return min;
        }
        Duration::from_millis(u64::from(lo + self.next_u32() % (hi - lo + 1)))
    }
}

#[derive(Debug, Clone)]
pub struct Controller {
    settings: Settings,
    mode: Mode,
    /// When the current mode or phase started.
    since: Duration,
    /// Lamp of the current phase in traffic, manual and the game.
    light: Light,
    /// How long the current phase lasts in traffic and the game.
    phase_len: Duration,
    /// Countdown started or game in progress.
    running: bool,
    rng: Rng,
}

impl Controller {
    /// Starts in traffic mode. `seed` makes game timings unpredictable; pass a random number.
    pub fn new(settings: Settings, seed: u32) -> Self {
        let mut c = Self {
            settings,
            mode: Mode::Traffic,
            since: Duration::ZERO,
            light: Light::Green,
            phase_len: settings.traffic_green,
            running: false,
            rng: Rng::new(seed),
        };
        c.enter(Mode::Traffic, Duration::ZERO);
        c
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Countdown started or game in progress.
    pub fn running(&self) -> bool {
        self.running
    }

    /// Time left on a running countdown; zero once time is up. `None` in every other case.
    pub fn remaining(&self, now: Duration) -> Option<Duration> {
        (self.mode == Mode::Countdown && self.running).then(|| {
            self.settings
                .countdown
                .saturating_sub(now.saturating_sub(self.since))
        })
    }

    pub fn handle(&mut self, command: Command, now: Duration) {
        match command {
            // Modes it can't run are ignored, so a stray request leaves the lamps as they are
            Command::Select(mode) if ModeSet::SIGNAL.contains(mode) => self.enter(mode, now),
            Command::Select(_) | Command::Brightness => {}
            Command::NextMode => self.enter(ModeSet::SIGNAL.next_after(self.mode), now),
            Command::Show(light) => {
                self.enter(Mode::Manual, now);
                self.light = light;
            }
            Command::Action => self.action(now),
        }
    }

    /// Advances timed phases and returns which lamps should be lit at `now`.
    pub fn tick(&mut self, now: Duration) -> Lamps {
        let elapsed = now.saturating_sub(self.since);
        match self.mode {
            Mode::Off | Mode::Color | Mode::Rainbow | Mode::Party | Mode::Music | Mode::Mirror => {
                Lamps::OFF
            }
            Mode::Manual => Lamps::only(self.light),
            Mode::FlashRed => self.blink(Light::Red, elapsed),
            Mode::FlashYellow => self.blink(Light::Yellow, elapsed),
            Mode::Traffic => {
                if elapsed >= self.phase_len {
                    let next = self.light.next();
                    self.start_phase(next, self.traffic_len(next), now);
                }
                Lamps::only(self.light)
            }
            Mode::Countdown => {
                if !self.running {
                    return Lamps::OFF;
                }
                let s = &self.settings;
                if elapsed >= s.countdown {
                    self.blink(Light::Red, elapsed - s.countdown)
                } else if elapsed + s.countdown_warning >= s.countdown {
                    Lamps::only(Light::Yellow)
                } else {
                    Lamps::only(Light::Green)
                }
            }
            Mode::RedLightGreenLight => {
                if self.running && elapsed >= self.phase_len {
                    let next = match self.light {
                        Light::Green if !self.settings.game_yellow.is_zero() => Light::Yellow,
                        Light::Green | Light::Yellow => Light::Red,
                        Light::Red => Light::Green,
                    };
                    self.start_game_phase(next, now);
                }
                Lamps::only(self.light)
            }
        }
    }

    fn enter(&mut self, mode: Mode, now: Duration) {
        self.mode = mode;
        self.since = now;
        self.running = false;
        match mode {
            Mode::Traffic => self.start_phase(Light::Green, self.settings.traffic_green, now),
            // The game waits on red until someone presses Action.
            Mode::RedLightGreenLight => self.light = Light::Red,
            Mode::Manual => self.light = Light::Red,
            _ => {}
        }
    }

    fn action(&mut self, now: Duration) {
        match self.mode {
            Mode::Manual => self.light = self.light.next(),
            Mode::Countdown => {
                self.running = !self.running;
                self.since = now;
            }
            Mode::RedLightGreenLight => {
                if self.running {
                    // Referee calls red, even mid-green.
                    self.start_game_phase(Light::Red, now);
                } else {
                    self.running = true;
                    self.start_game_phase(Light::Green, now);
                }
            }
            // Restart the cycle from green.
            Mode::Traffic => self.start_phase(Light::Green, self.settings.traffic_green, now),
            Mode::FlashRed
            | Mode::FlashYellow
            | Mode::Off
            | Mode::Color
            | Mode::Rainbow
            | Mode::Party
            | Mode::Music
            | Mode::Mirror => {}
        }
    }

    fn start_phase(&mut self, light: Light, len: Duration, now: Duration) {
        self.light = light;
        self.phase_len = len;
        self.since = now;
    }

    fn start_game_phase(&mut self, light: Light, now: Duration) {
        let s = self.settings;
        let len = match light {
            Light::Green => self.rng.between(s.game_green_min, s.game_green_max),
            Light::Yellow => s.game_yellow,
            Light::Red => self.rng.between(s.game_red_min, s.game_red_max),
        };
        self.start_phase(light, len, now);
    }

    fn traffic_len(&self, light: Light) -> Duration {
        match light {
            Light::Green => self.settings.traffic_green,
            Light::Yellow => self.settings.traffic_yellow,
            Light::Red => self.settings.traffic_red,
        }
    }

    /// On for the first half of each flash period.
    fn blink(&self, light: Light, elapsed: Duration) -> Lamps {
        let period = self.settings.flash_period.as_millis().max(2);
        if elapsed.as_millis() % period < period / 2 {
            Lamps::only(light)
        } else {
            Lamps::OFF
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn controller() -> Controller {
        Controller::new(Settings::default(), 1234)
    }

    #[test]
    fn lamps_display() {
        assert_eq!(Lamps::OFF.to_string(), "off");
        assert_eq!(Lamps::only(Light::Yellow).to_string(), "yellow");
        let both = Lamps {
            red: true,
            yellow: true,
            green: false,
        };
        assert_eq!(both.to_string(), "red+yellow");
    }

    #[test]
    fn mode_button_visits_every_signal_mode_and_wraps() {
        let mut c = controller();
        let mut seen = vec![c.mode()];
        for _ in 0..7 {
            c.handle(Command::NextMode, secs(0));
            seen.push(c.mode());
        }
        assert_eq!(
            seen,
            [
                Mode::Traffic,
                Mode::FlashRed,
                Mode::FlashYellow,
                Mode::Countdown,
                Mode::RedLightGreenLight,
                Mode::Manual,
                Mode::Off,
                Mode::Traffic
            ]
        );
    }

    #[test]
    fn ignores_modes_it_cannot_run() {
        let mut c = controller();
        c.handle(Command::Select(Mode::Rainbow), secs(1));
        assert_eq!(c.mode(), Mode::Traffic);
        assert_eq!(c.tick(secs(1)), Lamps::only(Light::Green));
        c.handle(Command::Brightness, secs(1));
        assert_eq!(c.mode(), Mode::Traffic);
    }

    #[test]
    fn mode_sets() {
        assert_eq!(ModeSet::SIGNAL.iter().count(), 7);
        assert_eq!(ModeSet::ALL.iter().collect::<Vec<_>>(), Mode::ALL);
        assert!(!ModeSet::SIGNAL.contains(Mode::Color));
        assert!(ModeSet::ALL.contains(Mode::Mirror));
        assert_eq!(ModeSet::SIGNAL.next_after(Mode::Manual), Mode::Off);
        assert_eq!(ModeSet::SIGNAL.next_after(Mode::Off), Mode::Traffic);
        assert_eq!(ModeSet::ALL.next_after(Mode::Manual), Mode::Color);
        assert_eq!(
            ModeSet::SIGNAL.next_after(Mode::Party),
            Mode::Off,
            "a mode outside the set still has a next one"
        );
        assert_eq!(ModeSet::EMPTY.next_after(Mode::Party), Mode::Party);
        let no_music = ModeSet::ALL.without(Mode::Music);
        assert!(!no_music.contains(Mode::Music));
        assert_eq!(no_music.next_after(Mode::Party), Mode::Mirror);
        assert_eq!(no_music.with(Mode::Music), ModeSet::ALL);
        for (i, m) in Mode::ALL.iter().enumerate() {
            assert_eq!(m.index(), i);
        }
    }

    #[test]
    fn traffic_cycles_green_yellow_red() {
        let mut c = controller();
        assert_eq!(c.tick(secs(0)), Lamps::only(Light::Green));
        assert_eq!(c.tick(ms(4_999)), Lamps::only(Light::Green));
        assert_eq!(c.tick(secs(5)), Lamps::only(Light::Yellow));
        assert_eq!(c.tick(secs(7)), Lamps::only(Light::Red));
        assert_eq!(c.tick(secs(12)), Lamps::only(Light::Green));
    }

    #[test]
    fn traffic_action_restarts_on_green() {
        let mut c = controller();
        c.tick(secs(6));
        c.handle(Command::Action, secs(6));
        assert_eq!(c.tick(secs(10)), Lamps::only(Light::Green));
        assert_eq!(c.tick(secs(11)), Lamps::only(Light::Yellow));
    }

    #[test]
    fn flash_red_blinks_once_a_second() {
        let mut c = controller();
        c.handle(Command::Select(Mode::FlashRed), secs(10));
        assert_eq!(c.tick(secs(10)), Lamps::only(Light::Red));
        assert_eq!(c.tick(ms(10_499)), Lamps::only(Light::Red));
        assert_eq!(c.tick(ms(10_500)), Lamps::OFF);
        assert_eq!(c.tick(secs(11)), Lamps::only(Light::Red));
    }

    #[test]
    fn countdown_waits_then_runs_green_yellow_flashing_red() {
        let mut c = controller();
        c.handle(Command::Select(Mode::Countdown), secs(0));
        assert_eq!(c.tick(secs(100)), Lamps::OFF);

        c.handle(Command::Action, secs(100));
        assert!(c.running());
        assert_eq!(c.tick(secs(100)), Lamps::only(Light::Green));
        assert_eq!(c.tick(secs(100 + 239)), Lamps::only(Light::Green));
        assert_eq!(c.tick(secs(100 + 240)), Lamps::only(Light::Yellow));
        assert_eq!(c.tick(secs(100 + 300)), Lamps::only(Light::Red));
        assert_eq!(c.tick(ms(100_000 + 300_500)), Lamps::OFF);

        c.handle(Command::Action, secs(500));
        assert!(!c.running());
        assert_eq!(c.tick(secs(500)), Lamps::OFF);
    }

    #[test]
    fn manual_shows_and_steps_lamps() {
        let mut c = controller();
        c.handle(Command::Show(Light::Yellow), secs(1));
        assert_eq!(c.mode(), Mode::Manual);
        assert_eq!(c.tick(secs(100)), Lamps::only(Light::Yellow));
        c.handle(Command::Action, secs(100));
        assert_eq!(c.tick(secs(100)), Lamps::only(Light::Red));
    }

    #[test]
    fn game_waits_on_red_until_started() {
        let mut c = controller();
        c.handle(Command::Select(Mode::RedLightGreenLight), secs(0));
        assert!(!c.running());
        assert_eq!(c.tick(secs(60)), Lamps::only(Light::Red));
    }

    #[test]
    fn game_times_stay_in_range_and_repeat_green_yellow_red() {
        let mut c = controller();
        let s = Settings::default();
        c.handle(Command::Select(Mode::RedLightGreenLight), ms(0));
        c.handle(Command::Action, ms(0));

        let mut now = ms(0);
        let mut last = c.tick(now);
        let mut changed_at = now;
        let mut seen = 0;
        while seen < 30 {
            now += ms(10);
            let lamps = c.tick(now);
            if lamps != last {
                let held = now - changed_at;
                let (lo, hi) = if last == Lamps::only(Light::Green) {
                    (s.game_green_min, s.game_green_max)
                } else if last == Lamps::only(Light::Yellow) {
                    (s.game_yellow, s.game_yellow)
                } else {
                    (s.game_red_min, s.game_red_max)
                };
                assert!(held >= lo && held <= hi + ms(10), "{last} held {held:?}");
                let expected_next = if last == Lamps::only(Light::Green) {
                    Lamps::only(Light::Yellow)
                } else if last == Lamps::only(Light::Yellow) {
                    Lamps::only(Light::Red)
                } else {
                    Lamps::only(Light::Green)
                };
                assert_eq!(lamps, expected_next);
                last = lamps;
                changed_at = now;
                seen += 1;
            }
        }
    }

    #[test]
    fn game_green_times_vary() {
        let mut c = controller();
        c.handle(Command::Select(Mode::RedLightGreenLight), ms(0));
        let mut greens = [Duration::ZERO; 5];
        for (i, slot) in greens.iter_mut().enumerate() {
            let start = secs(100 * i as u64);
            c.handle(Command::Select(Mode::RedLightGreenLight), start);
            c.handle(Command::Action, start);
            let mut now = start;
            while c.tick(now) == Lamps::only(Light::Green) {
                now += ms(10);
            }
            *slot = now - start;
        }
        assert!(greens.iter().any(|&g| g != greens[0]), "{greens:?}");
    }

    #[test]
    fn referee_calls_red_mid_green() {
        let mut c = controller();
        c.handle(Command::Select(Mode::RedLightGreenLight), ms(0));
        c.handle(Command::Action, ms(0));
        assert_eq!(c.tick(ms(500)), Lamps::only(Light::Green));
        c.handle(Command::Action, ms(500));
        assert_eq!(c.tick(ms(510)), Lamps::only(Light::Red));
        assert!(c.running());
    }

    #[test]
    fn hard_mode_skips_yellow() {
        let settings = Settings {
            game_yellow: Duration::ZERO,
            ..Settings::default()
        };
        let mut c = Controller::new(settings, 99);
        c.handle(Command::Select(Mode::RedLightGreenLight), ms(0));
        c.handle(Command::Action, ms(0));
        let mut now = ms(0);
        while c.tick(now) == Lamps::only(Light::Green) {
            now += ms(10);
        }
        assert_eq!(c.tick(now), Lamps::only(Light::Red));
    }

    #[test]
    fn changing_mode_stops_the_game() {
        let mut c = controller();
        c.handle(Command::Select(Mode::RedLightGreenLight), ms(0));
        c.handle(Command::Action, ms(0));
        c.handle(Command::NextMode, ms(100));
        assert_eq!(c.mode(), Mode::Manual);
        assert!(!c.running());
    }

    #[test]
    fn remaining_counts_down_only_while_the_countdown_runs() {
        let mut c = controller();
        assert_eq!(c.remaining(secs(0)), None);
        c.handle(Command::Select(Mode::Countdown), secs(0));
        assert_eq!(c.remaining(secs(10)), None);
        c.handle(Command::Action, secs(10));
        assert_eq!(c.remaining(secs(70)), Some(secs(240)));
        assert_eq!(c.remaining(secs(400)), Some(Duration::ZERO));
    }

    #[test]
    fn off_is_dark() {
        let mut c = controller();
        c.handle(Command::Select(Mode::Off), secs(1));
        assert_eq!(c.tick(secs(5)), Lamps::OFF);
    }
}
