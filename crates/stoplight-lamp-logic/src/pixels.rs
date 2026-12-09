//! Colors for the lamp's WS2812B pixels.
//!
//! The pixels are short rows of LED strip behind each of the three printed lenses, chained
//! into one data line. [`fill`] turns one color per lens ([`Lenses`]) into one color per pixel,
//! and [`limit`] dims the whole frame if it would draw more current than allowed.

use stoplight_logic::modes::Lamps;
use stoplight_logic::Light;

/// One pixel's color. The strip driver sends it in the strip's own byte order (GRB for the
/// WS2812B).
pub use stoplight_logic::Rgb;

/// Each lens's color at full brightness.
///
/// Plain RGB yellow and green look lime and too pure next to a real signal, which uses
/// amber (about 590 nm) and a blue-green (about 505 nm). These mixes are a starting point:
/// tune them by eye through the printed grey lens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub red: Rgb,
    pub yellow: Rgb,
    pub green: Rgb,
}

impl Palette {
    pub const SIGNAL: Palette = Palette {
        red: Rgb::new(255, 0, 0),
        yellow: Rgb::new(255, 110, 0),
        green: Rgb::new(0, 255, 110),
    };

    pub const fn color(&self, light: Light) -> Rgb {
        match light {
            Light::Red => self.red,
            Light::Yellow => self.yellow,
            Light::Green => self.green,
        }
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::SIGNAL
    }
}

/// Which lens each run of pixels sits behind, in the order the data passes through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// Lenses in data order: the first `per_lens` pixels are behind `order[0]`, and so on.
    pub order: [Light; 3],
    /// Pixels behind each lens.
    pub per_lens: usize,
}

impl Layout {
    /// The printed lamp: the ESP32 sits in the bottom (green) section, so the data line
    /// runs up through green, then yellow, then red. 31 pixels per lens, in rows of
    /// 5-7-7-7-5 cut from a 60 LED/m strip.
    pub const PRINTED: Layout = Layout {
        order: [Light::Green, Light::Yellow, Light::Red],
        per_lens: 31,
    };

    pub const fn pixels(&self) -> usize {
        self.per_lens * 3
    }
}

/// One color for each lens, named by the lens's place: red at the top, green at the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lenses {
    pub red: Rgb,
    pub yellow: Rgb,
    pub green: Rgb,
}

impl Lenses {
    pub const OFF: Lenses = Lenses::all(Rgb::OFF);

    /// The lit lamps in their signal colors.
    pub fn signal(lamps: Lamps, palette: &Palette) -> Self {
        let pick = |lit: bool, color: Rgb| if lit { color } else { Rgb::OFF };
        Self {
            red: pick(lamps.red, palette.red),
            yellow: pick(lamps.yellow, palette.yellow),
            green: pick(lamps.green, palette.green),
        }
    }

    /// Every lens the same color.
    pub const fn all(color: Rgb) -> Self {
        Self {
            red: color,
            yellow: color,
            green: color,
        }
    }

    pub const fn get(&self, light: Light) -> Rgb {
        match light {
            Light::Red => self.red,
            Light::Yellow => self.yellow,
            Light::Green => self.green,
        }
    }

    /// The first lit lens's color, top down, or [`Rgb::OFF`]: what the remote shows for it.
    pub fn main(&self) -> Rgb {
        [self.red, self.yellow, self.green]
            .into_iter()
            .find(|&c| c != Rgb::OFF)
            .unwrap_or(Rgb::OFF)
    }
}

/// Fills `frame` with each lens's color at `brightness` out of 255. Pixels past the layout's end
/// are turned off.
pub fn fill(frame: &mut [Rgb], layout: &Layout, lenses: &Lenses, brightness: u8) {
    frame.fill(Rgb::OFF);
    for (i, &light) in layout.order.iter().enumerate() {
        let color = lenses.get(light).scaled(brightness);
        let start = (i * layout.per_lens).min(frame.len());
        let end = ((i + 1) * layout.per_lens).min(frame.len());
        frame[start..end].fill(color);
    }
}

