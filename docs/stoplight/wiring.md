# Stoplight wiring

How to wire the [controller](../../projects/stoplight_controller/readme.md) and the [remote](../../projects/stoplight_remote/readme.md), from a breadboard prototype to the final build.
Breadboard holes are named by column (A–J) and row. Column A is on the left.

> [!WARNING]
> The controller's lamp side carries 120 V mains, which can kill.
> Wire it only with the light unplugged, use parts rated for mains, close the grounded housing before plugging it in, and keep everything low-voltage away from it.

## Build options

| Option | Cost | Good | Downsides | Use it for |
|---|---|---|---|---|
| **Breadboard** | parts on hand | Nothing to solder, easy to change | Loose wires, too big to fit in anything | Testing each part and the firmware |
| **Perfboard and soldered wires** | about $12 for the perfboard kit on the shopping list | No waiting, easy to rework | Hand wiring takes time, joints need strain relief | **The first real build of both** |
| **Custom PCB** (KiCad, then JLCPCB or PCBWay) | about $2 for 5 small boards plus shipping, 1–2 weeks | Shaped to the handle, neat, repeatable | Learning KiCad, and a mistake costs a reorder | A second remote, once the first works |
| Point-to-point, no board | $0 | Quickest | Too fragile in a handheld that gets squeezed and dropped | Not recommended |
| Home-etched PCB | small | Fun | Chemicals, single-sided only | Not recommended; ordering is cheaper |

## Controller

