//! Controller for a mains-powered stoplight with LED lamps, switched by three relay modules.
//!
//! Wiring (see readme.md in this folder):
//! - GPIO25 -> red relay IN, GPIO26 -> yellow relay IN, GPIO27 -> green relay IN (HIGH = lamp on)
//! - GPIO19 <- mode button to GND, GPIO18 <- action button to GND (internal pull-ups)

use std::thread;
use std::time::{Duration, Instant};

use esp_idf_svc::hal::{
    gpio::{Input, InputPin, PinDriver, Pull},
    peripherals::Peripherals,
};
use esp_idf_svc::sys::EspError;
use stoplight_logic::modes::{Command, Controller, Lamps, Settings};
use stoplight_logic::{ButtonEvent, Debouncer};

const FRAME_INTERVAL: Duration = Duration::from_millis(10);
/// Readings a button must hold steady before a press counts (3 x 10ms = 30ms).
const DEBOUNCE_FRAMES: u8 = 3;

/// Active-low push button with a pull-up, debounced in software.
struct Button<'d> {
    pin: PinDriver<'d, Input>,
    debouncer: Debouncer,
    /// Set once the button has been seen released, so a button held (or shorted) since
    /// startup doesn't count as a press.
    ready: bool,
}

impl<'d> Button<'d> {
    fn new(pin: impl InputPin + 'd) -> Result<Self, EspError> {
        Ok(Self {
            pin: PinDriver::input(pin, Pull::Up)?,
            debouncer: Debouncer::new(DEBOUNCE_FRAMES),
            ready: false,
        })
    }

    /// Reads the pin once; returns `true` on a debounced press.
    fn pressed(&mut self) -> bool {
        let down = self.pin.is_low();
        self.ready |= !down;
        self.debouncer.update(down) == Some(ButtonEvent::Pressed) && self.ready
    }
}

fn main() -> anyhow::Result<()> {
    // It is necessary to call this function once. Otherwise some patches to the runtime
    // implemented by esp-idf-sys might not link properly. See https://github.com/esp-rs/esp-idf-template/issues/71
    esp_idf_svc::sys::link_patches();

    // Bind the log crate to the ESP Logging facilities
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    let mut red = PinDriver::output(pins.gpio25)?;
    let mut yellow = PinDriver::output(pins.gpio26)?;
    let mut green = PinDriver::output(pins.gpio27)?;
    red.set_low()?;
    yellow.set_low()?;
    green.set_low()?;

    let mut mode_button = Button::new(pins.gpio19)?;
    let mut action_button = Button::new(pins.gpio18)?;

    // Seeds the game's random green and red times
    let seed = unsafe { esp_idf_svc::sys::esp_random() };
    let mut controller = Controller::new(Settings::default(), seed);
    let mut mode = controller.mode();
    let mut lamps = Lamps::OFF;
    let boot = Instant::now();
    log::info!("Stoplight controller ready, mode: {mode}");

    loop {
        let now = boot.elapsed();

        if mode_button.pressed() {
            controller.handle(Command::NextMode, now);
        }
        if action_button.pressed() {
            log::info!("Action");
            controller.handle(Command::Action, now);
        }
        if controller.mode() != mode {
            mode = controller.mode();
            log::info!("Mode: {mode}");
        }

        let next = controller.tick(now);
        if next != lamps {
            lamps = next;
            log::info!("Lamps: {lamps}");
        }
        red.set_level(lamps.red.into())?;
        yellow.set_level(lamps.yellow.into())?;
        green.set_level(lamps.green.into())?;

        // Sleeping yields to the scheduler so the watchdog won't trigger
        thread::sleep(FRAME_INTERVAL);
    }
}
