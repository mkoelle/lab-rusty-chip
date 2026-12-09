# Glow table

**Status: concept.** Nothing is built yet, and there is no firmware.
This document records the design so far, the tests that shaped it, and what is still open.

An old cultured marble vanity top becomes a coffee table that glows from below and reacts to what is on it.
An ESP32 drives 476 addressable LEDs under the top and reads 55 infrared touch cells that see cups and hands through it.
Everything sits under the top, in less than 2 in.

![The assembled table, its top glowing in rings around three cups](images/assembled.svg)

## What it does

- **Cups glow:** a ring of light follows every cup on the table.
- **Fairy trail:** a hand moving across the top leaves sparks that fade.
- **Cup pong:** a cup at each end is a paddle; slide it along the edge to play.
- **Light show:** effects and music-reactive patterns when nothing is on the table.

## How it works

Rows of LED strips light the top from below.
The top and an acrylic sheet spread the light, so the LEDs blend into a smooth glow instead of dots.

Between the LED rows sit pairs of an infrared (IR) LED and an IR receiver, pointing up.
A cup or a hand on the top reflects IR back down, and the receiver under it reads higher.
The firmware reads every cell twice, once with the IR LEDs on and once off, and uses the difference.
Room light and the visible LED show are the same in both readings, so they cancel out.

```mermaid
flowchart LR
  PSU["5 V 10 A adapter"] --> FUSE["10 A fuse"] --> BUS["5 V buses at both short ends"]
  BUS --> LEDS["476 WS2812B LEDs, 14 rows"]
  BUS --> IRLED["55 IR LEDs"]
  ESP["ESP32"] -- "GPIO26, LED data" --> SHIFT["74AHCT125"] -- "5 V data, one zigzag line" --> LEDS
  ESP -- "GPIO25, IR pulse" --> FET["IRF3708"] -- "switches ground" --> IRLED
  RX["55 IR receivers"] --> MUX["4 × CD74HC4067"] -- "GPIO32–35, analog" --> ESP
  ESP -- "GPIO16–19, channel select" --> MUX
```

## The top

- **Material:** cultured marble or a similar cast resin, 22 × 49 × ¾ in, about 60 lb (estimated from its size).
- **Light test:** a phone flashlight shows through the top from 1 and 2 in away, in daylight, but not much farther.
  That sets the light gap between the LEDs and the top.
