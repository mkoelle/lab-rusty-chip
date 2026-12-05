# Atomizer remote

A handheld remote for the [atomizer](../atomizer/readme.md): one button and an OLED.
The two ESP32s talk directly over ESP-NOW, so they need no router or Wi-Fi password.

```text
MIST ON
00:12:34
Link OK
```

- **Button:** turns the mist on if it is off, and off if it is on.
- **Hold for 3 seconds while the mist is off:** sets the time back to zero. Do this after refilling.
  While the mist is on, holding only turns it off.
- **Time:** how long the mist has been on in total since the last reset.
  The controller keeps the time, so restarting either board doesn't lose it.
- **REFILL:** the on time limit is reached. Refill both bottles, then hold the button for 3 seconds.
- **NO LINK:** nothing heard from the controller for 3 seconds.
  The button still works, and the screen shows the state you asked for.
  After 2 seconds it shows `No reply` and stops trying, so the mist can't turn on by surprise later.

## Setup

1. Change `PAIR_ID` in [`crates/atomizer-link`](../../crates/atomizer-link/src/lib.rs) if anyone nearby also runs this project.
   Boards with the same ID control each other. The messages aren't encrypted.
2. Flash both boards. With both plugged in, pick each one with `ESPFLASH_PORT`:

   ```sh
   ESPFLASH_PORT=/dev/cu.usbserial-XXXX mise run flash atomizer
   ESPFLASH_PORT=/dev/cu.usbserial-YYYY mise run flash atomizer_remote
   ```

## Wiring

| ESP32 | Goes to |
|---|---|
| GPIO21 | OLED SDA |
| GPIO22 | OLED SCL |
| 3V3 | OLED VCC |
| GND | OLED GND |
| GPIO19 | Button, other side to GND |

The firmware expects a 128x32 SSD1306 OLED.
For a 128x64 one, replace `DisplaySize128x32` with `DisplaySize128x64` in `main.rs`.

## Simulation

`mise run sim atomizer_remote` runs the remote alone, so it shows `NO LINK`.
Test the radio link on real boards.
