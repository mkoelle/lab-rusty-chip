//! Controller for a mains-powered stoplight with LED lamps, switched by three relay modules.
//! Takes commands from its own two buttons and from the `stoplight_remote` over ESP-NOW, and
//! tells the remote it runs only the signal modes, so the remote's menu lists only those.
//!
//! Wiring (see readme.md in this folder):
//! - GPIO25 -> red relay IN, GPIO26 -> yellow relay IN, GPIO27 -> green relay IN (HIGH = lamp on)
//! - GPIO19 <- mode button to GND, GPIO18 <- action button to GND (internal pull-ups)

mod radio;

use std::thread;
use std::time::{Duration, Instant};

use esp_idf_svc::hal::{
    gpio::{Input, InputPin, PinDriver, Pull},
    peripherals::Peripherals,
};
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys::EspError;
use radio::Radio;
use stoplight_link::{Inbox, Info, Message, ModeSet, Name, Status};
use stoplight_logic::modes::{Command, Controller, Lamps, Settings};
use stoplight_logic::{ButtonEvent, Debouncer};

const FRAME_INTERVAL: Duration = Duration::from_millis(10);
/// Readings a button must hold steady before a press counts (3 x 10ms = 30ms).
const DEBOUNCE_FRAMES: u8 = 3;
/// How often the remote gets a status when nothing changes.
const STATUS_INTERVAL: Duration = Duration::from_millis(500);
/// What the remote calls this light, and what it can do: the signal modes, at full brightness.
const INFO: Info = Info {
    name: Name::new("Stoplight"),
    modes: ModeSet::SIGNAL,
    dimmable: false,
};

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

    let radio = Radio::new(peripherals.modem, EspDefaultNvsPartition::take()?)?;
    let mut inbox = Inbox::new(radio.id());
    let mut last_sent = Instant::now();

    // Seeds the game's random green and red times
    let seed = unsafe { esp_idf_svc::sys::esp_random() };
    let mut controller = Controller::new(Settings::default(), seed);
    let mut mode = controller.mode();
    let mut lamps = Lamps::OFF;
    let mut last_status = None;
    let boot = Instant::now();
    log::info!("Stoplight controller ready, mode: {mode}");
    log::info!("Light ID: {:08X}", inbox.id());

    loop {
        let now = boot.elapsed();

        if mode_button.pressed() {
            controller.handle(Command::NextMode, now);
        }
        if action_button.pressed() {
            log::info!("Action");
            controller.handle(Command::Action, now);
        }

        let mut send_status = last_sent.elapsed() >= STATUS_INTERVAL;
        while let Some(message) = radio.receive() {
            let Message::Command(command) = message else {
                continue;
            };
            // The remote repeats a command until it is acknowledged, and may be talking to
            // another light. Apply only this light's commands, each once.
            let received = inbox.receive(command);
            if let Some(request) = received.request {
                log::info!("Remote: {request:?}");
                controller.handle(request, now);
            }
            send_status |= received.answer;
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

        let status = Status {
            from: inbox.id(),
            info: INFO,
            ack: inbox.ack(),
            mode,
            lamps,
            color: lamps.color(),
            running: controller.running(),
            remaining_secs: controller
                .remaining(now)
                .map_or(0, |r| r.as_secs().min(u64::from(u16::MAX)) as u16),
        };
        if send_status || last_status != Some(status) {
            radio.send(Message::Status(status));
            last_status = Some(status);
            last_sent = Instant::now();
        }

        // Sleeping yields to the scheduler so the watchdog won't trigger
        thread::sleep(FRAME_INTERVAL);
    }
}
