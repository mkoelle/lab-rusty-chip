//! Listening to music through the lamp's INMP441 microphone: how loud it is, and where the beats
//! fall.
//!
//! The firmware feeds every sample to a [`Meter`]. Every [`WINDOW`] samples (32 ms) the meter
//! returns a [`Sound`]:
//!
//! - **Level:** the window's loudness against the last few seconds, 0 to 1, so the lamp pulses
//!   the same with quiet or loud music.
//! - **Beat:** the bass (below about 150 Hz, where kick drums are) suddenly much stronger than
//!   over the last half second.
//! - **Quiet:** below about 48 dB SPL, a quiet room, so the lamp doesn't dance to the fridge.
//!
//! Only additions and multiplications, so it runs without a math library (`no_std`).

/// Samples per second the firmware reads. Plenty for bass and loudness.
pub const SAMPLE_RATE: u32 = 16_000;
/// Samples per [`Sound`]: 32 ms, about 31 a second.
pub const WINDOW: usize = 512;

/// Mean square of a quiet room, in 24-bit sample units. The INMP441 reads 94 dB SPL as 26 dB
/// below full scale, so 2000 (72 dB below full scale) is about 48 dB SPL.
const QUIET_ENERGY: f32 = 2000.0 * 2000.0;
/// A beat is bass this many times stronger than its recent average.
const BEAT_RATIO: f32 = 1.6;
/// Windows between beats at least: 9 x 32 ms = 288 ms, so up to about 200 beats a minute.
const BEAT_GAP: u32 = 9;
/// Windows to learn the room before reporting beats.
const WARM_UP: u32 = 16;
/// How fast the averages follow, per window: bass over about half a second, loudness over
/// about three seconds.
const BASS_FOLLOW: f32 = 0.06;
const LEVEL_FOLLOW: f32 = 0.01;
/// High-pass that removes the microphone's DC offset (about 13 Hz), and low-pass that keeps
/// the bass (about 150 Hz), both for 16 kHz.
const DC_KEEP: f32 = 0.995;
const BASS_TAKE: f32 = 0.057;

/// One window of sound.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sound {
    /// Loudness against the last few seconds: 0.5 is average, towards 1 louder.
    pub level: f32,
    /// A beat started in this window.
    pub beat: bool,
    /// Too quiet to be music.
    pub quiet: bool,
    /// The microphone sent anything but zeros. Without one, the data pin's pull-down reads
    /// all zeros.
    pub present: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Meter {
    last_in: f32,
    high: f32,
    bass: f32,
    sum: f32,
    bass_sum: f32,
    any: bool,
    count: usize,
    windows: u32,
    since_beat: u32,
    avg: f32,
    bass_avg: f32,
}

impl Meter {
    pub fn new() -> Self {
        Self {
            since_beat: BEAT_GAP,
            ..Self::default()
        }
    }

    /// One sample, as a signed 24-bit value: the INMP441's 32-bit slot shifted right by 8.
    /// Returns a [`Sound`] at the end of each window.
    pub fn push(&mut self, sample: i32) -> Option<Sound> {
        let x = sample as f32;
        self.any |= sample != 0;
        self.high = DC_KEEP * (self.high + x - self.last_in);
        self.last_in = x;
        self.bass += BASS_TAKE * (self.high - self.bass);
        self.sum += self.high * self.high;
        self.bass_sum += self.bass * self.bass;
        self.count += 1;
        (self.count == WINDOW).then(|| self.finish())
    }

