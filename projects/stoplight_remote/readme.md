# Stoplight remote

A handheld remote for the stoplights, shaped like a crossing guard's paddle.
A round color display sits inside a touch ring, three backlit buttons (red, yellow, green) sit under the thumb, and a big red trigger sits under the index finger.
It talks over ESP-NOW, so it needs no Wi-Fi network.

It works either stoplight: the mains-powered one run by the [stoplight controller](../stoplight_controller/readme.md), or a [printed RGB lamp](../stoplight_lamp/readme.md).
It talks to one light at a time, and its menu lists only what that light can do.

> [!NOTE]
> Written and unit-tested, but not yet run on real hardware, and not simulated: Wokwi has no touch ring.
> The enclosure is a concept, in [docs/stoplight/remote-enclosure.md](../../docs/stoplight/remote-enclosure.md).

## Controls

| Control | Home screen | Menu and light list |
|---|---|---|
| Touch ring, slide | Opens the menu on the current mode | Moves through the entries, with a buzz at each step |
| Touch ring, tap | Opens the menu | Chooses the entry drawn at that spot on the ring |
| Red, yellow, green buttons | Show that lamp (manual mode) | Yellow: next. Green: choose. Red: back. Hold yellow to repeat |
| Trigger | The mode's action: start the countdown or the game, call red as referee, next lamp, next color | Choose |

The menu closes by itself after 8 seconds.
The buttons can do everything the ring does, so the remote still works if the ring misreads.

## Which light, and what the menu shows

Every light broadcasts its status twice a second, with its name and the modes it can run.
The remote talks to the light you last chose whenever it can hear it, otherwise to the one it's already on, otherwise to the first one it hears.
With only one light switched on, there's nothing to choose.
The choice is kept in flash, so it survives sleep.

| Talking to | Menu |
|---|---|
| **Stoplight** (the mains one) | Traffic, Flashing red, Flashing yellow, Countdown, Red Light Green Light, Manual, Off |
| **Lamp** (printed RGB) | All of those, plus Color, Rainbow, Party, Music party (only on a lamp with a microphone) and Copy other light, then **Brightness** |
| Either, with more than one light in range | **Switch light** at the end of the menu, which opens the light list |

The light's name is at the bottom of the home screen.
Choosing Brightness keeps the menu open, so each press steps full, half, night.
If the chosen light is switched off, the remote moves to another one after 3 seconds, and back when the chosen one returns.

**Feedback:**

- **Vibration:** a short tick for each ring step or press, a longer buzz when the light confirms a request, and a strong buzz when Red Light, Green Light turns red.
- **Button backlights:** each button glows softly so you can find it in the dark, and lights up fully while its lamp is lit on the stoplight or the button is held.

## Screens

- **Home:** a big circle in the color the light shows, the mode name, a detail line such as the countdown (`3:42`) or `Trigger starts`, and the light's name at the bottom. The battery percentage is at the top, with a `+` while charging.
- **Menu:** a dot for each entry around the edge, next to where a tap on the ring chooses it, with the highlighted entry's name in the middle.
- **Light list:** a dot for each light in range, with the highlighted light's name in the middle.
- **Charging:** after 10 seconds untouched while plugged in, a ring fills with the battery level, then shows `Full`.
- **Charge me:** on a nearly flat battery, shown for 3 seconds before the remote sleeps until it's plugged in.
- **No link:** shown when no light has been heard for 3 seconds.

## Hardware

Board: **AITRIP ESP32 Lite V1.0.0** (a LOLIN32 Lite clone). One USB-C port flashes it and charges the LiPo through its built-in charger.
Its headers have no GPIO21, GPIO22 drives its built-in LED, and it has one 3.3 V pin and one GND pin.
Put a small 3.3 V and ground strip on the button perfboard and run everything from that.
Wiring diagrams, a breadboard layout and the perfboard plan are in [docs/stoplight/wiring.md](../../docs/stoplight/wiring.md).

| Part | ESP32 pins | Notes |
|---|---|---|
| GC9A01 round display | SCK 18, MOSI 23, CS 5, DC 16, RST 4. Power: 17 | VCC to 3.3 V. Its GND goes through an IRF3708 switched by GPIO17 (100 Ω to the gate, 10k gate to GND), so the screen is fully off in sleep. On a module with a `BLK` pin, wire `BLK` to 17 and GND straight to ground |
| Touch ring (Spectra Symbol rotary SoftPot) | Wiper to 34 | One end of the track through 1 kΩ to 3.3 V, the other through 1 kΩ to GND. 100 kΩ from the wiper to GND |
| Red, yellow, green buttons | 32, 33, 25 | Other side to **3.3 V**. Internal pull-downs |
| Trigger | 26 | Other side to **3.3 V**. Internal pull-down |
| Button backlights | 13, 14, 15 | Red, yellow and green LEDs, each through 330 Ω to GND |
| Vibration motor | 27 | Through a 2N2222 (1 kΩ to its base), with a flyback diode across the motor |
| Battery level | 35 | 100k / 100k divider from a wire soldered to the battery socket's + pin |
| USB sense | 36 | 100k / 100k divider from a wire soldered to the USB 5 V line |
| LiPo, 1S 2000 mAh, JST-PH 2.0, protected | battery socket | Check polarity first: the board marks + on the socket's left pin |

**Why the buttons go to 3.3 V:** the classic ESP32 can wake from deep sleep when any of several pins goes high, but not when any goes low.
With the buttons pulling their pins high, any of the four wakes the remote.

**Why the ring has 1 kΩ at each end:** the 100 kΩ pull-down holds the wiper near 0 V when nothing touches the ring.
Without the end resistors, a finger at the grounded end would also read 0 V and look like no touch.
With them, a touch always reads between about 0.28 V and 3.0 V, which also keeps the top of the ring inside the ADC's range.

## Power

- **No power switch.** After 60 seconds without input the remote deep-sleeps with the screen off, drawing roughly 0.1–0.2 mA. Any button, or plugging in USB, wakes it.
- **Battery percentage** comes from the battery voltage and a LiPo discharge curve, good to about ±10%. While charging, the charger lifts the cell about 0.1 V, which is subtracted first.
- **Below about 3.4 V** on battery, the screen says `Charge me` and the remote sleeps until USB is plugged in.

The ring, battery and menu logic is in [`crates/stoplight-remote-logic`](../../crates/stoplight-remote-logic/src), and the radio messages in [`crates/stoplight-link`](../../crates/stoplight-link/src/lib.rs), all unit-tested on the host (`mise run test`).

## First power-up

1. **Battery polarity:** compare the battery's red wire with the + on the board's socket before plugging it in. If they disagree, re-pin the plug.
2. **Flash:** `mise run flash stoplight_remote`, with a light already running.
3. **Ring calibration:** log the wiper reading with a finger at each end of the ring, and set `start_mv` and `end_mv` in `RingConfig` (in `main.rs`). If sliding clockwise scrolls backward, set `reversed`.
4. **Pairing:** every board uses the same `PAIR_ID` from `stoplight-link`. Change it if anyone nearby runs this project. The lights need no pairing with the remote: it hears them all.

## Build

```sh
mise run build stoplight_remote
mise run flash stoplight_remote
```

With both boards plugged in, pick each one with `ESPFLASH_PORT`, as in the main readme.

## Next steps

- Simon: the controller plays the sequence on the stoplight, and the three buttons answer.
- A spare SoftPot: Digi-Key `SP-R-0046-353-103-3%-RH`, about $14. It's the one part that's hard to replace.
- Show the countdown as a ring around the lamp on the home screen.
