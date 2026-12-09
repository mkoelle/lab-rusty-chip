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
use stoplight_link::{Lamps, Mode};
use stoplight_remote_logic::{
    ring::ACTIVE_DEGREES,
    ui::{menu_angle, MENU},
};

const CENTER: Point = Point::new(120, 120);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Home {
        title: String,
        detail: String,
        lamps: Option<Lamps>,
        battery: Battery,
    },
    Menu {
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

fn lamp_color(lamps: Lamps) -> Rgb565 {
    if lamps.red {
        Rgb565::CSS_RED
    } else if lamps.yellow {
        Rgb565::CSS_GOLD
    } else if lamps.green {
        Rgb565::CSS_LIME_GREEN
    } else {
        Rgb565::CSS_DARK_SLATE_GRAY
    }
}

fn mode_color(mode: Mode) -> Rgb565 {
    match mode {
        Mode::Off => Rgb565::CSS_DIM_GRAY,
        Mode::Traffic => Rgb565::CSS_LIME_GREEN,
        Mode::FlashRed => Rgb565::CSS_RED,
        Mode::FlashYellow => Rgb565::CSS_GOLD,
        Mode::Countdown => Rgb565::CSS_WHITE,
        Mode::Manual => Rgb565::CSS_DEEP_SKY_BLUE,
        Mode::RedLightGreenLight => Rgb565::CSS_ORANGE_RED,
    }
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
            lamps,
            battery,
        } => {
            let fill = lamps.map_or(Rgb565::CSS_DARK_SLATE_GRAY, lamp_color);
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
        }
        View::Menu { index } => {
            for (i, &mode) in MENU.iter().enumerate() {
                let at = ring_point(menu_angle(i), 98.0);
                let size = if i == *index { 22 } else { 12 };
                Circle::with_center(at, size)
                    .into_styled(PrimitiveStyle::with_fill(mode_color(mode)))
                    .draw(d)?;
                if i == *index {
                    Circle::with_center(at, size + 6)
                        .into_styled(PrimitiveStyle::with_stroke(Rgb565::WHITE, 2))
                        .draw(d)?;
                }
            }
            centered(d, MENU[*index].name(), 116, white)?;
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
