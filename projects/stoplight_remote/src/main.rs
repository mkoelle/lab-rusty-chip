//! Handheld remote for the stoplights, the `stoplight_controller` and any `stoplight_lamp`:
//! a round display inside a touch ring, three backlit buttons and a trigger. It talks to one
//! light at a time, and its menu lists only what that light can do. See readme.md in this folder.
//!
//! Board: AITRIP ESP32 Lite (a LOLIN32 Lite clone with a LiPo charger).
//! - GC9A01 display: SCK GPIO18, MOSI GPIO23, CS GPIO5, DC GPIO16, RST GPIO4. GPIO17 powers it,
//!   through an IRF3708 in its ground lead (or straight to BLK on modules that have that pin)
//! - Touch ring wiper: GPIO34. Battery: GPIO35 and USB 5 V: GPIO36, each through a 100k/100k divider
//! - Buttons to 3.3 V (internal pull-downs): red GPIO32, yellow GPIO33, green GPIO25, trigger GPIO26
//! - Button backlights: red GPIO13, yellow GPIO14, green GPIO15
//! - Vibration motor: GPIO27, through a 2N2222

#[path = "../../stoplight_controller/src/radio.rs"]
mod radio;
mod screen;

use std::thread;
use std::time::{Duration, Instant};

use anyhow::anyhow;
use debounce::{ButtonEvent, Debouncer};
use esp_idf_svc::{
    hal::{
        adc::{
            attenuation::DB_12,
            oneshot::{
                config::{AdcChannelConfig, Calibration},
                AdcChannelDriver, AdcDriver,
            },
        },
        delay::{Ets, FreeRtos},
        gpio::{AnyIOPin, Input, InputPin, Output, PinDriver, Pull},
        ledc::{config::TimerConfig, LedcDriver, LedcTimerDriver},
        peripherals::Peripherals,
        spi::{
            config::{Config as SpiConfig, DriverConfig},
            SpiDeviceDriver,
        },
        units::FromValueType,
    },
    nvs::{EspDefaultNvsPartition, EspNvs},
    sys::{self, EspError},
};
use mipidsi::{interface::SpiInterface, models::GC9A01, options::ColorInversion, Builder};
use radio::Radio;
use screen::{Battery, View};
use stoplight_link::{Lamps, Link, Message};
use stoplight_remote_logic::{
    battery::{Gauge, Reading},
    lights::Lights,
    ring::{Ring, RingConfig},
    ui::{self, Button as Which, Haptic, Input as UiInput, Screen, Ui},
};

const FRAME_INTERVAL: Duration = Duration::from_millis(10);
const DEBOUNCE_FRAMES: u8 = 3;
/// A held button starts repeating after this long, then repeats this often.
const REPEAT_DELAY: Duration = Duration::from_millis(500);
const REPEAT_EVERY: Duration = Duration::from_millis(200);
/// Battery and USB readings, averaged over several samples, this often.
const BATTERY_EVERY: Duration = Duration::from_millis(500);
/// Sleep after this long without input, unless plugged in.
const SLEEP_AFTER: Duration = Duration::from_secs(60);
/// Plugged in and untouched this long shows the charging screen.
const CHARGING_SCREEN_AFTER: Duration = Duration::from_secs(10);
/// How long "Charge me" shows before the remote sleeps on a flat battery.
const LOW_BATTERY_WARNING: Duration = Duration::from_secs(3);
/// USB 5 V reads about 5000 mV after the divider is undone.
const USB_PRESENT_MV: u16 = 4_000;
/// Backlight brightness in percent: a glow to find the buttons, full when that lamp is lit.
const GLOW: u32 = 6;
const BRIGHT: u32 = 100;

/// GPIOs of the buttons that wake the remote from deep sleep.
const WAKE_BUTTONS: [i32; 4] = [32, 33, 25, 26];
const USB_SENSE_GPIO: i32 = 36;
/// Where the chosen light's ID is kept, so it survives deep sleep.
const NVS_NAMESPACE: &str = "remote";
const CHOSEN_KEY: &str = "light";

