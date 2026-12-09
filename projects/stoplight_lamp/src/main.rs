//! A 3D-printed RGB stoplight lamp: a second stoplight beside the mains-powered one.
//! WS2812B pixels behind three grey printed lenses, one button, powered by a 5 V wall adapter.
//!
//! It runs every mode of the mains stoplight, plus modes only RGB pixels can show: one color,
//! a rainbow, party colors, and copying another stoplight. With an INMP441 microphone fitted it
//! adds Music party, which moves its colors on the beat and pulses with the music. It tells the
//! `stoplight_remote` all of that, and the remote lists those modes, plus Brightness, while it
//! talks to this lamp.
//!
//! - Starts in [`START_MODE`]: copying the mains stoplight, if one is in range.
//! - Button: short press, next mode. Long press, the mode's action (start, call red, next color).
//!
//! Wiring (see readme.md in this folder):
//! - GPIO16 -> 330 Ω -> strip DIN. Strip 5 V and GND from the wall adapter, 1000 µF across them
//! - GPIO19 <- button to GND (internal pull-up)
//! - INMP441 (optional): SCK GPIO32, WS GPIO25, SD GPIO33, L/R to GND, VDD 3.3 V
//! - ESP32 5 V (VIN) and GND from the wall adapter. Don't plug in USB at the same time

mod mic;
mod radio;
mod strip;

use std::thread;
use std::time::{Duration, Instant};

use esp_idf_svc::hal::{
    gpio::{Input, InputPin, PinDriver, Pull},
    peripherals::Peripherals,
};
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys::EspError;
use mic::Mic;
use radio::Radio;
use stoplight_lamp_logic::button::{HoldButton, Press};
use stoplight_lamp_logic::follow::{Follower, LEADER_TIMEOUT};
use stoplight_lamp_logic::music::Meter;
use stoplight_lamp_logic::pixels::{self, Layout, Palette, Power, Rgb};
use stoplight_lamp_logic::show::{self, Copied, Lamp};
use stoplight_link::{Inbox, Info, Message, Mode, Name, Status};
use stoplight_logic::modes::{Command, Settings};
use stoplight_logic::Debouncer;
use strip::Strip;

/// The mode at power-on. Copying the mains stoplight suits a lamp in another room; a lamp used
/// on its own might start in `Mode::Traffic` or `Mode::Color` instead.
const START_MODE: Mode = Mode::Mirror;
/// What the remote calls this lamp. Give each lamp its own name, up to 12 letters, so the
/// remote's light list tells them apart.
const NAME: Name = Name::new("Lamp");
/// The microphone's data pin, for its pull-down.
const MIC_SD_GPIO: i32 = 33;

const LAYOUT: Layout = Layout::PRINTED;
const PIXELS: usize = LAYOUT.pixels();
const PALETTE: Palette = Palette::SIGNAL;
const POWER: Power = pixels::LAMP_POWER;

const FRAME_INTERVAL: Duration = Duration::from_millis(10);
/// Readings a button must hold steady before a press counts (3 x 10ms = 30ms).
const DEBOUNCE_FRAMES: u8 = 3;
const LONG_PRESS: Duration = Duration::from_millis(600);
/// How often the lamp sends its status when nothing changes, like the controller.
const STATUS_INTERVAL: Duration = Duration::from_millis(500);
/// Rewrite the strip this often even when nothing changed, in case a pixel lost its color.
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);

/// Active-low push button with a pull-up, debounced, with short and long presses.
struct Button<'d> {
    pin: PinDriver<'d, Input>,
    debouncer: Debouncer,
    presses: HoldButton,
    /// Set once the button has been seen released, so a button held (or shorted) since
    /// startup doesn't count as a press.
    ready: bool,
}

impl<'d> Button<'d> {
    fn new(pin: impl InputPin + 'd) -> Result<Self, EspError> {
        Ok(Self {
            pin: PinDriver::input(pin, Pull::Up)?,
            debouncer: Debouncer::new(DEBOUNCE_FRAMES),
            presses: HoldButton::new(LONG_PRESS),
            ready: false,
        })
    }

    /// Reads the pin once. Call every frame, so a long press fires while the button is held.
    fn poll(&mut self, now: Duration) -> Option<Press> {
        let down = self.pin.is_low();
        let event = self.debouncer.update(down);
        if !self.ready {
            // A press held since startup never reaches `presses`, so its release is ignored
            self.ready = !down;
            return None;
        }
        self.presses.update(event, now)
    }
}

/// What a lamp copying `status` keeps of it.
fn copied(status: &Status) -> Copied {
    Copied {
        signal: show::is_signal(status.mode),
        lamps: status.lamps,
        color: status.color,
    }
}

