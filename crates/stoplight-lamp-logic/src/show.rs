//! The lamp's modes: every signal mode, run by the same [`Controller`] as the mains stoplight,
//! plus modes only RGB pixels can show: one color, a rainbow, party colors, copying another
//! stoplight, and, once its microphone has been heard, colors and pulses to music.
//!
//! [`Lamp::tick`] returns one color per lens. The firmware turns that into pixels.

use core::time::Duration;

use stoplight_logic::modes::{Command, Controller, Lamps, Mode, ModeSet, Settings};
use stoplight_logic::Rgb;

use crate::music::Sound;
use crate::pixels::{self, Lenses, Palette};

/// The modes of a lamp without a microphone: every mode but [`Mode::Music`].
pub const MODES: ModeSet = ModeSet::ALL.without(Mode::Music);
/// The modes of a lamp whose microphone has been heard.
pub const WITH_MIC: ModeSet = ModeSet::ALL;

/// The colors [`Mode::Color`] steps through with the action, and [`Mode::Party`] picks from
/// (all but the white).
pub const COLORS: [Rgb; 9] = [
    Rgb::new(255, 0, 0),    // red
    Rgb::new(255, 50, 0),   // orange
    Rgb::new(255, 110, 0),  // amber
    Rgb::new(0, 255, 110),  // signal green
    Rgb::new(0, 180, 255),  // sky blue
    Rgb::new(0, 0, 255),    // blue
    Rgb::new(130, 0, 255),  // purple
    Rgb::new(255, 0, 110),  // pink
    Rgb::new(255, 170, 90), // warm white
];
const PARTY_COLORS: usize = COLORS.len() - 1;

/// One trip round the color wheel in [`Mode::Rainbow`].
pub const RAINBOW_PERIOD: Duration = Duration::from_secs(12);
/// How long each color lasts in [`Mode::Party`].
pub const PARTY_STEP: Duration = Duration::from_millis(300);

/// [`Mode::Music`]: each beat flashes the lenses to full, fading over this long.
pub const PULSE: Duration = Duration::from_millis(350);
/// Without a beat for this long, the colors keep moving by themselves, every [`DRIFT`].
const BEAT_LOST: Duration = Duration::from_secs(2);
pub const DRIFT: Duration = Duration::from_millis(1_500);
/// Without a sound from the microphone for this long, it counts as quiet.
const MIC_LOST: Duration = Duration::from_secs(1);
/// Brightness between beats, out of 1: a glow when quiet, and with music a base plus a swing
/// that follows the loudness.
const QUIET_GLOW: f32 = 0.12;
const MUSIC_BASE: f32 = 0.2;
const MUSIC_SWING: f32 = 0.5;

/// What [`Mode::Music`] keeps between frames.
#[derive(Debug, Clone, Default)]
struct Music {
    /// The top lens's place in the party colors; the lenses below show the next ones.
    color: usize,
    /// When the colors last moved.
    moved: Duration,
    beat: Option<Duration>,
    level: f32,
    quiet: bool,
    heard: Option<Duration>,
}

/// What the lamp copies from its leader's status in [`Mode::Mirror`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Copied {
    /// The leader runs a signal mode, so `lamps` says what it shows. Otherwise `color` does.
    pub signal: bool,
    pub lamps: Lamps,
    pub color: Rgb,
}

/// What the lamp shows at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub lenses: Lenses,
    /// The lit lamps in a signal mode (or copied from one), otherwise all off.
    pub lamps: Lamps,
    /// The main color, for the remote's screen.
    pub color: Rgb,
}

#[derive(Debug, Clone)]
pub struct Lamp {
    signal: Controller,
    modes: ModeSet,
    music: Music,
    mode: Mode,
    since: Duration,
    color: usize,
    brightness: u8,
    seed: u32,
}

