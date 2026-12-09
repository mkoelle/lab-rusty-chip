# Stoplight

A real, mains-powered traffic light run by an ESP32, with a handheld remote and, later, Home Assistant.
It plays timers and games, from a normal traffic cycle to Red Light, Green Light.

This page records the design and the decisions behind it. The build details are in the projects:

| Part | Where | Status |
|---|---|---|
| Controller | [`projects/stoplight_controller`](../../projects/stoplight_controller/readme.md) | Builds and passes its Wokwi scenario. Not yet run on the real light |
| Remote | [`projects/stoplight_remote`](../../projects/stoplight_remote/readme.md) | Builds. Works either light; menus list only what the chosen light can do. Not yet run on hardware |
| Remote enclosure | [remote-enclosure.md](remote-enclosure.md) | Concept, for hand-off to CAD |
| Wiring | [wiring.md](wiring.md) | Diagrams for both boards: breadboard, perfboard and PCB options, and the mains install |
| Modes | [`crates/stoplight-logic`](../../crates/stoplight-logic/src/modes.rs) | Unit-tested |
| Radio messages | [`crates/stoplight-link`](../../crates/stoplight-link/src/lib.rs) | Unit-tested |
| Ring, battery, lights in range and menus | [`crates/stoplight-remote-logic`](../../crates/stoplight-remote-logic/src) | Unit-tested |
| Breadboard demo with LEDs | [`projects/stoplight_button`](../../projects/stoplight_button) | The original exercise; unchanged |
| Second stoplight: printed RGB lamp (optional) | [`projects/stoplight_lamp`](../../projects/stoplight_lamp/readme.md), enclosure in the 3d-printables repo | Builds and passes its Wokwi scenario. Not yet printed or run. See [below](#second-stoplight-the-printed-lamp) |
| Lamp modes, pixels, button, copying | [`crates/stoplight-lamp-logic`](../../crates/stoplight-lamp-logic/src) | Unit-tested |

```mermaid
flowchart LR
  REMOTE["Remote<br/>ESP32 Lite, round display,<br/>touch ring, 4 buttons"] -- "ESP-NOW: commands<br/>to the chosen light" --> CTRL["Controller<br/>ESP32"]
  CTRL -- "ESP-NOW: status every 0.5 s,<br/>with its name and modes" --> REMOTE
  CTRL -- "GPIO25, 26, 27" --> RELAYS["3 relay modules"]
  RELAYS -- "120 V switched hot" --> LAMPS["Red, yellow, green<br/>LED lamps with drivers"]
  CTRL -. "MQTT (planned)" .-> HA["Home Assistant"]
  REMOTE -. "commands" .-> LAMP["Printed RGB lamp (optional)<br/>ESP32, 93 WS2812B pixels,<br/>5 V wall adapter"]
  LAMP -. "status" .-> REMOTE
  CTRL -. "status, copied in<br/>Copy other light" .-> LAMP
```

## Modes

| Mode | Status |
|---|---|
| Traffic: green, yellow, red, repeating | Done |
| Flashing red, flashing yellow | Done |
| Countdown: green, yellow for the last minute, blinking red when time is up | Done |
| Red Light, Green Light: random green and red times, referee calls red with the trigger, optional hard mode with no yellow | Done |
| Manual: the remote's color buttons pick a lamp | Done |
| Off | Done |
| Color, Rainbow, Party, Copy other light | Done, **printed RGB lamp only**: the remote lists them only while it talks to the lamp |
| Music party: colors step on the beat, lenses pulse with the music | Done, **printed RGB lamp with an INMP441 microphone only**. Not yet tried with a real microphone |
| Pomodoro, board-game turn timer, "OK to wake" clock | Planned |
| Reaction test, Simon, quiz buzzer | Planned |
| Freeze dance: Home Assistant pauses the music on red | Planned, needs Home Assistant |
| Status lights from Home Assistant: homelab alerts, do-not-disturb, washer done | Planned, needs Home Assistant |
| Music-reactive and strobe effects | **Dropped** for the mains stoplight: too fast for mechanical relays. The RGB lamp has Music party instead |

## Decisions

### The lamps are switched by mechanical relays

The lamps are LED modules, each with its own mains driver. That rules out the obvious silent option:

| Option | With LED-driver lamps |
|---|---|
| **3 V relay modules** (7 on hand) | **Chosen.** No glow when off, no minimum load. At a driver's small current the contacts last millions of switches. They click, and they top out around 10 switches a second |
| Triac solid-state relays (G3MB-202P boards) | An LED driver only draws current near the peaks of each cycle, which can drop a triac out and cause flicker. The relays also leak enough to make lamps glow faintly when off. The G3MB-202P is obsolete, so boards carry clones |
| MOSFET solid-state relays (Panasonic AQZ204, Littelfuse CPC1977J) | The right part: silent, any speed, no minimum load. About $9.50–11 each, so over the $20 budget for three, and there's no ready-made board |

Worth a $10 experiment later: one high-trigger 4-channel G3MB-202P board on one lamp, with a 47 kΩ resistor across the lamp. If it switches cleanly without glowing, the music modes could come back.

### Mains stays in the lamp wiring only

The controller runs from a USB charger outside the light, plugged into the same power strip as the light's cord.
Inside the housing, mains goes only through a 2 A fuse and the relays to the lamps, joined with WAGO lever connectors, and the metal housing is grounded.

### ESP-NOW between the boards

Broadcast messages with a pair ID, like the atomizer, so the boards need no router and no pairing step.
Both use Wi-Fi channel 1 for now. Once the controller joins Wi-Fi for Home Assistant, ESP-NOW must use the router's channel, and the remote will have to find it.

### The remote board: AITRIP ESP32 Lite

$20 for a 5-pack, so $4 for the remote and four spares. One USB-C port flashes it and charges the LiPo, and it's a classic ESP32, so the same Rust toolchain works.

| Considered | Price | Why not |
|---|---|---|
| FireBeetle 2 ESP32-E | $7–13 | Good, just pricier |
| Adafruit ESP32 Feather V2 | $20–26 | Much pricier |
| A 30-pin dev board with a TP4056 charger | ≈ $1 extra | Two USB ports, or fiddly power-switching wiring |

### The remote's inputs

- **Touch ring:** a Spectra Symbol rotary SoftPot around the round display, as the main input, kept in every build.
- **Three backlit buttons:** printed translucent grey caps with colored LEDs under them, since the printer has no colored filament. They also navigate the menu, as a fallback for the ring.
- **Trigger:** a separate red button for the index finger.
- **Dropped in the lean version:** the power switch. Deep sleep is enough.

Alternatives to the ring, for later: a capacitive ring made of copper tape inside the shell (free, but needs three touch pins and tuning), the M5Stack Dial ($34.90, a clicking ring and touchscreen in one, but an ESP32-S3 with few free pins), or a Waveshare knob display ($45–61).

### Battery

A 1-cell 2000 mAh LiPo with a protection board and a JST-PH 2.0 plug, such as a 103450 cell or Adafruit's 60 × 36 × 7 pack.
Plug polarity isn't standard, so check every pack against the board.
Packs with JST 1.25 plugs can be re-terminated: cut one wire at a time so the cutters never short the cell.

The battery percentage uses the battery voltage plus a USB-sense wire (about ±10%). A MAX17048 fuel gauge (about $6) would give about ±3% if ever needed.

## Second stoplight: the printed lamp

An optional, smaller stoplight that adds to the real one and replaces nothing: a 3D-printed clone of the HOMIER traffic light wall lamp (about 45 × 14 cm), with RGB pixels behind three grey printed lenses.
The firmware is [`projects/stoplight_lamp`](../../projects/stoplight_lamp/readme.md); the enclosure is the `stoplight-lamp` project in the [3d-printables repo](https://github.com/mkoelle/3d-printables).

### One remote, either light

Every light broadcasts its status with an ID (from its MAC address), a name and the modes it can run.
The remote talks to one light at a time, and its menu lists only that light's modes: the signal modes for the mains stoplight, those plus Color, Rainbow, Party, Copy other light and Brightness for the lamp, and Music party on a lamp with a microphone.
With more than one light in range, **Switch light** at the end of the menu picks which.
Commands carry the ID of the light they're for, so only that light acts on them and acknowledges them.

The lamp starts in **Copy other light**: it shows what the mains stoplight shows, from the status that light already broadcasts. It copies only a light that isn't copying anything itself, so two lamps can't copy each other.

| Option | Why not chosen |
|---|---|
| The lamp only follows the controller, set at build time to lead instead (the first version) | The remote could only ever work one light, and two leaders would both answer it |
| Every light acts on every command | One trigger press would start two games with different random timings, and both would acknowledge |
| A fixed list of lights and modes in the remote | Every new lamp or mode would need the remote reflashed. Lights describing themselves keeps the remote unchanged |
| Pairing the remote with one light by MAC address | Needs a pairing step, and switching lights would mean pairing again |

### RGB pixels, not single-color LEDs

| Option | Why |
|---|---|
| **WS2812B strip, 60 LED/m, rows of 5-7-7-7-5 behind each lens** | **Chosen.** One data line for all three lenses, any color from software, and fast effects the relays can't do. About $14 for 5 m |
| 12 V RGB strip on hand, switched by IRF3708 MOSFETs | Free, but the old strip has fewer LEDs per meter and cuts only every 3 LEDs, so 3-6 LEDs per lens: bright spots and a dim lens behind grey |
| Single-color 590 nm amber and 505 nm green LEDs | Truest colors, but three kinds of LED and drivers, and no effects |
| WLED firmware | Quick to set up, but it wouldn't speak this project's ESP-NOW messages or run its modes |

RGB yellow and green look lime and too pure beside a real signal, so the firmware mixes amber (255, 110, 0) and blue-green (0, 255, 110).

### Grey lenses, white cavities

The printer has no colored filament, and a real signal's lens looks grey when off anyway.
The lenses are printed thin in translucent grey (smoke) filament; ordinary solid grey lets almost no light through.
Each lens has its own white-walled section, so colors can't bleed into the next lens, and the LEDs sit about 25 mm behind the lens so their dots blend.

### Music party from an INMP441

A digital I2S microphone, not the analog sound modules on hand: those only give a rough level, while the INMP441's 24-bit samples are clean enough to pick out the bass for beat detection and to follow the loudness.
It needs three pins and 3.3 V, and costs about $2.76.
The lamp detects it by itself and only then offers Music party, so lamps without one need no different firmware.
The analysis is energy only (no FFT): a low-pass filter keeps the bass, a beat is bass 1.6 times its last half second, and the level is loudness against the last few seconds. That runs easily on the ESP32 at 16 000 samples a second and is unit-tested with synthetic kick drums.

### Power from a wall adapter

A 5 V 4 A adapter feeds the strip and the ESP32 through a barrel jack in the bottom section.
No mains wiring goes inside the plastic housing.
One full lens draws about 0.9 A. The firmware dims any frame that would draw more than 2.5 A, which only the all-lens color modes can reach. That's below the adapter's limit because each section is a closed PLA box: about 4 W of heat per section at most.

### Cost

About $30 to buy for the first lamp: the LED strip ($13.99), the 5 V 4 A adapter ($12.34) and a barrel jack ($3.97). The ESP32 is on hand.
About $18 using the 12 V supply on the shopping list with an LM2596.
Plus about 840 g of filament: 775 g of PLA for the housing, 40 g of translucent grey and 25 g of white for the lenses and diffusers.

Each further lamp: about $26 of parts (a third of the 5 m strip reel, an adapter, a jack and a $5 ESP32) plus the filament, roughly $15 at $18 per kg.
The optional INMP441 microphone adds about $2.76 a lamp ($8.28 for 3).

## Home Assistant (planned)

The controller will join Wi-Fi, connect to an MQTT broker (such as the Mosquitto add-on) and announce itself with MQTT discovery, so Home Assistant creates its controls without a custom integration:

- a mode list, three lamp switches, and timing settings,
- Start and Stop buttons,
- the current lamp and whether a game is running.

## Parts and cost

| For | To buy | Cost |
|---|---|---|
| Controller | WAGO 221 lever connectors, an inline fuse holder with a 2 A fuse, a USB charger if no spare | about $13–20 |
| Remote | AITRIP ESP32 Lite 5-pack | $20 (one used) |
| Remote | 1S 2000 mAh LiPo 4-pack, PH 2.0, protected | about $25 |
| Remote, optional | Spare SoftPot, Digi-Key `SP-R-0046-353-103-3%-RH` | about $14 |
| Remote, optional | M2 heat-set inserts | a few dollars |

Everything else is on hand: ESP32 boards, relay modules, an LM2596, the GC9A01 display, the SoftPot, tactile buttons, LEDs, a coin vibration motor, 2N2222 transistors, resistors, wire and connectors.

> [!WARNING]
> The lamp side carries 120 V mains, which can kill. Wire it only with the light unplugged, keep it in the closed, grounded housing with the fuse, and keep it away from the low-voltage side.