    fn finish(&mut self) -> Sound {
        let energy = self.sum / WINDOW as f32;
        let bass = self.bass_sum / WINDOW as f32;
        let present = self.any;
        (self.sum, self.bass_sum, self.count, self.any) = (0.0, 0.0, 0, false);

        if self.windows == 0 {
            // Start the averages where the room is, not at zero
            (self.avg, self.bass_avg) = (energy, bass);
        }
        self.windows = self.windows.saturating_add(1);
        self.since_beat = self.since_beat.saturating_add(1);

        let quiet = energy < QUIET_ENERGY;
        let beat = !quiet
            && self.windows > WARM_UP
            && self.since_beat >= BEAT_GAP
            && bass > BEAT_RATIO * self.bass_avg;
        if beat {
            self.since_beat = 0;
        }
        let level = if energy + self.avg > 0.0 {
            energy / (energy + self.avg)
        } else {
            0.0
        };
        self.avg += LEVEL_FOLLOW * (energy - self.avg);
        self.bass_avg += BASS_FOLLOW * (bass - self.bass_avg);
        Sound {
            level,
            beat,
            quiet,
            present,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// Feeds `secs` of sound and returns every window's result. `at(t)` gives the sample
    /// (24-bit units) at `t` seconds from the start of this call.
    fn play(meter: &mut Meter, secs: f32, at: impl Fn(f32) -> f32) -> Vec<Sound> {
        let n = (secs * SAMPLE_RATE as f32) as usize;
        (0..n)
            .filter_map(|i| meter.push(at(i as f32 / SAMPLE_RATE as f32) as i32))
            .collect()
    }

    fn tone(hz: f32, amplitude: f32) -> impl Fn(f32) -> f32 {
        move |t| amplitude * (TAU * hz * t).sin()
    }

    /// A kick drum (60 Hz, 100 ms) every half second, over a quieter 1 kHz tone.
    fn music(t: f32) -> f32 {
        let kick = if t % 0.5 < 0.1 {
            300_000.0 * (TAU * 60.0 * t).sin()
        } else {
            0.0
        };
        kick + 30_000.0 * (TAU * 1_000.0 * t).sin()
    }

    fn beats(sounds: &[Sound]) -> usize {
        sounds.iter().filter(|s| s.beat).count()
    }

    #[test]
    fn one_sound_per_window() {
        let mut m = Meter::new();
        assert_eq!(play(&mut m, 1.0, tone(440.0, 50_000.0)).len(), 31);
    }

    #[test]
    fn finds_the_beat_of_a_kick_drum() {
        let mut m = Meter::new();
        play(&mut m, 1.0, music);
        let sounds = play(&mut m, 4.0, |t| music(t + 1.0));
        // A kick every half second for 4 s
        assert!(
            (7..=9).contains(&beats(&sounds)),
            "{} beats",
            beats(&sounds)
        );
        assert!(sounds.iter().all(|s| !s.quiet && s.present));
    }

    #[test]
    fn a_steady_tone_has_no_beats() {
        let mut m = Meter::new();
        let sounds = play(&mut m, 3.0, tone(80.0, 200_000.0));
        assert_eq!(beats(&sounds), 0);
    }

    #[test]
    fn a_quiet_room_is_quiet_and_never_beats() {
        let mut m = Meter::new();
        let sounds = play(&mut m, 2.0, |t| {
            // Faint hum with a little thump, well below 48 dB SPL
            let thump = if t % 0.5 < 0.1 { 1_500.0 } else { 0.0 };
            (500.0 + thump) * (TAU * 60.0 * t).sin()
        });
        assert!(sounds.iter().all(|s| s.quiet));
        assert_eq!(beats(&sounds), 0);
    }

    #[test]
    fn level_follows_the_loudness_and_settles() {
        let mut m = Meter::new();
        let steady = play(&mut m, 4.0, tone(300.0, 50_000.0));
        let settled = steady.last().unwrap().level;
        assert!((0.45..=0.55).contains(&settled), "{settled}");
        let louder = play(&mut m, 0.1, tone(300.0, 200_000.0));
        assert!(louder[1].level > 0.8, "{}", louder[1].level);
        let softer = play(&mut m, 0.1, tone(300.0, 10_000.0));
        assert!(softer[1].level < 0.2, "{}", softer[1].level);
    }

    #[test]
    fn no_microphone_reads_all_zeros() {
        let mut m = Meter::new();
        let sounds = play(&mut m, 0.5, |_| 0.0);
        assert!(sounds.iter().all(|s| !s.present && s.quiet && !s.beat));
        assert_eq!(sounds[0].level, 0.0);
    }

    #[test]
    fn a_dc_offset_alone_is_quiet() {
        let mut m = Meter::new();
        let sounds = play(&mut m, 1.0, |_| 40_000.0);
        assert!(sounds[5..].iter().all(|s| s.quiet && s.present));
    }
}
