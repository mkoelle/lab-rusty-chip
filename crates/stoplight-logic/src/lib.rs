//! Hardware-independent logic for the stoplight projects.
//!
//! Nothing in here touches GPIO, so it builds for the host and runs under `cargo test`.
//! The firmware feeds in raw button readings once per frame and applies the resulting [`Light`].
//!
//! `no_std` so the same crate works for both `esp-idf-svc` (std) and `esp-hal` (no_std) firmware.
#![cfg_attr(not(test), no_std)]

use core::fmt;

pub use debounce::{ButtonEvent, Debouncer};

pub mod modes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    Red,
    Green,
    Yellow,
}

impl Light {
    pub fn next(self) -> Self {
        match self {
            Light::Red => Light::Green,
            Light::Green => Light::Yellow,
            Light::Yellow => Light::Red,
        }
    }
}

impl fmt::Display for Light {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// A color, 0-255 per channel: an RGB lamp's pixels, or what a stoplight shows, for the remote's
/// screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const OFF: Rgb = Rgb::new(0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// This color at `level` out of 255, rounded.
    pub fn scaled(self, level: u8) -> Self {
        let s = |c: u8| ((u16::from(c) * u16::from(level) + 127) / 255) as u8;
        Self::new(s(self.r), s(self.g), s(self.b))
    }

    /// A fully saturated color at `degrees` around the color wheel: 0 red, 120 green, 240 blue.
    pub fn hue(degrees: u16) -> Self {
        let d = u32::from(degrees % 360);
        // Rises from 0 to 255 over each 60 degree sixth of the wheel
        let up = (d % 60 * 255 / 60) as u8;
        let down = 255 - up;
        match d / 60 {
            0 => Self::new(255, up, 0),
            1 => Self::new(down, 255, 0),
            2 => Self::new(0, 255, up),
            3 => Self::new(0, down, 255),
            4 => Self::new(up, 0, 255),
            _ => Self::new(255, 0, down),
        }
    }
}

/// What changed during a [`Stoplight::tick`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Changes {
    /// New light, if it changed this frame.
    pub light: Option<Light>,
    /// New auto-mode setting, if it was toggled this frame.
    pub auto_mode: Option<bool>,
}

/// Stoplight controller: auto mode cycles every `frames_per_light` ticks,
/// manual mode advances only on the advance button.
#[derive(Debug, Clone)]
pub struct Stoplight {
    light: Light,
    auto_mode: bool,
    frames: u32,
    frames_per_light: u32,
}

impl Stoplight {
    pub const fn new(frames_per_light: u32) -> Self {
        Self {
            light: Light::Red,
            auto_mode: true,
            frames: 0,
            frames_per_light,
        }
    }

    pub fn light(&self) -> Light {
        self.light
    }

    pub fn auto_mode(&self) -> bool {
        self.auto_mode
    }

    /// Advance one frame. `advance_pressed` / `auto_pressed` are debounced press edges.
    pub fn tick(&mut self, advance_pressed: bool, auto_pressed: bool) -> Changes {
        let mut changes = Changes::default();

        if auto_pressed {
            self.auto_mode = !self.auto_mode;
            self.frames = 0;
            changes.auto_mode = Some(self.auto_mode);
        }

        let advance = if self.auto_mode {
            self.frames += 1;
            self.frames >= self.frames_per_light
        } else {
            advance_pressed
        };

        if advance {
            self.frames = 0;
            self.light = self.light.next();
            changes.light = Some(self.light);
        }

        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hue_wheel() {
        assert_eq!(Rgb::hue(0), Rgb::new(255, 0, 0));
        assert_eq!(Rgb::hue(60), Rgb::new(255, 255, 0));
        assert_eq!(Rgb::hue(120), Rgb::new(0, 255, 0));
        assert_eq!(Rgb::hue(240), Rgb::new(0, 0, 255));
        assert_eq!(Rgb::hue(30), Rgb::new(255, 127, 0));
        assert_eq!(Rgb::hue(360), Rgb::hue(0));
        assert_eq!(Rgb::hue(359), Rgb::new(255, 0, 5));
    }

    #[test]
    fn light_cycles_red_green_yellow() {
        assert_eq!(Light::Red.next(), Light::Green);
        assert_eq!(Light::Green.next(), Light::Yellow);
        assert_eq!(Light::Yellow.next(), Light::Red);
    }

    #[test]
    fn light_display_matches_name() {
        assert_eq!(Light::Yellow.to_string(), "Yellow");
    }

    #[test]
    fn auto_mode_advances_after_frames() {
        let mut s = Stoplight::new(3);
        assert_eq!(s.tick(false, false).light, None);
        assert_eq!(s.tick(false, false).light, None);
        assert_eq!(s.tick(false, false).light, Some(Light::Green));
        assert_eq!(s.light(), Light::Green);
    }

    #[test]
    fn advance_button_ignored_in_auto_mode() {
        let mut s = Stoplight::new(100);
        assert_eq!(s.tick(true, false).light, None);
        assert_eq!(s.light(), Light::Red);
    }

    #[test]
    fn manual_mode_advances_only_on_button() {
        let mut s = Stoplight::new(2);
        let changes = s.tick(false, true);
        assert_eq!(changes.auto_mode, Some(false));
        for _ in 0..10 {
            assert_eq!(s.tick(false, false).light, None);
        }
        assert_eq!(s.tick(true, false).light, Some(Light::Green));
    }

    #[test]
    fn re_enabling_auto_restarts_frame_count() {
        let mut s = Stoplight::new(3);
        s.tick(false, false);
        s.tick(false, false);
        s.tick(false, true); // auto off
        let changes = s.tick(false, true); // auto on, counts as frame 1
        assert_eq!(changes.auto_mode, Some(true));
        assert_eq!(changes.light, None);
        s.tick(false, false);
        assert_eq!(s.tick(false, false).light, Some(Light::Green));
    }
}
