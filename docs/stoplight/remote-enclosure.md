# Stoplight remote: enclosure concept

**Status: concept, for hand-off to CAD and 3D printing.**
Dimensions are in millimetres. Parts marked "measure" must be checked against the real parts before final CAD.
Firmware is in the [remote's readme](../../projects/stoplight_remote/readme.md), wiring in [wiring.md](wiring.md).

The remote is a "crossing-guard paddle": a round head with the display inside a touch ring, on a handle with three backlit buttons under the thumb and a red trigger under the index finger.

![General arrangement: front, right side and back views with overall dimensions](images/remote-general-arrangement.svg)

## How it's held

- **Thumb:** the touch ring (slide to scroll, tap to choose) and the column of red, yellow and green buttons.
- **Index finger:** the trigger on the back of the head, separate from the thumb's red button so the two are never confused.
- **The ring's dead zone,** a 7° gap where its tail leaves, faces the handle, where the thumb rarely goes.

## Inside

![Inside, seen from the front: battery behind the display, trigger below it, button board at the front of the handle, ESP32 Lite at the back](images/remote-inside.svg)

![Exploded side view, front to back](images/remote-exploded.svg)

| Where | Front to back | Total |
|---|---|---|
| Head, at the display | shell 2 · display module 6 · gap 1 · battery 9 · foam 1 · gap 3 · back shell 2 | 24 |
| Head, at the trigger | shell 2 · free 2 · trigger body ≤ 20 · back shell 2 (button cap outside) | 24 |
| Handle, upper | shell 2 · button board 9 · motor and wires 13 · back shell 2 | 28 |
| Handle, lower | shell 2 · free 12 · ESP32 Lite 8 · gap 4 · back shell 2 | 28 |

## Component envelopes

| Part | Envelope | Source |
|---|---|---|
| Spectra Symbol rotary SoftPot | OD 65.7, track Ø45.6, 0.5 thick. Inner hole assumed Ø34 | Datasheet. Inner hole: measure |
| GC9A01 round display module | visible Ø32.4, PCB ≈ Ø39, ≈ 6 deep, 7-pin header at the top | Measure |
| AITRIP ESP32 Lite | ≈ 50 × 25.4 × 8, no headers. USB-C and battery socket at one end | Measure |
| LiPo, 1S 2000 mAh | Battery bay **61 × 37 × 10.5**, to fit either a 103450 cell (≈ 50 × 34 × 10) or a 60 × 36 × 7 cell | Check the pack bought |
| ONPOW red panel button | Ø16 hole, Ø22 bezel, ≤ 20 deep assumed | Measure |
| 12 × 12 tactile switches | 12 × 12 × 7.3 | Parts inventory (ID 001) |
| Coin vibration motor | Ø10 × 3 | Parts inventory |

## Brief

Paste this into the CAD and printing project.

```text
STOPLIGHT REMOTE: ENCLOSURE BRIEF (concept, all dimensions in mm)

Form: "crossing-guard paddle". Round head Ø84 × 24 deep on a handle 36 wide × 28 deep.
Overall length 199. Two-part shell split front/back around the perimeter, joined by
4 × M2 screws into heat-set inserts (2 in the head at x = ±35 on the head centre line,
2 in the handle at y = 125, x = ±12).

Front face (head): flat to ±0.2 mm for the touch ring. Display window Ø33, centred 42
below the top. 0.6-deep pocket Ø66.5 around it for the SoftPot ring (OD 65.7).
Tail slot 12 × 1.6 at 6 o'clock, just outside the ring. Never bend the ring tail sharply
at the ring.
Front face (handle): three Ø12.6 holes on the centre line at y = 101, 120, 139
(red, yellow, green caps, protruding 2.5). Caps printed in translucent grey, about 1 mm
thick on top; a colored LED under each lights it. Black baffles around each switch stop
light bleeding into the next cap.
Back of head: Ø16 hole at y = 73 for a red panel-mount button (index-finger trigger),
wall ≤ 4 locally.
Bottom end: one USB-C opening 9.5 × 4 with a 1 mm chamfer (the ESP32 Lite charges and
flashes through it). No power switch: the remote deep-sleeps.
Lanyard slot 6 × 6 near the bottom of the back.

Inside: battery bay 61 × 37 × 10.5 behind the display in the head; trigger body ≤ 20 deep
below it. Handle front half: button perfboard 30 × 60 at y = 90–150, with the 3.3 V and
GND strip. Handle back half: AITRIP ESP32 Lite (≈ 50 × 25.4 × 8, no headers) at
y = 147–197, USB-C and battery socket at the bottom end; Ø10 coin vibration motor glued to
the back wall at y = 120. Sense board ≈ 25 × 35 (dividers, motor driver, display switch)
in the back half at y = 100–145. Short wires from the USB 5 V line and the battery + pin
to it; no other enclosure change.

Walls 2.0. PETG preferred (tough, slight flex). Print the front shell face-down for a flat
ring surface.

Measure before final CAD: SoftPot inner hole and tail length; GC9A01 module outline and
header side; red button hole, bezel and depth; actual LiPo size; ESP32 Lite outline.
```

## Print and assembly notes

- **Split:** front and back shells meet around the perimeter at mid-depth. M2 screws go into heat-set inserts in the front shell's bosses; the inserts would need buying.
- **Material:** PETG, 2.0 mm walls.
- **Ring surface:** print the front shell face-down so the ring sits on a flat, smooth surface. The 0.6 mm pocket protects the ring's edge.
- **Window:** 0.8 mm chamfer. An optional Ø36 clear acrylic lens protects the display; the laser cutter can make it.
- **Caps:** translucent grey; the LEDs give the color. Holes Ø12.6, for 0.3 mm of clearance.
- **Weight:** aim for under 180 g.

## Charging screen

The remote shows its battery like this while plugged in:

![Charging screen at 73%](images/remote-charging.svg) ![Charged screen](images/remote-charged.svg)