- **IR test:** not done yet. See [Still to confirm](#still-to-confirm).
- **Brown streak:** one face has a brown streak, probably old adhesive.
  Sand it off if that face goes down, or it will show as a dark band.

## Two versions

There is no center rib in either version. The ¾ in top spans the apron on its own.

| | A: with acrylic (recommended) | B: without |
|---|---|---|
| Under the top | 1 ¾ in | 1 ⅞ in |
| Light gap | 1 ⅜ in, plus ⅛ in frosted acrylic | 1 ⅝ in |
| IR cell mount | Press-fit in 55 holes drilled in the acrylic | On 55 posts glued to the backer |
| Evenness | Better: two diffusers | Good: the gap is wider than the LED spacing |
| Service | Lift the top off; the sensors stay with the acrylic | Drop the backer; the sensors come down with it |

Version A uses one of the frosted acrylic sheets already on hand.

![Exploded view of version A: top, acrylic sheet with IR cells, LED rows and electronics boards on the backer, apron with DC jack, and legs](images/exploded-a.svg)

![Exploded view of version B: the IR cells stand on posts from the backer instead of sitting in an acrylic sheet](images/exploded-b.svg)

## Layout under the top

![Plan view: 14 LED rows chained in one zigzag data line, 5 V buses at both short ends, 55 IR cells between the rows, and two electronics boards on edge at the right end](images/plan.svg)

- **LED grid:** square, 1.31 in each way.
  That is the spacing of a 30 LEDs/m strip, and the rows are spaced to match: 14 rows of 34, 476 pixels.
- **Data:** one line zigzags through all 14 rows, starting at the right end of row 1.
  At about 30 µs per LED, a frame takes about 14 ms.
- **Power:** a 5 V bus runs along each short end, and every row takes power at both ends.
  A cable along the front feeds the far bus.
- **IR cells:** 5 rows of 11 on a 3.9 in grid, each halfway between two LED rows and two pixel columns, so no cell shades an LED.
- **Electronics:** both boards stand on edge past the last pixel column at the right end, so nothing blocks light.
  The unlit border is about the same on all four sides.

## Stack-up

Drawn to scale, through the edge of the table at an IR cell.

![Section through version A: ¾ in top, ⅛ in acrylic, 1 ⅜ in gap, LED strip, ⅛ in backer, 1 ¾ in under the top](images/section-a.svg)

![Section through version B: ¾ in top, 1 ⅝ in gap, LED strip, ⅛ in backer, 1 ⅞ in under the top](images/section-b.svg)

- The top rests on a ¾ in apron with a ½ in overhang all round.
- The backer screws up into cleats glued inside the apron, so it drops out for service.
- The strips stick straight to the white backer, with no aluminum channel.
  At the 50 W cap they run at about 3 W per meter.

## Electronics

### LEDs

- WS2812B, 5 V, 30 LEDs/m, stuck to the backer in 14 rows of 34.
- A 74AHCT125 raises the ESP32's 3.3 V data signal to 5 V, with a 330 Ω resistor in series at the first LED.
- The firmware caps the total at 50 W (10 A at 5 V). Full white would draw about 28 A.

### Touch

- 55 cells, each a 3 mm 940 nm IR LED next to a 3 mm IR receiver (phototransistor), about ½ in apart.
- The IR LEDs are wired in strings of 2 or 3 with a resistor each, from 5 V to the IRF3708's drain.
  The ESP32 pulses them all at once.
- Each receiver's collector goes to 3.3 V and its emitter to a mux input, with a 10k load resistor to ground.
- Four CD74HC4067 boards give 64 inputs. Their four select lines are shared, and each board's common pin goes to its own analog pin.
  A full scan, IR on and off, takes a few milliseconds.

### ESP32 pins (full build)

Breadboard holes assume the 38-pin board with USB at the top: column A on the left, J on the right.

| ESP32 | Hole | Goes to |
|---|---|---|
| GPIO26 | J10 | 74AHCT125 input; its output goes to row 1 DIN through 330 Ω |
| GPIO25 | J11 | IRF3708 gate through 100 Ω, plus 10k to GND |
| GPIO32, 33, 34, 35 | J13, J12, J15, J14 | Common pin of mux 1, 2, 3, 4 |
| GPIO16, 17, 18, 19 | A8, A9, A11, A12 | S0–S3 on all four muxes |
| GPIO36 (VP) | J17 | Optional microphone, for music effects |
| 5 V | J1 | The 5 V bus. Unplug this wire before connecting USB |
| GND | A13 | Common ground |

The analog inputs are all on ADC1, which keeps working while Wi-Fi is on. ADC2 does not.

### Power

- A 5 V 10 A adapter stays on the floor, so no mains wiring goes into the table.
- A panel jack in the apron end, then a 10 A inline fuse, then the buses, in 18 AWG wire.
- Many 5.5 × 2.1 mm jacks are rated only 5 A.
  Check the jack's rating, or cap the LEDs at 25 W instead of 50 W.

## Proof of concept

Test a corner of the top first, with 32 LEDs and 6 IR cells.
It answers the open questions for about $24–51, and every part bought for it is reused in the table.

**Parts to buy:** one LED reel, a pack of IR LEDs and a pack of IR receivers (the first three rows of the parts table below).
Everything else is already on hand: a spare ESP32, breadboard, resistors, an IRF3708, the acrylic sheet, chipboard for a backer, and a USB charger.

**Layout:**

- 4 strip pieces of 8 LEDs, 1.31 in apart, on a chipboard backer: 32 pixels on the table's grid.
- 2 rows of 3 IR cells, halfway between LED rows, 3.9 in apart.
- Wood blocks to set the gap: try 1, 1 ⅜ and 2 in, with and without the acrylic.
- No mux: the 6 receivers go straight to 6 analog pins.

**Wiring:**

| From | To |
|---|---|
| J10 (GPIO26) | Strip DIN, through 330 Ω. Keep this wire under 6 in |
| J1 (5 V) and A13 (GND) | Strip 5 V and GND. Cap the LEDs at about 400 mA: the 5 V pin passes about 1 A at most |
| J11 (GPIO25) | IRF3708 gate, through 100 Ω, plus 10k to GND |
| 5 V | 2 strings of 3 IR LEDs, each with a 68 Ω resistor, to the IRF3708's drain. Source to GND |
| J19 (3.3 V) | Every receiver's collector |
| J13, J12, J15, J14, J17, J16 | Receiver emitters (GPIO32, 33, 34, 35, 36, 39), each with 10k to GND |

**What it should show:**

1. Which gap gives an even glow, and whether the acrylic is needed.
2. How much a cell's reading changes with a cup on top, for a mug, a party cup and a glass.
3. Two cells changing at once for two cups, while the others stay still.
4. Cells changing in order as a hand slides across.

## Parts and cost

Prices are from Amazon and other listings seen in December 2026, before tax and shipping.
Prices marked *est.* are estimates.

| Part | Qty | Status | Cost | Notes |
|---|---|---|---|---|
| [WS2812B strip, 5 V, 30 LEDs/m, 5 m reel](https://www.amazon.com/dp/B01CDTE9AW) | 4 | Buy | $70–100 *est.* | About 16 m used. 1 reel for the proof of concept |
| [IR LEDs, 3 mm, 940 nm, pack of 100](https://www.amazon.com/dp/B01BVEKXNC) | 1 | Buy | $3–15 | 55 used |
| [IR receivers, 3 mm, 940 nm, pack of 100](https://www.amazon.com/dp/B01BVGIZFS) | 1 | Buy | $4–11 | Check they are phototransistors. A photodiode needs about 1 MΩ instead of 10k |
| [CD74HC4067 mux boards, 10-pack](https://www.amazon.com/dp/B09YYHP6ZM) | 1 | Buy | $8–15 *est.* | 4 used |
| [74AHCT125 level shifter, 10-pack](https://www.amazon.com/dp/B0D1KXFVLY) | 1 | Buy | $2–8 *est.* | |
| [Perfboard, header and screw terminal kit](https://www.amazon.com/dp/B0BWCFH57N) | 1 | Buy | $12 | Two boards, mounted on edge |
| [5 V 10 A adapter](https://www.amazon.com/dp/B07CMM2BBR) | 1 | Buy | $18–21 | |
| [DC panel jack, 5.5 × 2.1 mm, 4-pack](https://www.amazon.com/dp/B07Y8MFCJD) | 1 | Buy | $6–9 *est.* | Check the current rating |
| [Inline blade fuse holders with fuses](https://www.amazon.com/dp/B0B4JTWJDT) | 1 kit | Buy | $8–10 *est.* | Use a 10 A fuse |
| [⅛ in hardboard (HDF), 24 × 48 in](https://www.amazon.com/dp/B083S2S5FJ) | 1 | Buy | $10–15 *est.* | Backer, cut to 19 ½ × 46 ½ in and painted white |
| [Red oak boards, ¾ × 2 × 48 in, 4-pack](https://www.amazon.com/dp/B07YCTDSLK) | 1 | Buy | $25–35 *est.* | Rip to 1 ⅝ in (A) or 1 ⅞ in (B). The fourth board becomes the cleats |
| [Legs, 16 in, set of 4: hairpin](https://www.amazon.com/dp/B08LT4X6VS) or [tapered wood](https://www.amazon.com/dp/B0CNYXXLC3) | 1 set | Buy | $25–55 *est.* | Hairpin legs screw to glued corner blocks. Wood legs use the brackets below |
| [Table leg corner brackets, 4-piece kit](https://www.amazon.com/dp/B0CHVSZHM3) | 1 | Buy | $10–12 *est.* | Wood legs only |
| [Clear 100% silicone](https://www.amazon.com/dp/B0FJPCTR8R) | 1 | Buy | $5–8 *est.* | A bead between the top and the apron keeps spills out |
| [¼ in wooden dowels, 50-pack](https://www.amazon.com/dp/B0BQW4FN91) | 1 | Version B | $7 *est.* | Cut into 55 posts, 1 ½ in long |
| Cultured marble top, frosted acrylic sheet | 1 each | Have | | |
| ESP32 dev board, IRF3708, resistors | | Have | | |
| 18 AWG cable, 22 AWG solid and 28 AWG silicone wire | | Have | | |
| JST-XH connectors, heat shrink, sound sensor module | | Have | | |

**Total to buy:** about $206–326 for version A, about $265 in the middle.
Version B adds about $7 for dowels.
The LED strips and the legs are about half of it.

## Still to confirm

- **IR test.** Point a TV remote up from below the top and watch through a phone camera while pressing a button.
  If the flash barely shows, the cells must touch the top, which both versions already do.
- **Acrylic thickness.** The design assumes ⅛ in. A ¼ in sheet adds ⅛ in to version A.
- **Light gap.** Check that a 1 ⅜ in gap on the 1.31 in grid looks even before cutting the apron. The proof of concept answers this.
- **Clear glass.** Clear glass and clear plastic barely reflect IR. Use opaque cups, or put white tape under glass.
- **DC jack rating.** See [Power](#power).

## Firmware plan

Not started. Following this repo's layout:

- `crates/glow-table-logic`: cell baselines, cup and hand detection, effects and pong, unit-tested on the host.
- `projects/glow_table`: the ESP32 firmware. It scans the cells, runs the logic and drives the LEDs through the RMT peripheral.
