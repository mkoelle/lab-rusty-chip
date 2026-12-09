//! The INMP441 I2S microphone, read without blocking the main loop.
//!
//! The ESP32 drives the clocks (SCK and WS) and reads the microphone's data (SD) into DMA
//! buffers. Each frame, [`Mic::read`] hands over whatever has arrived.
//!
//! The INMP441 sends 24-bit samples, left-aligned in 32-bit slots, in the left slot when its
//! L/R pin is tied to GND. Both slots are read and added: the unused one reads zero, through the
//! pull-down on SD, so it doesn't matter which slot the microphone uses. Without a microphone
//! fitted, everything reads zero, and the lamp never offers Music party.

use esp_idf_svc::hal::{
    gpio::{AnyIOPin, InputPin, OutputPin},
    i2s::{
        config::{DataBitWidth, StdConfig},
        I2s, I2sDriver, I2sRx,
    },
};
use esp_idf_svc::sys::{self, EspError, ESP_ERR_TIMEOUT};
use stoplight_lamp_logic::music::SAMPLE_RATE;

/// Bytes per stereo frame: two 32-bit slots.
const FRAME_BYTES: usize = 8;
/// Bytes read at a time: 256 frames, 16 ms of sound.
const BUFFER_BYTES: usize = 2048;

pub struct Mic<'d> {
    i2s: I2sDriver<'d, I2sRx>,
    /// On the heap: the main task's stack is only 8 KB.
    buffer: Vec<u8>,
}

impl<'d> Mic<'d> {
    /// `sd_gpio` is the number of the `sd` pin, for its pull-down.
    pub fn new(
        i2s: impl I2s + 'd,
        sck: impl InputPin + OutputPin + 'd,
        ws: impl InputPin + OutputPin + 'd,
        sd: impl InputPin + 'd,
        sd_gpio: i32,
    ) -> Result<Self, EspError> {
        let config = StdConfig::philips(SAMPLE_RATE, DataBitWidth::Bits32);
        let mut i2s = I2sDriver::new_std_rx(i2s, &config, sck, sd, None::<AnyIOPin>, ws)?;
        i2s.rx_enable()?;
        // SAFETY: plain FFI call on a valid input pin. The INMP441 leaves SD floating in the
        // slot it doesn't use; this makes that slot read zero.
        sys::esp!(unsafe { sys::gpio_pulldown_en(sd_gpio) })?;
        Ok(Self {
            i2s,
            buffer: vec![0; BUFFER_BYTES],
        })
    }

    /// Calls `each` with every sample that has arrived, as a signed 24-bit value.
    pub fn read(&mut self, mut each: impl FnMut(i32)) -> Result<(), EspError> {
        loop {
            let n = match self.i2s.read(&mut self.buffer, 0) {
                Ok(n) => n,
                Err(e) if e.code() == ESP_ERR_TIMEOUT => 0,
                Err(e) => return Err(e),
            };
            for frame in self.buffer[..n].chunks_exact(FRAME_BYTES) {
                let slot = |at: usize| {
                    i32::from_le_bytes([frame[at], frame[at + 1], frame[at + 2], frame[at + 3]])
                };
                each((slot(0) >> 8) + (slot(4) >> 8));
            }
            if n < self.buffer.len() {
                return Ok(());
            }
        }
    }
}