/// How much current the strip draws, for [`limit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Power {
    /// Current of one color channel at 255. About 12-20 mA on a WS2812B; 20 is the safe guess.
    pub ma_per_channel: u32,
    /// Each pixel's own draw with its LEDs off.
    pub idle_ma_per_pixel: u32,
    /// What the strip may draw in total. Leave room for the ESP32 (about 250 mA with Wi-Fi).
    pub budget_ma: u32,
}

/// What the lamp lets the strip draw. Below the supply's limit, because the sections are closed
/// PLA boxes: 2.5 A is about 4 W of heat in each section with all three lenses lit, and one
/// lens in a signal mode only draws about 1 A anyway.
pub const LAMP_POWER: Power = Power {
    budget_ma: 2500,
    ..Power::SUPPLY_5V_4A
};

impl Power {
    /// A 5 V 4 A supply feeding the strip and the ESP32.
    pub const SUPPLY_5V_4A: Power = Power {
        ma_per_channel: 20,
        idle_ma_per_pixel: 1,
        budget_ma: 3500,
    };

    /// Estimated draw of `frame`, in mA.
    pub fn current_ma(&self, frame: &[Rgb]) -> u32 {
        self.idle_ma(frame) + self.led_ma(frame)
    }

    fn idle_ma(&self, frame: &[Rgb]) -> u32 {
        frame.len() as u32 * self.idle_ma_per_pixel
    }

    fn led_ma(&self, frame: &[Rgb]) -> u32 {
        let levels: u32 = frame
            .iter()
            .map(|p| u32::from(p.r) + u32::from(p.g) + u32::from(p.b))
            .sum();
        levels * self.ma_per_channel / 255
    }
}

/// Dims the whole frame evenly so it draws no more than `power.budget_ma`, keeping each
/// color's mix. Returns the level it scaled by, 255 when nothing had to change.
pub fn limit(frame: &mut [Rgb], power: &Power) -> u8 {
    let led = power.led_ma(frame);
    let available = power.budget_ma.saturating_sub(power.idle_ma(frame));
    if led <= available {
        return 255;
    }
    // Round down, so the result never lands just over the budget
    let level = (available * 255 / led) as u8;
    for p in frame.iter_mut() {
        let s = |c: u8| (u16::from(c) * u16::from(level) / 255) as u8;
        *p = Rgb::new(s(p.r), s(p.g), s(p.b));
    }
    level
}

/// Brightness steps the remote's Brightness entry cycles through: full, half, night.
pub const BRIGHTNESS_STEPS: [u8; 3] = [255, 128, 40];

