//! Handheld remote for the `atomizer` project: one button and an OLED.
//!
//! Wiring (see readme.md in this folder):
//! - GPIO21 -> OLED SDA
//! - GPIO22 -> OLED SCL
//! - GPIO19 <- button to GND (internal pull-up)

#[path = "../../atomizer/src/radio.rs"]
mod radio;

use std::thread;
use std::time::{Duration, Instant};

use anyhow::anyhow;
use atomizer_link::{Message, Remote};
use debounce::{ButtonEvent, Debouncer};
use embedded_graphics::{
    mono_font::{ascii::FONT_6X10, MonoTextStyle},
    pixelcolor::BinaryColor,
    prelude::*,
    text::Text,
};
use esp_idf_svc::{
    hal::{
        gpio::{PinDriver, Pull},
        i2c::{I2cConfig, I2cDriver},
        peripherals::Peripherals,
        units::KiloHertz,
    },
    nvs::EspDefaultNvsPartition,
};
use radio::Radio;
use ssd1306::{mode::BufferedGraphicsMode, prelude::*, I2CDisplayInterface, Ssd1306};

const FRAME_INTERVAL: Duration = Duration::from_millis(10);
const BUTTON_DEBOUNCE_FRAMES: u8 = 3;

type Display<'d> = Ssd1306<
    I2CInterface<I2cDriver<'d>>,
    DisplaySize128x32,
    BufferedGraphicsMode<DisplaySize128x32>,
>;

fn main() -> anyhow::Result<()> {
    // It is necessary to call this function once. Otherwise some patches to the runtime
    // implemented by esp-idf-sys might not link properly. See https://github.com/esp-rs/esp-idf-template/issues/71
    esp_idf_svc::sys::link_patches();

    // Bind the log crate to the ESP Logging facilities
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    let button_pin = PinDriver::input(pins.gpio19, Pull::Up)?;
    let mut button = Debouncer::new(BUTTON_DEBOUNCE_FRAMES);
    let mut button_ready = false;

    let config = I2cConfig::new().baudrate(KiloHertz(400).into());
    let i2c_driver = I2cDriver::new(peripherals.i2c0, pins.gpio21, pins.gpio22, &config)?;
    let mut display = Ssd1306::new(
        I2CDisplayInterface::new(i2c_driver),
        DisplaySize128x32,
        DisplayRotation::Rotate0,
    )
    .into_buffered_graphics_mode();
    // display-interface errors don't implement std::error::Error, so map them by hand
    display
        .init()
        .map_err(|e| anyhow!("Display init error: {e:?}"))?;

    let radio = Radio::new(peripherals.modem, EspDefaultNvsPartition::take()?)?;
    // SAFETY: plain FFI call. Random because the controller ignores a sequence number it just saw.
    let mut remote = Remote::new(unsafe { esp_idf_svc::sys::esp_random() });
    let boot = Instant::now();
    let mut shown = None;
    log::info!("Remote ready");

    loop {
        let now = boot.elapsed();

        // Held since startup means a wiring fault, not a press, so wait for a release first
        button_ready |= button_pin.is_high();
        match button.update(button_pin.is_low()) {
            Some(ButtonEvent::Pressed) if button_ready => remote.button_pressed(now),
            Some(ButtonEvent::Released) => remote.button_released(now),
            _ => {}
        }
        while let Some(message) = radio.receive() {
            if let Message::Status(status) = message {
                remote.status_received(status, now);
            }
        }
        if let Some(command) = remote.poll(now) {
            radio.send(Message::Command(command));
        }

        let lines = remote.lines(now);
        if shown.as_ref() != Some(&lines) {
            log::info!("Display: {lines:?}");
            // Keep going on a display error, so the button still works
            if let Err(e) = draw(&mut display, &lines) {
                log::warn!("{e}");
            }
            shown = Some(lines);
        }

        // Sleeping yields to the scheduler so the watchdog won't trigger
        thread::sleep(FRAME_INTERVAL);
    }
}

fn draw(display: &mut Display, lines: &[String; 3]) -> anyhow::Result<()> {
    let style = MonoTextStyle::new(&FONT_6X10, BinaryColor::On);
    display.clear_buffer();
    for (line, y) in lines.iter().zip([7, 18, 29]) {
        Text::new(line, Point::new(0, y), style)
            .draw(display)
            .map_err(|e| anyhow!("Draw error: {e:?}"))?;
    }
    display.flush().map_err(|e| anyhow!("Flush error: {e:?}"))
}
