//! What the round GC9A01 display shows. Drawing is generic over any embedded-graphics target.
//!
//! The screen is redrawn only when its [`View`] changes, so the views hold just what they show.

use embedded_graphics::{
    mono_font::{
        ascii::{FONT_10X20, FONT_6X10, FONT_9X15},
        MonoTextStyle,
    },
    pixelcolor::{Rgb565, WebColors},
    prelude::*,
    primitives::{Arc, Circle, PrimitiveStyle},
    text::{Alignment, Text},
};
use stoplight_link::{Mode, Rgb};
use stoplight_remote_logic::{
    ring::ACTIVE_DEGREES,
    ui::{menu_angle, Entry},
};

const CENTER: Point = Point::new(120, 120);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Home {
        title: String,
        detail: String,
        /// What the light shows, `None` with no light in range.
        color: Option<Rgb>,
        /// The light's name.
        name: String,
        battery: Battery,
    },
    Menu {
        entries: Vec<Entry>,
        index: usize,
    },
    /// The light list: each light's name.
    Lights {
        names: Vec<String>,
        index: usize,
    },
    Charging {
        percent: u8,
        full: bool,
    },
    LowBattery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// The light's color on screen, or a dark grey when it is all off.
fn shown_color(color: Rgb) -> Rgb565 {
    if color == Rgb::OFF {
        Rgb565::CSS_DARK_SLATE_GRAY
    } else {
        Rgb565::new(color.r >> 3, color.g >> 2, color.b >> 3)
    }
}

fn entry_color(entry: Entry) -> Rgb565 {
    match entry {
        Entry::Mode(Mode::Off) => Rgb565::CSS_DIM_GRAY,
        Entry::Mode(Mode::Traffic) => Rgb565::CSS_LIME_GREEN,
        Entry::Mode(Mode::FlashRed) => Rgb565::CSS_RED,
        Entry::Mode(Mode::FlashYellow) => Rgb565::CSS_GOLD,
        Entry::Mode(Mode::Countdown) => Rgb565::CSS_WHITE,
        Entry::Mode(Mode::Manual) => Rgb565::CSS_DEEP_SKY_BLUE,
        Entry::Mode(Mode::RedLightGreenLight) => Rgb565::CSS_ORANGE_RED,
        Entry::Mode(Mode::Color) => Rgb565::CSS_MAGENTA,
        Entry::Mode(Mode::Rainbow) => Rgb565::CSS_VIOLET,
        Entry::Mode(Mode::Party) => Rgb565::CSS_HOT_PINK,
        Entry::Mode(Mode::Music) => Rgb565::CSS_DARK_ORANGE,
        Entry::Mode(Mode::Mirror) => Rgb565::CSS_SILVER,
        Entry::Brightness => Rgb565::CSS_KHAKI,
        Entry::SwitchLight => Rgb565::CSS_TURQUOISE,
    }
}

/// Dots round the ring, one per choice, the highlighted one bigger and circled.
fn ring_dots<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    colors: impl ExactSizeIterator<Item = Rgb565>,
    index: usize,
) -> Result<(), D::Error> {
    let len = colors.len();
    for (i, color) in colors.enumerate() {
        let at = ring_point(menu_angle(i, len), 98.0);
        let size = if i == index { 22 } else { 12 };
        Circle::with_center(at, size)
            .into_styled(PrimitiveStyle::with_fill(color))
            .draw(d)?;
        if i == index {
            Circle::with_center(at, size + 6)
                .into_styled(PrimitiveStyle::with_stroke(Rgb565::WHITE, 2))
                .draw(d)?;
        }
    }
    Ok(())
}

/// Screen position of a point along the ring. The ring's dead zone faces the handle at 6 o'clock,
/// and the track runs clockwise from there.
fn ring_point(ring_degrees: f32, radius: f32) -> Point {
    let screen = (90.0 + (360.0 - ACTIVE_DEGREES) / 2.0 + ring_degrees).to_radians();
    Point::new(
        CENTER.x + (radius * screen.cos()) as i32,
        CENTER.y + (radius * screen.sin()) as i32,
    )
}

fn centered<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    text: &str,
    y: i32,
    style: MonoTextStyle<'_, Rgb565>,
) -> Result<(), D::Error> {
    Text::with_alignment(text, Point::new(CENTER.x, y), style, Alignment::Center)
        .draw(d)
        .map(|_| ())
}

pub fn draw<D: DrawTarget<Color = Rgb565>>(d: &mut D, view: &View) -> Result<(), D::Error> {
    d.clear(Rgb565::BLACK)?;
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let grey = MonoTextStyle::new(&FONT_9X15, Rgb565::CSS_LIGHT_GRAY);
    let small = MonoTextStyle::new(&FONT_6X10, Rgb565::CSS_LIGHT_GRAY);
    match view {
        View::Home {
            title,
            detail,
            color,
            name,
            battery,
        } => {
            let fill = color.map_or(Rgb565::CSS_DARK_SLATE_GRAY, shown_color);
            Circle::with_center(Point::new(120, 96), 100)
                .into_styled(PrimitiveStyle::with_fill(fill))
                .draw(d)?;
            centered(d, title, 172, white)?;
            centered(d, detail, 196, grey)?;
            let level = if battery.charging {
                format!("+{}%", battery.percent)
            } else {
                format!("{}%", battery.percent)
            };
            centered(d, &level, 30, small)?;
            centered(d, name, 216, small)?;
        }
        View::Menu { entries, index } => {
            ring_dots(d, entries.iter().map(|&e| entry_color(e)), *index)?;
            let name = entries.get(*index).map_or("", |e| e.name());
            centered(d, name, 116, white)?;
            centered(d, "green: choose", 146, small)?;
            centered(d, "red: back", 160, small)?;
        }
        View::Lights { names, index } => {
            ring_dots(d, names.iter().map(|_| Rgb565::CSS_TURQUOISE), *index)?;
            centered(d, "Talk to", 92, small)?;
            centered(d, names.get(*index).map_or("", |n| n), 116, white)?;
            centered(d, "green: choose", 146, small)?;
            centered(d, "red: back", 160, small)?;
        }
        View::Charging { percent, full } => {
            let color = if *percent >= 50 {
                Rgb565::CSS_LIME_GREEN
            } else if *percent >= 20 {
                Rgb565::CSS_GOLD
            } else {
                Rgb565::CSS_RED
            };
            Circle::with_center(CENTER, 196)
                .into_styled(PrimitiveStyle::with_stroke(Rgb565::CSS_DARK_SLATE_GRAY, 12))
                .draw(d)?;
            let sweep = 360.0 * f32::from(*percent) / 100.0;
            Arc::with_center(CENTER, 196, (-90.0).deg(), sweep.deg())
                .into_styled(PrimitiveStyle::with_stroke(color, 12))
                .draw(d)?;
            let text = if *full {
                "Full".to_string()
            } else {
                format!("{percent}%")
            };
            centered(d, &text, 124, white)?;
            centered(
                d,
                if *full { "Unplug any time" } else { "Charging" },
                150,
                small,
            )?;
        }
        View::LowBattery => {
            Circle::with_center(CENTER, 196)
                .into_styled(PrimitiveStyle::with_stroke(Rgb565::CSS_RED, 12))
                .draw(d)?;
            centered(d, "Charge me", 124, white)?;
            centered(d, "Sleeping until plugged in", 150, small)?;
        }
    }
    Ok(())
}