/// The step after `level` in [`BRIGHTNESS_STEPS`], back to the first after the last.
pub fn next_brightness(level: u8) -> u8 {
    let i = BRIGHTNESS_STEPS.iter().position(|&s| s == level);
    BRIGHTNESS_STEPS[i.map_or(0, |i| (i + 1) % BRIGHTNESS_STEPS.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = Layout::PRINTED.pixels();

    fn frame(lamps: Lamps, brightness: u8) -> [Rgb; N] {
        let mut f = [Rgb::new(9, 9, 9); N];
        let lenses = Lenses::signal(lamps, &Palette::SIGNAL);
        fill(&mut f, &Layout::PRINTED, &lenses, brightness);
        f
    }

    #[test]
    fn printed_layout_has_93_pixels() {
        assert_eq!(N, 93);
    }

    #[test]
    fn only_the_lit_lens_lights_in_data_order() {
        let f = frame(Lamps::only(Light::Red), 255);
        // Data runs green, yellow, red, so red is the last 31 pixels
        assert!(f[..62].iter().all(|&p| p == Rgb::OFF));
        assert!(f[62..].iter().all(|&p| p == Palette::SIGNAL.red));

        let f = frame(Lamps::only(Light::Green), 255);
        assert!(f[..31].iter().all(|&p| p == Palette::SIGNAL.green));
        assert!(f[31..].iter().all(|&p| p == Rgb::OFF));
    }

    #[test]
    fn off_clears_every_pixel() {
        assert!(frame(Lamps::OFF, 255).iter().all(|&p| p == Rgb::OFF));
    }

    #[test]
    fn several_lamps_can_be_lit() {
        let lamps = Lamps {
            red: true,
            yellow: true,
            green: false,
        };
        let f = frame(lamps, 255);
        assert_eq!(f[31], Palette::SIGNAL.yellow);
        assert_eq!(f[92], Palette::SIGNAL.red);
        assert_eq!(f[0], Rgb::OFF);
    }

    #[test]
    fn brightness_scales_and_rounds() {
        assert_eq!(Rgb::new(255, 110, 0).scaled(128), Rgb::new(128, 55, 0));
        assert_eq!(Rgb::new(255, 255, 255).scaled(255), Rgb::new(255, 255, 255));
        assert_eq!(Rgb::new(255, 1, 0).scaled(0), Rgb::OFF);
        assert_eq!(frame(Lamps::only(Light::Red), 40)[80], Rgb::new(40, 0, 0));
    }

    #[test]
    fn short_frame_does_not_panic() {
        let mut f = [Rgb::OFF; 10];
        let lenses = Lenses::signal(Lamps::only(Light::Yellow), &Palette::SIGNAL);
        fill(&mut f, &Layout::PRINTED, &lenses, 255);
        assert!(f.iter().all(|&p| p == Rgb::OFF));
    }

    #[test]
    fn each_lens_takes_its_own_color() {
        let lenses = Lenses {
            red: Rgb::new(1, 2, 3),
            yellow: Rgb::OFF,
            green: Rgb::new(0, 0, 255),
        };
        let mut f = [Rgb::OFF; N];
        fill(&mut f, &Layout::PRINTED, &lenses, 255);
        assert_eq!(f[0], Rgb::new(0, 0, 255));
        assert_eq!(f[40], Rgb::OFF);
        assert_eq!(f[92], Rgb::new(1, 2, 3));
        assert_eq!(lenses.main(), Rgb::new(1, 2, 3));
        assert_eq!(Lenses::OFF.main(), Rgb::OFF);
    }

    #[test]
    fn three_white_lenses_stay_within_the_lamp_budget() {
        let mut f = [Rgb::OFF; N];
        fill(
            &mut f,
            &Layout::PRINTED,
            &Lenses::all(Rgb::new(255, 255, 255)),
            255,
        );
        assert!(limit(&mut f, &LAMP_POWER) < 255);
        assert!(LAMP_POWER.current_ma(&f) <= 2500);
    }

    #[test]
    fn one_full_lens_is_within_a_4a_supply() {
        let mut f = frame(Lamps::only(Light::Yellow), 255);
        let p = Power::SUPPLY_5V_4A;
        // 31 pixels x (255 + 110) x 20 mA / 255, plus 93 mA idle
        assert_eq!(p.current_ma(&f), 887 + 93);
        assert_eq!(limit(&mut f, &p), 255);
        assert_eq!(f[31], Palette::SIGNAL.yellow);
    }

    #[test]
    fn limit_dims_evenly_to_the_budget() {
        let mut f = [Rgb::new(255, 255, 255); N];
        let p = Power {
            budget_ma: 1000,
            ..Power::SUPPLY_5V_4A
        };
        assert_eq!(p.current_ma(&f), 93 * 60 + 93);
        let level = limit(&mut f, &p);
        assert!(level < 255);
        assert!(p.current_ma(&f) <= 1000, "{} mA", p.current_ma(&f));
        assert!(f.iter().all(|&px| px.r == px.g && px.g == px.b));
    }

    #[test]
    fn limit_with_no_room_turns_leds_off() {
        let mut f = [Rgb::new(255, 0, 0); N];
        let p = Power {
            budget_ma: 10,
            ..Power::SUPPLY_5V_4A
        };
        assert_eq!(limit(&mut f, &p), 0);
        assert!(f.iter().all(|&px| px == Rgb::OFF));
    }

    #[test]
    fn brightness_steps_cycle() {
        assert_eq!(next_brightness(255), 128);
        assert_eq!(next_brightness(128), 40);
        assert_eq!(next_brightness(40), 255);
        assert_eq!(
            next_brightness(77),
            255,
            "an unknown level restarts at full"
        );
    }
}