/// A button wired to 3.3 V, with the internal pull-down, that repeats while held.
struct Button<'d> {
    which: Which,
    pin: PinDriver<'d, Input>,
    debouncer: Debouncer,
    /// Set once the button has been seen released, so a button held since startup
    /// (the one that woke the remote) doesn't also count as a press.
    ready: bool,
    next_repeat: Option<Duration>,
}

impl<'d> Button<'d> {
    fn new(which: Which, pin: impl InputPin + 'd) -> Result<Self, EspError> {
        Ok(Self {
            which,
            pin: PinDriver::input(pin, Pull::Down)?,
            debouncer: Debouncer::new(DEBOUNCE_FRAMES),
            ready: false,
            next_repeat: None,
        })
    }

    fn held(&self) -> bool {
        self.next_repeat.is_some()
    }

    fn poll(&mut self, now: Duration) -> Option<UiInput> {
        let down = self.pin.is_high();
        self.ready |= !down;
        match self.debouncer.update(down) {
            Some(ButtonEvent::Pressed) if self.ready => {
                self.next_repeat = Some(now + REPEAT_DELAY);
                return Some(UiInput::Press(self.which));
            }
            Some(ButtonEvent::Released) => self.next_repeat = None,
            _ => {}
        }
        let due = self.next_repeat.filter(|&at| now >= at)?;
        self.next_repeat = Some(due + REPEAT_EVERY);
        Some(UiInput::Repeat(self.which))
    }
}

/// The vibration motor, pulsed without blocking the main loop.
struct Motor<'d> {
    pin: PinDriver<'d, Output>,
    off_at: Option<Duration>,
}

impl Motor<'_> {
    fn pulse(&mut self, haptic: Haptic, now: Duration) -> Result<(), EspError> {
        let length = match haptic {
            Haptic::Tick => 15,
            Haptic::Confirm => 40,
            Haptic::Alert => 250,
        };
        self.pin.set_high()?;
        self.off_at = Some(now + Duration::from_millis(length));
        Ok(())
    }

    fn update(&mut self, now: Duration) -> Result<(), EspError> {
        if self.off_at.is_some_and(|at| now >= at) {
            self.off_at = None;
            self.pin.set_low()?;
        }
        Ok(())
    }
}

fn set_brightness(led: &mut LedcDriver<'_>, percent: u32) -> Result<(), EspError> {
    led.set_duty(led.get_max_duty() * percent / 100)
}

/// Turns the screen off and sleeps until a button or USB wakes the remote.
/// With `buttons` false only plugging in wakes it, for a flat battery.
fn deep_sleep(display_power: &mut PinDriver<'_, Output>, buttons: bool) -> ! {
    let _ = display_power.set_low();
    log::info!("Sleeping");
    let mut mask = 1_u64 << USB_SENSE_GPIO;
    // SAFETY: plain FFI calls on RTC-capable pins, just before sleeping
    unsafe {
        if buttons {
            for gpio in WAKE_BUTTONS {
                sys::rtc_gpio_pullup_dis(gpio);
                sys::rtc_gpio_pulldown_en(gpio);
                mask |= 1 << gpio;
            }
        }
        // Keeps the pull-downs working while asleep
        sys::esp_sleep_pd_config(
            sys::esp_sleep_pd_domain_t_ESP_PD_DOMAIN_RTC_PERIPH,
            sys::esp_sleep_pd_option_t_ESP_PD_OPTION_ON,
        );
        // The classic ESP32 can wake when any of several pins goes high, but not low,
        // which is why the buttons go to 3.3 V
        sys::esp_sleep_enable_ext1_wakeup(
            mask,
            sys::esp_sleep_ext1_wakeup_mode_t_ESP_EXT1_WAKEUP_ANY_HIGH,
        );
        sys::esp_deep_sleep_start()
    }
}