![Controller wiring: the ESP32 drives three relay modules powered at 3.3 V by an LM2596; on the mains side the hot runs through a 2 A fuse to each relay's COM, each NO feeds one lamp, neutrals join, and ground goes to the housing](images/controller-wiring.svg)

### Breadboard

The 38-pin ESP32 with USB at the top, free holes in columns A and J. The relays' mains side stays **disconnected** on the breadboard: listen for the clicks instead.

| From | To |
|---|---|
| **J11** (GPIO25) | Red relay IN |
| **J10** (GPIO26) | Yellow relay IN |
| **J9** (GPIO27) | Green relay IN |
| **A12** (GPIO19) | Mode button; its other side to GND |
| **A11** (GPIO18) | Action button; its other side to GND |
| **J1** (5 V) | LM2596 IN+ |
| **A13** (GND) | GND rail, LM2596 IN−, every relay's GND |
| LM2596 OUT+ (set to 3.3 V with a multimeter first) | Every relay's VCC |

Each relay module's jumper goes on **H**, so a high pin turns its lamp on.

### Final install

1. **Mount** the relay modules on standoffs on an insulating plate (laser-cut acrylic or plywood), with a printed cover over their mains screw terminals.
2. **Low-voltage carrier:** the ESP32 and the LM2596 on a perfboard with screw terminals (from the perfboard kit) for the three relay inputs and the two buttons. Keep it on the opposite side of the housing from the mains wiring.
3. **USB power:** a USB charger outside the light, plugged into the same power strip as its cord. Bring the USB cable in through a grommet, away from the mains side.
4. **Mains, with the light unplugged:**
   1. Cord hot → inline fuse holder (2 A) → a WAGO 221 lever connector that splits it to the three relays' **COM** terminals.
   2. Each relay's **NO** → that lamp driver's hot wire.
   3. Cord neutral and the three drivers' neutral wires → one 5-way WAGO.
   4. Cord ground → the metal housing, with a ring terminal and a star washer.
5. **Strain relief** where the cord enters, so a pull on the cord can't reach the connectors.
6. **Tie everything down** so no wire can drift from one side to the other.

Use **18 AWG wire rated for mains (300 V or more)** on the lamp side, or the light's own wiring. Check any spare cable's jacket for a `300V` or `SJT` marking first: speaker and alarm cable isn't rated for mains, so use it only on the low-voltage side.

## Remote

![Remote wiring: the ESP32 Lite with the touch ring and its resistors, four buttons to 3.3 V, the button LEDs, the motor driver, the battery and USB dividers, and the display with its ground switched by an IRF3708](images/remote-wiring.svg)

Three things in this wiring aren't obvious:

- **Display power.** 7-pin GC9A01 modules have no backlight pin, so the screen would stay lit while the remote sleeps. GPIO17 drives an IRF3708 (100 Ω to its gate, 10k from gate to GND) in the display's ground lead, so the whole display turns off. The firmware powers it before starting it. On a module that does have a `BLK` pin, wire `BLK` to GPIO17 and the display's GND straight to ground instead.
- **Buttons go to 3.3 V,** not GND, using the internal pull-downs. The classic ESP32 can only wake from deep sleep when any of several pins goes *high*.
- **The ring has 1 kΩ at each end** of its track, and 100 kΩ from its wiper to GND. Without the end resistors, a finger at the grounded end would read the same as no touch.

### Option 1: breadboard

![Remote on a breadboard: the ESP32 Lite in columns B to I of rows 1 to 13 with free holes in A and J, rails joined at the bottom, and zones below for the ring, dividers, buttons and LEDs](images/remote-breadboard.svg)

The ESP32 Lite goes with its antenna at the top and USB at the bottom, pins in columns B and I, rows 1–13. If it covers column A or J on your breadboard, use two breadboards side by side.

| Hole | Pin | Goes to |
|---|---|---|
| **J1** | 3.3 V | Right **+** rail. Join the left and right rails at the bottom |
| **A13** | GND | Left **−** rail |
| **A1** | GPIO36 | USB divider (see below) |
| **A4** | GPIO34 | Ring wiper, and 100k to **−** |
| **A5** | GPIO35 | Battery divider: 100k to the battery + tap, 100k to **−** |
| **A6, A7, A8, A9** | GPIO32, 33, 25, 26 | Red, yellow, green buttons and the trigger. Each button's other side to **+** |
| **A10** | GPIO27 | 1k to the 2N2222's base. Its emitter to **−**, collector to the motor, motor's other lead to **+**, diode across the motor |
| **A11** | GPIO14 | 330 Ω to the yellow LED, LED to **−** |
| **J12** | GPIO15 | 330 Ω to the green LED, LED to **−** |
| **J13** | GPIO13 | 330 Ω to the red LED, LED to **−** |
| **J4, J5, J6** | GPIO23, 18, 5 | Display SDA, SCL, CS |
| **J8, J9** | GPIO16, 4 | Display DC, RES |
| **J7** | GPIO17 | 100 Ω to the IRF3708's gate, 10k from the gate to **−**. Its drain to the display's GND, source to **−**. Display VCC to **+** |

On a breadboard:

- **USB sense:** the board has no 5 V pin, so a real USB tap means soldering to the board. Until then, connect A1 to **−** through 100k, and the remote reads "not charging".
- **Battery:** optional. Everything runs from USB.
- **Ring:** use its tail connector with male jumper pins. Never push the tail itself into the breadboard.
- **Room:** the motor driver and display switch fit in the last rows, or on a second breadboard.

### Option 2: perfboard (first final build)

![Suggested perfboard layouts: a button carrier with three switches, their LEDs and 330 ohm resistors and an 8-pin plug, and a small sense board with the ring and divider resistors, the motor driver and the display power switch](images/remote-boards.svg)

Two small boards and a plug for each part in the front shell, so the shells can be opened without cutting a wire:

- **Button carrier** (front of the handle, about 30 × 64 mm): the three switches 19 mm apart, matching the cap holes, each with its LED right beside it and a 330 Ω resistor. A black printed baffle around each switch and LED keeps the light in its own cap.
- **Sense board** (back half, above the ESP32 Lite, about 25 × 35 mm): the ring's three resistors, both 100k/100k dividers, the motor driver, and the IRF3708 laid flat. Short wires go from here to the ESP32 Lite's pads; solder those directly, without headers, to save height.

| Plug | Pins |
|---|---|
| Button carrier, JST-PH 8-pin | 1 3.3 V · 2 GND · 3 red button (32) · 4 yellow button (33) · 5 green button (25) · 6 red LED (13) · 7 yellow LED (14) · 8 green LED (15) |
| Display, 7-pin female header on the module | VCC 3.3 V · GND (to the IRF3708) · SCL 18 · SDA 23 · RES 4 · DC 16 · CS 5 |
| Touch ring, its own tail connector | End A (1k to 3.3 V) · wiper (34, 100k to GND) · end B (1k to GND) |
| Trigger, JST-PH 2-pin | 3.3 V · GPIO26 |
| Motor, JST-PH 2-pin | 3.3 V · 2N2222 collector |
| Battery | The board's own PH 2.0 socket. A tap wire from the socket's + pin goes to the battery divider |
| USB sense | A tap wire from the USB 5 V line (find it with a multimeter: 5 V with USB in, 0 V without) to the USB divider |

**Build and test in this order**, flashing over USB and checking each part before adding the next:

1. Sense board alone: check every resistor with a multimeter.
2. ESP32 Lite wired to the sense board, nothing else: flash it and look for `Remote ready` in the serial log.
3. Display: the home screen appears.
4. Button carrier: presses show in the log as `Request: ...`, and the LEDs glow.
5. Ring: calibrate `start_mv` and `end_mv` as in the remote's readme.
6. Motor: a tick on each press.
7. Battery last, after checking its polarity against the + on the board's socket.

### Option 3: custom PCB (second remote)

One board shaped to the front half of the handle can carry everything from both perfboards. It would have the switch and LED footprints, the resistors, the 2N2222, the display switch, and JST-PH sockets for the display, ring, trigger, motor and ESP32.
Draw it in KiCad and order from JLCPCB or PCBWay: about $2 for five boards plus shipping, 1–2 weeks.
Build the perfboard version first, so the PCB copies a circuit that's known to work.

## Printed lamp (optional second stoplight)

The [printed lamp](../../projects/stoplight_lamp/readme.md#wiring) is all low voltage: a 5 V wall adapter feeds its WS2812B strip and its ESP32, GPIO16 drives the strip through 330 Ω, and one button sits on GPIO19.
The optional INMP441 microphone, for Music party, runs from 3.3 V on GPIO32 (SCK), GPIO25 (WS) and GPIO33 (SD), with L/R to GND.
Its wiring and pixel layout are in its readme.

## Wire and connectors

| Where | Wire | Joins |
|---|---|---|
| Remote signals | 28 AWG silicone, as short as possible | Soldered, with heat shrink on every joint and a dab of hot glue where wires leave a board |
| Remote display | 28 AWG, under 10 cm, a ground wire next to the clock wire | Female header on the module. If the screen shows speckles, change `40.MHz()` to `20.MHz()` in the remote's `main.rs` |
| Remote parts that come apart | 28 AWG | JST-PH plugs, crimped with an IWISS SN-28B (about $20–30) or bought pre-crimped |
| Controller low voltage | 22 AWG solid on the board, 24–28 AWG to the buttons | Screw terminals |
| Controller mains | 18 AWG rated 300 V or more | WAGO 221 lever connectors, inline fuse holder, ring terminal on the ground |

**Already on hand:** the JST-PH, JST-XH and Dupont kits, heat shrink, 28 and 22 AWG wire, M2–M5 screws, a 3D printer and a laser cutter.
**To buy:** the perfboard kit, a crimper or pre-crimped JST-PH wires, and a temperature-controlled soldering iron (such as a Pinecil, about $26–35) if you don't have one.
