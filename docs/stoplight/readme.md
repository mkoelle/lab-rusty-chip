# Stoplight

A real, mains-powered traffic light run by an ESP32, with a handheld remote and, later, Home Assistant.
It plays timers and games, from a normal traffic cycle to Red Light, Green Light.

This page records the design and the decisions behind it. The build details are in the projects:

| Part | Where | Status |
|---|---|---|
| Controller | [`projects/stoplight_controller`](../../projects/stoplight_controller/readme.md) | Builds and passes its Wokwi scenario. Not yet run on the real light |
| Remote | [`projects/stoplight_remote`](../../projects/stoplight_remote/readme.md) | Builds. Not yet run on hardware |
| Remote enclosure | [remote-enclosure.md](remote-enclosure.md) | Concept, for hand-off to CAD |
| Wiring | [wiring.md](wiring.md) | Diagrams for both boards: breadboard, perfboard and PCB options, and the mains install |
| Modes | [`crates/stoplight-logic`](../../crates/stoplight-logic/src/modes.rs) | Unit-tested |
| Radio messages | [`crates/stoplight-link`](../../crates/stoplight-link/src/lib.rs) | Unit-tested |
| Ring, battery and menus | [`crates/stoplight-remote-logic`](../../crates/stoplight-remote-logic/src) | Unit-tested |
| Breadboard demo with LEDs | [`projects/stoplight_button`](../../projects/stoplight_button) | The original exercise; unchanged |

```mermaid
flowchart LR
  REMOTE["Remote<br/>ESP32 Lite, round display,<br/>touch ring, 4 buttons"] -- "ESP-NOW: commands" --> CTRL["Controller<br/>ESP32"]
  CTRL -- "ESP-NOW: status every 0.5 s" --> REMOTE
  CTRL -- "GPIO25, 26, 27" --> RELAYS["3 relay modules"]
  RELAYS -- "120 V switched hot" --> LAMPS["Red, yellow, green<br/>LED lamps with drivers"]
  CTRL -. "MQTT (planned)" .-> HA["Home Assistant"]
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
| Pomodoro, board-game turn timer, "OK to wake" clock | Planned |
| Reaction test, Simon, quiz buzzer | Planned |
| Freeze dance: Home Assistant pauses the music on red | Planned, needs Home Assistant |
| Status lights from Home Assistant: homelab alerts, do-not-disturb, washer done | Planned, needs Home Assistant |
| Music-reactive and strobe effects | **Dropped:** too fast for mechanical relays |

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
