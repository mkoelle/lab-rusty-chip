//! Ultrasonic atomizer controller. Takes commands from its own button and from `atomizer_remote`.
//!
//! Wiring (see readme.md in this folder):
//! - GPIO26 -> relay module or MOSFET gate, switches the atomizer board's power
//! - GPIO27 -> 2N7000 gate, "presses" the board's trigger button
//! - GPIO19 <- mode button to GND (internal pull-up)

mod radio;

use std::thread;
use std::time::{Duration, Instant};

use atomizer_link::{Message, Status};
use atomizer_logic::{Controller, Mode, RunTimer, Timing};
use debounce::{ButtonEvent, Debouncer};
use esp_idf_svc::{
    hal::{
        gpio::{PinDriver, Pull},
        peripherals::Peripherals,
    },
    nvs::{EspDefaultNvsPartition, EspNvs},
};
use radio::Radio;

const FRAME_INTERVAL: Duration = Duration::from_millis(10);

/// Trigger timing in 10ms frames. Tune against your board if presses get missed.
const TIMING: Timing = Timing {
    press_frames: 15,  // 150ms press
    gap_frames: 40,    // 400ms between presses
    settle_frames: 50, // 500ms for the board to boot after power-on
};

/// Each run ends after this long, even if the remote is gone.
const MAX_ON_TIME: Duration = Duration::from_secs(30 * 60);
/// The total on time is stored this often while the mist is on, because unplugging is the usual way to
/// turn it off. Flash wear is no concern: the storage spreads its writes.
const SAVE_INTERVAL_SECS: u32 = 5;
/// Storage key for the total on time.
const ON_SECS_KEY: &str = "on_secs";
/// How often the remote gets an update when nothing changes.
const STATUS_INTERVAL: Duration = Duration::from_millis(500);

const BUTTON_DEBOUNCE_FRAMES: u8 = 3;

fn main() -> anyhow::Result<()> {
    // It is necessary to call this function once. Otherwise some patches to the runtime
    // implemented by esp-idf-sys might not link properly. See https://github.com/esp-rs/esp-idf-template/issues/71
    esp_idf_svc::sys::link_patches();

    // Bind the log crate to the ESP Logging facilities
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    let mut power = PinDriver::output(pins.gpio26)?;
    let mut trigger = PinDriver::output(pins.gpio27)?;
    power.set_low()?;
    trigger.set_low()?;

    let mode_pin = PinDriver::input(pins.gpio19, Pull::Up)?;

    let mut mode_button = Debouncer::new(BUTTON_DEBOUNCE_FRAMES);
    let mut button_ready = false;

    let nvs = EspDefaultNvsPartition::take()?;
    let storage = EspNvs::new(nvs.clone(), "atomizer", true)?;
    let mut saved_secs = storage.get_u32(ON_SECS_KEY)?.unwrap_or(0);

    let radio = Radio::new(peripherals.modem, nvs)?;
    let mut last_command = 0;
    let mut last_sent = Instant::now();

    let boot = Instant::now();
    let mut run_timer = RunTimer::new(MAX_ON_TIME, Duration::from_secs(saved_secs.into()));
    let mut controller = Controller::new(TIMING);
    let mut last_status = controller.status();
    log::info!("Atomizer ready: {last_status:?}, total on time {saved_secs} s");

    loop {
        // Held since startup means a wiring fault, not a press, so wait for a release first
        button_ready |= mode_pin.is_high();
        if mode_button.update(mode_pin.is_low()) == Some(ButtonEvent::Pressed) && button_ready {
            controller.button_pressed();
        }

        let mut send_status = last_sent.elapsed() >= STATUS_INTERVAL;
        while let Some(message) = radio.receive() {
            let Message::Command(command) = message else {
                continue;
            };
            // The remote repeats a command until it is acknowledged. Apply it once.
            if command.seq != last_command {
                last_command = command.seq;
                controller.request(if command.on { Mode::On } else { Mode::Off });
                if command.reset {
                    log::info!("Total on time reset");
                    run_timer.total = Duration::ZERO;
                }
            }
            send_status = true;
        }

        run_timer.update(&mut controller, boot.elapsed());
        if run_timer.run >= MAX_ON_TIME {
            log::info!("Auto-off: on time limit reached");
        }

        let outputs = controller.tick();
        power.set_level(outputs.power.into())?;
        trigger.set_level(outputs.trigger.into())?;

        let status = controller.status();
        if status != last_status {
            if status.target != last_status.target {
                log::info!("Target: {}", status.target);
            }
            if status.board != last_status.board {
                log::info!("Board: {}", status.board);
            }
            last_status = status;
            send_status = true;
        }

        let on_secs = run_timer.total.as_secs() as u32;
        let save_due = status.board == Mode::Off || on_secs >= saved_secs + SAVE_INTERVAL_SECS;
        if on_secs != saved_secs && save_due {
            // Keep going on a storage error, so the mist can still be turned off
            if let Err(e) = storage.set_u32(ON_SECS_KEY, on_secs) {
                log::warn!("Saving the on time failed: {e}");
            }
            saved_secs = on_secs;
        }

        if send_status {
            radio.send(Message::Status(Status {
                ack: last_command,
                mode: status.target,
                on_secs,
            }));
            last_sent = Instant::now();
        }

        // Sleeping yields to the scheduler so the watchdog won't trigger
        thread::sleep(FRAME_INTERVAL);
    }
}