/// `status` with its color left out when the color moves by itself, so the lamp doesn't send a
/// status every frame of a rainbow. The regular status still carries the color.
fn steady(status: Status) -> Status {
    match status.mode {
        Mode::Rainbow | Mode::Party | Mode::Music => Status {
            color: Rgb::OFF,
            ..status
        },
        _ => status,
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

    let mut strip = Strip::new(pins.gpio16)?;
    let mut frame = [Rgb::OFF; PIXELS];
    strip.write(&frame)?;

    let mut button = Button::new(pins.gpio19)?;
    // Without the microphone the lamp still runs, just without Music party
    let mut mic = Mic::new(
        peripherals.i2s0,
        pins.gpio32,
        pins.gpio25,
        pins.gpio33,
        MIC_SD_GPIO,
    )
    .inspect_err(|e| log::warn!("Microphone not started: {e}"))
    .ok();
    let mut meter = Meter::new();
    let radio = Radio::new(peripherals.modem, EspDefaultNvsPartition::take()?)?;
    let mut inbox = Inbox::new(radio.id());

    // Seeds the game's random green and red times, and the party colors
    let seed = unsafe { esp_idf_svc::sys::esp_random() };
    let mut lamp = Lamp::new(START_MODE, Settings::default(), seed);
    let mut follower = Follower::new(LEADER_TIMEOUT);
    let mut mode = lamp.mode();
    let mut leader = None;
    let mut last_status: Option<Status> = None;
    let mut last_sent = Instant::now();
    let mut last_frame = None;
    let mut last_write = Instant::now();
    let mut dimmed = false;
    let mut music = false;
    let boot = Instant::now();
    log::info!(
        "Stoplight lamp ready, mode: {mode}, {PIXELS} pixels, light ID: {:08X}",
        inbox.id()
    );

    loop {
        let now = boot.elapsed();

        match button.poll(now) {
            Some(Press::Short) => lamp.handle(Command::NextMode, now),
            Some(Press::Long) => {
                log::info!("Button: action");
                lamp.handle(Command::Action, now);
            }
            None => {}
        }

        if let Some(mic) = mic.as_mut() {
            mic.read(|sample| {
                if let Some(sound) = meter.push(sample) {
                    lamp.hear(sound, now);
                }
            })?;
        }
        if lamp.modes().contains(Mode::Music) != music {
            music = !music;
            log::info!("Microphone heard: Music party available");
        }

        let mut send_status = last_sent.elapsed() >= STATUS_INTERVAL;
        while let Some(message) = radio.receive() {
            match message {
                Message::Command(command) => {
                    // The remote repeats a command until it is acknowledged, and may be talking
                    // to another light. Apply only this lamp's commands, each once.
                    let received = inbox.receive(command);
                    if let Some(request) = received.request {
                        log::info!("Remote: {request:?}");
                        lamp.handle(request, now);
                    }
                    send_status |= received.answer;
                }
                // Lights that copy are left out, so two lamps never copy each other
                Message::Status(status) if status.mode != Mode::Mirror => {
                    follower.heard(status.from, copied(&status), now);
                }
                Message::Status(_) => {}
            }
        }

        if lamp.mode() != mode {
            mode = lamp.mode();
            log::info!("Mode: {mode}");
        }
        if mode == Mode::Mirror && follower.leader(now) != leader {
            leader = follower.leader(now);
            match leader {
                Some(id) => log::info!("Copying light {id:08X}"),
                None => log::info!("Nothing to copy: lamp dark"),
            }
        }

        let shown = lamp.tick(now, &PALETTE, follower.shown(now));
        let status = Status {
            from: inbox.id(),
            info: Info {
                name: NAME,
                modes: lamp.modes(),
                dimmable: true,
            },
            ack: inbox.ack(),
            mode,
            lamps: shown.lamps,
            color: shown.color,
            running: lamp.running(),
            remaining_secs: lamp
                .remaining(now)
                .map_or(0, |r| r.as_secs().min(u64::from(u16::MAX)) as u16),
        };
        if send_status || last_status.map(steady) != Some(steady(status)) {
            radio.send(Message::Status(status));
            last_status = Some(status);
            last_sent = Instant::now();
        }

        pixels::fill(&mut frame, &LAYOUT, &shown.lenses, lamp.brightness());
        let level = pixels::limit(&mut frame, &POWER);
        if (level < 255) != dimmed {
            dimmed = level < 255;
            if dimmed {
                log::info!("Dimmed to {level}/255 to stay within the power budget");
            }
        }
        if last_frame != Some(frame) || last_write.elapsed() >= REFRESH_INTERVAL {
            strip.write(&frame)?;
            last_frame = Some(frame);
            last_write = Instant::now();
        }

        // Sleeping yields to the scheduler so the watchdog won't trigger
        thread::sleep(FRAME_INTERVAL);
    }
}
