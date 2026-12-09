# Stoplight lamp

A second stoplight, 3D-printed, to go with the mains-powered one.
Three grey printed lenses with WS2812B RGB pixels behind them, about 45 cm tall, like the HOMIER traffic light wall lamp.
It runs from a 5 V wall adapter, so there's no mains wiring inside.

This is an addition: the [controller](../stoplight_controller/readme.md) and the real stoplight stay as they are, and the [remote](../stoplight_remote/readme.md) works either one.
The design and its decisions are in [docs/stoplight](../../docs/stoplight/readme.md#second-stoplight-the-printed-lamp).
The enclosure is the `stoplight-lamp` project in the [3d-printables repo](https://github.com/mkoelle/3d-printables).

> [!NOTE]
> Builds, but not yet run on hardware. Wokwi can show it with LED rings standing in for the strip rows (see [Build, flash and simulate](#build-flash-and-simulate)).

## Modes and the remote

The lamp runs every mode of the mains stoplight, plus modes only RGB pixels can show:

| Mode | What it shows | Action (trigger, or long press) |
|---|---|---|
| Traffic, Flashing red, Flashing yellow, Countdown, Red Light Green Light, Manual, Off | The same as the [controller](../stoplight_controller/readme.md#modes), in the signal colors | The same |
| **Color** | Every lens one color: red, orange, amber, green, sky blue, blue, purple, pink, warm white | Next color |
| **Rainbow** | The lenses drift round the color wheel, a third apart, once every 12 s | |
| **Party** | A random color in each lens, changing every 0.3 s | |
| **Music party** (with the [microphone](#microphone-optional)) | Each beat moves the colors up the lamp one step and flashes every lens, fading over a third of a second. Between beats the glow follows how loud the music is. With no music the colors drift slowly at a dim glow | |
| **Copy other light** (starts in this one) | Whatever another stoplight shows: the mains one, or another lamp. Dark while there's nothing to copy | |

The lamp tells the [remote](../stoplight_remote/readme.md) its name and these modes, so the remote's menu lists all of them, plus **Brightness** (full, half, night), while it talks to the lamp.
With the mains stoplight in range too, the menu's **Switch light** picks between them.
Each command names the light it's for, so the two never both act on one press.

**Button:** a short press steps to the next mode, a long press (0.6 s) is the mode's action.

- **Beside the real stoplight, or in another room:** leave it copying. Put it at the other end of the yard for Red Light, Green Light.
- **On its own:** pick any mode from the remote or the button. Set `START_MODE` at the top of [`src/main.rs`](src/main.rs) to start in it at power-on.
- **Copying never loops:** a lamp copies only a light that isn't copying anything itself, and stays with it while it keeps talking.
- **More lamps:** give each its own name in `INFO` at the top of `src/main.rs` (up to 12 letters), so the remote's light list tells them apart.

## Hardware

| Part | Have? | Notes |
|---|---|---|
| ESP32 dev board | have | Any of the 30- or 38-pin boards |
| WS2812B strip, 60 LED/m, 5 V, IP30 | buy: [BTF-LIGHTING 5 m](https://www.amazon.com/dp/B088BPGMXB), $13.99 | 93 pixels, about 1.55 m. Non-waterproof strip is flat, so the light spreads evenly |
| 5 V 4 A wall adapter, 5.5 × 2.1 mm plug | buy: [Facmogu](https://www.amazon.com/dp/B087LY41PV), $12.34 | |
| Female barrel jack | buy: [screw-terminal pigtail](https://www.amazon.com/dp/B0CR8TZ41W), $3.97, or a [panel-mount jack](https://www.amazon.com/dp/B079RCNNCK), $8.99 | The panel jack mounts in the bottom section's floor |
| 1000 µF capacitor, 10 V or more | in the capacitor kit on the shopping list | Across the strip's 5 V and GND where power enters |
| 330 Ω resistor | have | In the data line |
| 12 × 12 mm tactile button | have (ID 001) | In the bottom section's floor |
| INMP441 I2S microphone (optional) | on the shopping list: [AITRIP 3-pack](https://www.amazon.com/dp/B0972XP1YS), $8.28 | For Music party. See [Microphone](#microphone-optional) |
| 74AHCT125 level shifter | optional: [10 pcs](https://www.amazon.com/dp/B08R6BCSYC), $7.99 | Only if the first pixel flickers. See [Data level](#data-level) |
| 22 AWG wire, JST-XH plugs, heat shrink | have | |

About $30 to buy, or $18 using the 12 V supply on the shopping list with an LM2596 set to 5 V (then lower `budget_ma` in `Power` to 1800: the LM2596 manages about 2 A).

## Wiring

```text
Wall adapter 5V ──► barrel jack ──┬──► strip 5V / GND   (1000 µF across them, at the strip)
                                  └──► ESP32 5V (VIN) / GND
ESP32 GPIO16 ──330 Ω──► strip DIN   (green rows first, then yellow, then red)
ESP32 GPIO19 ──button──► GND        (internal pull-up)
ESP32 3V3 / GND ──► INMP441 VDD / GND, L/R to GND   (optional microphone)
ESP32 GPIO32 ──► INMP441 SCK,  GPIO25 ──► WS,  GPIO33 ◄── SD
```

| ESP32 | Goes to |
|---|---|
| GPIO16 | 330 Ω, then the first pixel's DIN, in the bottom (green) section |
| GPIO19 | Button, other side to GND |
| GPIO32 | INMP441 SCK (optional) |
| GPIO25 | INMP441 WS (optional) |
| GPIO33 | INMP441 SD (optional) |
| 3V3 | INMP441 VDD (optional). **3.3 V only**: 5 V destroys it |
| 5 V (VIN) | Wall adapter + |
| GND | Wall adapter −, strip GND, button, INMP441 GND and L/R |

- **Common ground:** the strip, the ESP32 and the adapter share GND.
- **One power feed** at the start of the strip is enough for 93 pixels. Run 22 AWG 5 V and GND wires up to each section's rows alongside the data wire.
- **Don't plug USB into the ESP32 while the wall adapter is connected:** two 5 V sources would feed each other. Unplug the adapter to flash.

### Microphone (optional)

An INMP441 adds **Music party**. The lamp checks for it by itself: once the microphone sends anything, the lamp tells the remote, and Music party appears in the remote's menu (and in the button's mode cycle). A lamp without one simply never offers it.

- **L/R to GND** puts the microphone in the left slot. The firmware reads both slots and adds them, so tying L/R to 3.3 V works too.
- **Where:** in the bottom section, over the 3 mm sound hole in its floor, with the side of the module that has the small hole in its board facing the opening. A foam or hot-glue ring round the hole seals it, so the microphone hears the room, not the inside of the box. Keep it away from the barrel jack's leads.
- **Wires:** 20 cm or less. The Dupont leads that come with it are fine for testing.
- **Sensitivity:** it ignores anything quieter than about 48 dB SPL (a quiet room), and follows the music's loudness over a few seconds, so it pulses the same at low or high volume. To make it more or less eager, change `QUIET_ENERGY` and `BEAT_RATIO` in [`music.rs`](../../crates/stoplight-lamp-logic/src/music.rs).
- **Beats** come from the bass, below about 150 Hz, where kick drums are. Music without a steady bass still pulses with the loudness, and the colors drift when no beat comes for 2 seconds.
- **Serial log:** `Microphone heard: Music party available` once it works. `Microphone not started: ...` means the I2S driver failed; the lamp carries on without it.

### Pixel layout

31 pixels behind each lens, in rows of 5-7-7-7-5 cut from the strip at its copper pads and laid on the printed LED plate.
Rows snake back and forth: DOUT at the end of one row to DIN at the start of the next with three short wires (5 V, data, GND).
The data runs up from the ESP32 in the bottom section: green rows (pixels 0-30), yellow (31-61), red (62-92).
That order is `Layout::PRINTED` in [`crates/stoplight-lamp-logic`](../../crates/stoplight-lamp-logic/src/pixels.rs). If you wire it differently, change `order` or `per_lens` there.

### Data level

The ESP32 sends 3.3 V data and the strip expects about 3.5 V for a high at 5 V supply.
With short wires it usually works anyway.
If the first pixel flickers or shows wrong colors, add the 74AHCT125 between GPIO16 and DIN, powered from 5 V, with its `OE` pin to GND.

## Colors and power

- **Colors** are `Palette::SIGNAL`: red 255,0,0; yellow 255,110,0 (amber, not RGB's lime yellow); green 0,255,110 (a signal's blue-green). Tune them by eye through the printed lens.
- **Current limit:** every frame is checked against `LAMP_POWER` (2.5 A for the strip) and dimmed evenly if it would draw more. One full lens draws about 0.9 A, so a signal mode never reaches it; Color in white, Rainbow, Party and Music party light all three lenses and can. In Music party the limit only shows on the beat's flash, which then peaks a little lower.
- **Why 2.5 A, not the supply's 3.5 A:** each section is a closed PLA box. At 2.5 A the strip makes about 4 W of heat per section with all three lenses lit, which should keep the inside well below where PLA softens (about 55 °C) and strip adhesive lets go. That's an estimate: on the test section, run Rainbow for an hour and feel the back. The printed backplates have vents at the top and bottom of each section. To raise the limit, run that test with them on first, or print the sections in PETG.

The mode, pixel, button and copying logic is unit-tested on the host (`mise run test`).

## Build, flash and simulate

```sh
mise run build stoplight_lamp
mise run flash stoplight_lamp
mise run sim stoplight_lamp
```

In `diagram.json`, three 31-pixel LED rings stand in for the strip rows, chained green, yellow, red.
In Wokwi there's no other light to copy, so the lamp starts dark: press the button to step through the modes.
`mise run test-sim stoplight_lamp` runs `scenario.test.yaml`, which checks startup, two mode steps and a long press.
Wokwi has no INMP441, so Music party can't be tried in the simulator; the microphone reads zeros there, and the lamp doesn't offer it.

## Next steps

- **Test print one section** with a lens and the LED plate, and tune the lens thickness and colors before printing all three.
- **Home Assistant:** comes for free while copying the controller, once the controller has it.
- **More effects the relays can't do:** fades, and a sweep on mode change.
- **More from the microphone:** separate bass, mid and treble for the three lenses, or a clap to change mode.
- **Color with the ring:** in Color mode, sliding a finger round the remote's ring could pick any hue instead of stepping through the list.
- **Keep the brightness and mode** in flash across power cuts.