impl Lamp {
    /// Starts in `start`. `seed` makes game timings and party colors unpredictable; pass a
    /// random number.
    pub fn new(start: Mode, settings: Settings, seed: u32) -> Self {
        let mut lamp = Self {
            signal: Controller::new(settings, seed),
            modes: MODES,
            music: Music::default(),
            mode: Mode::Traffic,
            since: Duration::ZERO,
            color: 0,
            brightness: pixels::BRIGHTNESS_STEPS[0],
            seed,
        };
        lamp.enter(start, Duration::ZERO);
        lamp
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The modes it can run: [`MODES`], or [`WITH_MIC`] once the microphone has been heard.
    pub fn modes(&self) -> ModeSet {
        self.modes
    }

    /// A window of sound from the microphone. Call for every one, in any mode.
    pub fn hear(&mut self, sound: Sound, now: Duration) {
        if sound.present {
            self.modes = WITH_MIC;
        }
        let m = &mut self.music;
        m.level = sound.level;
        m.quiet = sound.quiet;
        m.heard = Some(now);
        if sound.beat {
            m.color = (m.color + 1) % PARTY_COLORS;
            m.moved = now;
            m.beat = Some(now);
        }
    }

    /// Brightness out of 255, applied to every pixel.
    pub fn brightness(&self) -> u8 {
        self.brightness
    }

    /// Countdown started or game in progress.
    pub fn running(&self) -> bool {
        is_signal(self.mode) && self.signal.running()
    }

    /// Time left on a running countdown.
    pub fn remaining(&self, now: Duration) -> Option<Duration> {
        self.signal.remaining(now).filter(|_| is_signal(self.mode))
    }

    pub fn handle(&mut self, command: Command, now: Duration) {
        match command {
            Command::Select(mode) if self.modes.contains(mode) => self.enter(mode, now),
            Command::Select(_) => {}
            Command::NextMode => self.enter(self.modes.next_after(self.mode), now),
            Command::Show(light) => {
                self.mode = Mode::Manual;
                self.signal.handle(Command::Show(light), now);
            }
            Command::Action if is_signal(self.mode) => self.signal.handle(Command::Action, now),
            Command::Action if self.mode == Mode::Color => {
                self.color = (self.color + 1) % COLORS.len();
            }
            Command::Action => {}
            Command::Brightness => self.brightness = pixels::next_brightness(self.brightness),
        }
    }

    /// What to show at `now`. `copied` is the leader's latest status, for [`Mode::Mirror`].
    pub fn tick(&mut self, now: Duration, palette: &Palette, copied: Option<Copied>) -> Shown {
        let elapsed = now.saturating_sub(self.since);
        let colored = |lenses: Lenses| Shown {
            lenses,
            lamps: Lamps::OFF,
            color: lenses.main(),
        };
        match self.mode {
            m if is_signal(m) => signal(self.signal.tick(now), palette),
            Mode::Color => colored(Lenses::all(COLORS[self.color])),
            Mode::Rainbow => {
                let period = RAINBOW_PERIOD.as_millis();
                let base = (elapsed.as_millis() % period * 360 / period) as u16;
                // Each lens a third of the wheel from the next
                colored(Lenses {
                    red: Rgb::hue(base),
                    yellow: Rgb::hue(base + 120),
                    green: Rgb::hue(base + 240),
                })
            }
            Mode::Party => {
                let slot = (elapsed.as_millis() / PARTY_STEP.as_millis()) as u32;
                let pick = |lens: u32| COLORS[mix(self.seed, slot, lens) as usize % PARTY_COLORS];
                colored(Lenses {
                    red: pick(0),
                    yellow: pick(1),
                    green: pick(2),
                })
            }
            Mode::Music => colored(self.music_lenses(now)),
            // Mirror, and any mode added later
            _ => match copied {
                Some(c) if c.signal => signal(c.lamps, palette),
                Some(c) => colored(Lenses::all(c.color)),
                None => colored(Lenses::OFF),
            },
        }
    }

    /// Colors move up the lamp one step per beat, and every lens flashes and fades with it.
    /// Between beats the brightness follows the loudness; without music the colors drift and
    /// glow dimly.
    fn music_lenses(&mut self, now: Duration) -> Lenses {
        let m = &mut self.music;
        let beat_lost = m
            .beat
            .map_or(true, |at| now.saturating_sub(at) >= BEAT_LOST);
        if beat_lost && now.saturating_sub(m.moved) >= DRIFT {
            m.color = (m.color + 1) % PARTY_COLORS;
            m.moved = now;
        }
        let pulse = m.beat.map_or(0.0, |at| {
            let left = 1.0 - now.saturating_sub(at).as_secs_f32() / PULSE.as_secs_f32();
            // Fades fast at first, then slower
            if left > 0.0 {
                left * left
            } else {
                0.0
            }
        });
        let quiet = m.quiet
            || m.heard
                .map_or(true, |at| now.saturating_sub(at) >= MIC_LOST);
        let base = if quiet {
            QUIET_GLOW
        } else {
            MUSIC_BASE + MUSIC_SWING * m.level
        };
        let level = (pulse.max(base).min(1.0) * 255.0) as u8;
        let pick = |i: usize| COLORS[(m.color + i) % PARTY_COLORS].scaled(level);
        Lenses {
            red: pick(0),
            yellow: pick(1),
            green: pick(2),
        }
    }

    fn enter(&mut self, mode: Mode, now: Duration) {
        self.mode = mode;
        self.since = now;
        if is_signal(mode) {
            self.signal.handle(Command::Select(mode), now);
        }
    }
}

/// Whether `mode` is one the [`Controller`] runs.
pub fn is_signal(mode: Mode) -> bool {
    ModeSet::SIGNAL.contains(mode)
}

fn signal(lamps: Lamps, palette: &Palette) -> Shown {
    Shown {
        lenses: Lenses::signal(lamps, palette),
        lamps,
        color: lamps.color(),
    }
}

/// Scrambles the seed, time slot and lens into a number that looks random.
fn mix(seed: u32, slot: u32, lens: u32) -> u32 {
    let mut x = seed ^ slot.wrapping_mul(0x9E37_79B9) ^ lens.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ (x >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stoplight_logic::Light;

    const P: Palette = Palette::SIGNAL;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn lamp(start: Mode) -> Lamp {
        Lamp::new(start, Settings::default(), 42)
    }

    #[test]
    fn signal_modes_run_like_the_controller() {
        let mut l = lamp(Mode::Traffic);
        let shown = l.tick(ms(0), &P, None);
        assert_eq!(shown.lamps, Lamps::only(Light::Green));
        assert_eq!(shown.lenses.green, P.green);
        assert_eq!(shown.lenses.red, Rgb::OFF);
        assert_eq!(shown.color, Lamps::only(Light::Green).color());

        l.handle(Command::Select(Mode::Countdown), ms(10));
        l.handle(Command::Action, ms(20));
        assert!(l.running());
        assert_eq!(l.remaining(ms(1_020)), Some(Duration::from_secs(299)));
    }

    #[test]
    fn color_mode_steps_through_the_colors() {
        let mut l = lamp(Mode::Color);
        assert_eq!(l.tick(ms(0), &P, None).lenses, Lenses::all(COLORS[0]));
        l.handle(Command::Action, ms(5));
        let shown = l.tick(ms(10), &P, None);
        assert_eq!(shown.lenses, Lenses::all(COLORS[1]));
        assert_eq!(shown.lamps, Lamps::OFF);
        assert_eq!(shown.color, COLORS[1]);
        for _ in 0..COLORS.len() - 1 {
            l.handle(Command::Action, ms(20));
        }
        assert_eq!(l.tick(ms(30), &P, None).color, COLORS[0], "wraps round");
        assert!(!l.running());
    }

    #[test]
    fn rainbow_drifts_with_lenses_a_third_apart() {
        let mut l = lamp(Mode::Off);
        l.handle(Command::Select(Mode::Rainbow), ms(1_000));
        let start = l.tick(ms(1_000), &P, None).lenses;
        assert_eq!(start.red, Rgb::hue(0));
        assert_eq!(start.yellow, Rgb::hue(120));
        assert_eq!(start.green, Rgb::hue(240));
        let later = l.tick(ms(1_000 + 3_000), &P, None).lenses;
        assert_eq!(later.red, Rgb::hue(90));
        let round = l.tick(ms(1_000 + 12_000), &P, None).lenses;
        assert_eq!(round, start);
    }

    #[test]
    fn party_changes_each_step_and_never_shows_white() {
        let mut l = lamp(Mode::Party);
        let a = l.tick(ms(0), &P, None).lenses;
        assert_eq!(l.tick(ms(299), &P, None).lenses, a, "steady within a step");
        let mut changed = false;
        for step in 1..20 {
            let shown = l.tick(ms(step * 300), &P, None).lenses;
            changed |= shown != a;
            for c in [shown.red, shown.yellow, shown.green] {
                assert!(COLORS[..PARTY_COLORS].contains(&c));
            }
        }
        assert!(changed);
    }

    #[test]
    fn mirror_copies_the_leader_or_goes_dark() {
        let mut l = lamp(Mode::Mirror);
        assert_eq!(l.tick(ms(0), &P, None).lenses, Lenses::OFF);
        let red = Copied {
            signal: true,
            lamps: Lamps::only(Light::Red),
            color: Lamps::only(Light::Red).color(),
        };
        let shown = l.tick(ms(10), &P, Some(red));
        assert_eq!(shown.lenses.red, P.red);
        assert_eq!(shown.lamps, Lamps::only(Light::Red));
        let blue = Copied {
            signal: false,
            lamps: Lamps::OFF,
            color: Rgb::new(0, 0, 255),
        };
        let shown = l.tick(ms(20), &P, Some(blue));
        assert_eq!(shown.lenses, Lenses::all(Rgb::new(0, 0, 255)));
        assert_eq!(shown.lamps, Lamps::OFF);
    }

    fn sound(level: f32, beat: bool, quiet: bool) -> Sound {
        Sound {
            level,
            beat,
            quiet,
            present: true,
        }
    }

    #[test]
    fn music_party_needs_the_microphone() {
        let mut l = lamp(Mode::Party);
        assert!(!l.modes().contains(Mode::Music));
        l.handle(Command::Select(Mode::Music), ms(0));
        assert_eq!(l.mode(), Mode::Party, "no microphone heard yet");
        l.handle(Command::NextMode, ms(0));
        assert_eq!(l.mode(), Mode::Mirror, "skips music party");

        // All zeros: no microphone fitted
        l.hear(Sound::default(), ms(10));
        assert!(!l.modes().contains(Mode::Music));
        l.hear(sound(0.5, false, true), ms(20));
        assert_eq!(l.modes(), WITH_MIC);
        l.handle(Command::Select(Mode::Music), ms(30));
        assert_eq!(l.mode(), Mode::Music);
    }

    #[test]
    fn a_beat_moves_the_colors_up_and_flashes() {
        let mut l = lamp(Mode::Music);
        l.hear(sound(0.5, false, false), ms(0));
        let before = l.tick(ms(0), &P, None).lenses;
        // Between beats: base brightness from the loudness, 0.2 + 0.5 x 0.5
        assert_eq!(before.red, COLORS[0].scaled(114));
        assert_eq!(before.yellow, COLORS[1].scaled(114));

        l.hear(sound(0.5, true, false), ms(100));
        let flash = l.tick(ms(100), &P, None).lenses;
        assert_eq!(
            flash.red, COLORS[1],
            "the middle color moved to the top, at full"
        );
        assert_eq!(flash.yellow, COLORS[2]);
        assert_eq!(flash.green, COLORS[3]);

        let fading = l.tick(ms(200), &P, None).lenses;
        assert!(fading.red.r < 255 && fading.red.r > 114, "{:?}", fading.red);
        let after = l.tick(ms(100 + 350), &P, None).lenses;
        assert_eq!(after.red, COLORS[1].scaled(114), "back to the base");
    }

    #[test]
    fn louder_music_glows_brighter_between_beats() {
        let mut l = lamp(Mode::Music);
        l.hear(sound(0.2, false, false), ms(0));
        let soft = l.tick(ms(0), &P, None).lenses.red;
        l.hear(sound(0.9, false, false), ms(30));
        let loud = l.tick(ms(30), &P, None).lenses.red;
        assert!(loud.r > soft.r, "{soft:?} {loud:?}");
    }

    #[test]
    fn without_music_the_colors_drift_and_glow() {
        let mut l = lamp(Mode::Music);
        l.hear(sound(0.0, false, true), ms(0));
        let a = l.tick(ms(0), &P, None).lenses;
        assert_eq!(a.red, COLORS[0].scaled(30), "a dim glow");
        assert_eq!(l.tick(ms(1_400), &P, None).lenses, a);
        let b = l.tick(ms(1_500), &P, None).lenses;
        assert_eq!(b.red, COLORS[1].scaled(30), "moved up by itself");
    }

    #[test]
    fn a_silent_microphone_counts_as_quiet() {
        let mut l = lamp(Mode::Music);
        l.hear(sound(0.9, false, false), ms(0));
        assert_eq!(l.tick(ms(500), &P, None).lenses.red, COLORS[0].scaled(165));
        let lost = l.tick(ms(1_000), &P, None).lenses;
        assert_eq!(lost.red, COLORS[0].scaled(30));
    }

    #[test]
    fn next_mode_visits_every_mode() {
        let mut l = lamp(Mode::Traffic);
        l.hear(sound(0.5, false, true), ms(0));
        let mut seen = vec![l.mode()];
        for _ in 0..Mode::ALL.len() {
            l.handle(Command::NextMode, ms(0));
            seen.push(l.mode());
        }
        assert_eq!(&seen[..Mode::ALL.len()], Mode::ALL);
        assert_eq!(seen[Mode::ALL.len()], Mode::Traffic);
    }

    #[test]
    fn show_switches_to_manual_from_any_mode() {
        let mut l = lamp(Mode::Rainbow);
        l.handle(Command::Show(Light::Yellow), ms(0));
        assert_eq!(l.mode(), Mode::Manual);
        assert_eq!(l.tick(ms(0), &P, None).lamps, Lamps::only(Light::Yellow));
    }

    #[test]
    fn brightness_steps_and_running_is_only_for_signal_modes() {
        let mut l = lamp(Mode::Countdown);
        l.handle(Command::Action, ms(0));
        assert!(l.running());
        l.handle(Command::Select(Mode::Party), ms(10));
        assert!(!l.running());
        assert_eq!(l.remaining(ms(20)), None);
        assert_eq!(l.brightness(), 255);
        l.handle(Command::Brightness, ms(30));
        assert_eq!(l.brightness(), 128);
    }
}
