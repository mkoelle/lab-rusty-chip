//! Drives a WS2812B LED strip from one GPIO pin with the ESP32's RMT peripheral.
//!
//! The RMT hardware times every bit, so Wi-Fi interrupts can't stretch the pulses.
//! At 10 MHz one tick is 0.1 µs:
//!
//! | Bit | High | Low |
//! |---|---|---|
//! | 0 | 0.3 µs | 0.9 µs |
//! | 1 | 0.9 µs | 0.3 µs |
//!
//! Bytes go out green, red, blue, most significant bit first. The strip latches the colors
//! once the line has stayed low for 50 µs, which the gap between frames gives it.

use esp_idf_svc::hal::{
    gpio::OutputPin,
    rmt::{
        config::{MemoryAccess, TransmitConfig, TxChannelConfig},
        encoder::{BytesEncoder, BytesEncoderConfig},
        PinState, Pulse, PulseTicks, Symbol, TxChannelDriver,
    },
    units::FromValueType,
};
use esp_idf_svc::sys::EspError;
use stoplight_lamp_logic::pixels::Rgb;

pub struct Strip<'d> {
    channel: TxChannelDriver<'d>,
    encoder: BytesEncoder,
    bytes: Vec<u8>,
}

impl<'d> Strip<'d> {
    pub fn new(pin: impl OutputPin + 'd) -> Result<Self, EspError> {
        let channel = TxChannelDriver::new(
            pin,
            &TxChannelConfig {
                resolution: 10.MHz().into(),
                // Two of the ESP32's 64-symbol blocks: fewer refills while Wi-Fi is busy
                memory_access: MemoryAccess::Indirect {
                    memory_block_symbols: 128,
                },
                ..Default::default()
            },
        )?;
        let pulse = |state, ticks| Ok::<_, EspError>(Pulse::new(state, PulseTicks::new(ticks)?));
        let encoder = BytesEncoder::with_config(&BytesEncoderConfig {
            bit0: Symbol::new(pulse(PinState::High, 3)?, pulse(PinState::Low, 9)?),
            bit1: Symbol::new(pulse(PinState::High, 9)?, pulse(PinState::Low, 3)?),
            msb_first: true,
            ..Default::default()
        })?;
        Ok(Self {
            channel,
            encoder,
            bytes: Vec::new(),
        })
    }

    /// Sends one color per pixel, in strip order, and waits until it has gone out.
    pub fn write(&mut self, frame: &[Rgb]) -> Result<(), EspError> {
        self.bytes.clear();
        for p in frame {
            self.bytes.extend_from_slice(&[p.g, p.r, p.b]);
        }
        self.channel
            .send_and_wait(&mut self.encoder, &self.bytes, &TransmitConfig::default())
    }
}