fn main() -> anyhow::Result<()> {
    // It is necessary to call this function once. Otherwise some patches to the runtime
    // implemented by esp-idf-sys might not link properly. See https://github.com/esp-rs/esp-idf-template/issues/71
    sys::link_patches();

    // Bind the log crate to the ESP Logging facilities
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    // Display. 7-pin GC9A01 modules have no backlight pin, so GPIO17 switches the whole module
    // through a MOSFET in its ground lead. Power it before talking to it, and it goes dark in sleep.
    let mut display_power = PinDriver::output(pins.gpio17)?;
    display_power.set_high()?;
    FreeRtos::delay_ms(20);
    let spi = SpiDeviceDriver::new_single(
        peripherals.spi2,
        pins.gpio18,
        pins.gpio23,
        None::<AnyIOPin>,
        Some(pins.gpio5),
        &DriverConfig::new(),
        &SpiConfig::new().baudrate(40.MHz().into()),
    )?;
    let dc = PinDriver::output(pins.gpio16)?;
    let reset = PinDriver::output(pins.gpio4)?;
    let mut buffer = [0_u8; 512];
    let mut display = Builder::new(GC9A01, SpiInterface::new(spi, dc, &mut buffer))
        .display_size(240, 240)
        .invert_colors(ColorInversion::Inverted)
        .reset_pin(reset)
        .init(&mut Ets)
        .map_err(|e| anyhow!("Display init error: {e:?}"))?;

    // Analog inputs, calibrated, up to about 3.1 V
    let adc = AdcDriver::new(peripherals.adc1)?;
    let config = AdcChannelConfig {
        attenuation: DB_12,
        calibration: Calibration::Line,
        ..Default::default()
    };
    let mut ring_pin = AdcChannelDriver::new(&adc, pins.gpio34, &config)?;
    let mut battery_pin = AdcChannelDriver::new(&adc, pins.gpio35, &config)?;
    let mut usb_pin = AdcChannelDriver::new(&adc, pins.gpio36, &config)?;

    let mut buttons = [
        Button::new(Which::Red, pins.gpio32)?,
        Button::new(Which::Yellow, pins.gpio33)?,
        Button::new(Which::Green, pins.gpio25)?,
        Button::new(Which::Trigger, pins.gpio26)?,
    ];

    let timer = LedcTimerDriver::new(
        peripherals.ledc.timer0,
        &TimerConfig::default().frequency(5.kHz().into()),
    )?;
    let mut backlights = [
        LedcDriver::new(peripherals.ledc.channel0, &timer, pins.gpio13)?,
        LedcDriver::new(peripherals.ledc.channel1, &timer, pins.gpio14)?,
        LedcDriver::new(peripherals.ledc.channel2, &timer, pins.gpio15)?,
    ];

    let mut motor = Motor {
        pin: PinDriver::output(pins.gpio27)?,
        off_at: None,
    };

    let partition = EspDefaultNvsPartition::take()?;
    let nvs = EspNvs::new(partition.clone(), NVS_NAMESPACE, true)?;
    let radio = Radio::new(peripherals.modem, partition)?;
    // SAFETY: plain FFI call. Random because a light ignores a sequence number it just saw.
    let mut link = Link::new(unsafe { sys::esp_random() });
    let mut lights = Lights::new(nvs.get_u32(CHOSEN_KEY)?);
    let mut ring = Ring::new(RingConfig::default());
    let mut gauge = Gauge::new();
    let mut ui = Ui::new();

    let boot = Instant::now();
    let mut battery: Option<Reading> = None;
    let mut next_battery = Duration::ZERO;
    let mut low_since: Option<Duration> = None;
    let mut shown: Option<View> = None;
    log::info!("Remote ready");

    loop {
        let now = boot.elapsed();

        let mut acked = false;
        while let Some(message) = radio.receive() {
            if let Message::Status(status) = message {
                acked |= link.status_received(&status, now);
                lights.heard(status, now);
            }
        }
        // The light the remote talks to, and every light it can hear
        let target = lights.target(now);
        let in_range = lights.available(now);

        let mut inputs = Vec::new();
        if let Some(event) = ring.update(ring_pin.read()?, now) {
            inputs.push(UiInput::Ring(event));
        }
        for button in &mut buttons {
            inputs.extend(button.poll(now));
        }
        for input in inputs {
            let out = ui.input(input, target.as_ref(), &in_range, now);
            if let (Some(request), Some(target)) = (out.request, target) {
                log::info!("Request: {request:?} to {}", target.info.name);
                link.send(target.from, request, now);
            }
            if let Some(id) = out.choose {
                lights.choose(id);
                log::info!("Chose light {id:08X}");
                if let Err(e) = nvs.set_u32(CHOSEN_KEY, id) {
                    log::warn!("Couldn't save the chosen light: {e}");
                }
            }
            if let Some(haptic) = out.haptic {
                motor.pulse(haptic, now)?;
            }
        }
        if let Some(haptic) = ui.update(target.as_ref(), acked, now) {
            motor.pulse(haptic, now)?;
        }
        if let Some(command) = link.poll(now) {
            radio.send(Message::Command(command));
        }

        if now >= next_battery {
            next_battery = now + BATTERY_EVERY;
            let mut sum = 0_u32;
            for _ in 0..16 {
                sum += u32::from(battery_pin.read()?);
            }
            // Both dividers halve their voltage
            let battery_mv = (sum / 16 * 2) as u16;
            let usb = usb_pin.read()? * 2 >= USB_PRESENT_MV;
            battery = Some(gauge.update(battery_mv, usb, now));
        }
        let reading = battery.unwrap_or(Reading {
            percent: 0,
            charging: false,
            full: false,
            low: false,
        });

        let view = if reading.low {
            View::LowBattery
        } else if reading.charging && ui.idle_for(now) >= CHARGING_SCREEN_AFTER {
            View::Charging {
                percent: reading.percent,
                full: reading.full,
            }
        } else {
            match ui.screen() {
                Screen::Menu(index) => View::Menu {
                    entries: ui.entries().to_vec(),
                    index,
                },
                Screen::Lights(index) => View::Lights {
                    names: ui.choices().iter().map(|(_, n)| n.to_string()).collect(),
                    index,
                },
                Screen::Home => {
                    let (title, detail) = ui::home_text(target.as_ref(), link.delivery(now));
                    View::Home {
                        title,
                        detail,
                        color: target.map(|s| s.color),
                        name: target.map_or_else(String::new, |s| s.info.name.to_string()),
                        battery: Battery {
                            percent: reading.percent,
                            charging: reading.charging,
                        },
                    }
                }
            }
        };
        if shown.as_ref() != Some(&view) {
            screen::draw(&mut display, &view).map_err(|e| anyhow!("Display error: {e:?}"))?;
            shown = Some(view);
        }

        // Each backlight glows, and lights up fully while its lamp is lit or its button is held
        let lamps = target.map_or(Lamps::OFF, |s| s.lamps);
        for ((led, lit), button) in backlights
            .iter_mut()
            .zip([lamps.red, lamps.yellow, lamps.green])
            .zip(&buttons)
        {
            set_brightness(led, if lit || button.held() { BRIGHT } else { GLOW })?;
        }
        motor.update(now)?;

        if reading.low {
            let since = *low_since.get_or_insert(now);
            if now.saturating_sub(since) >= LOW_BATTERY_WARNING {
                deep_sleep(&mut display_power, false);
            }
        } else {
            low_since = None;
            if !reading.charging && ui.idle_for(now) >= SLEEP_AFTER && !ring.touching() {
                deep_sleep(&mut display_power, true);
            }
        }

        // Sleeping yields to the scheduler so the watchdog won't trigger
        thread::sleep(FRAME_INTERVAL);
    }
}
