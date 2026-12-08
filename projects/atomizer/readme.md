# Atomizer

Controls ultrasonic mist maker boards from an ESP32, using its own button or the wireless [remote](../atomizer_remote/readme.md).
Two boards wired in parallel act as one: they share the same power and the same trigger.

The board has a separate power input and a push-button trigger.
Each press cycles the board through modes: **Off → On → Timed → Off**.
The board doesn't report which mode it is in, so the firmware works it out:

- **Turning on:** power the board (it always boots in Off), wait for it to settle, then press the trigger 1 time for On or 2 times for Timed.
- **Turning off:** cut the power. This is instant and always leaves the board in a known state.
- **On time:** the controller adds up the time of all runs and remembers it when unpowered.
  Reset it with the remote after refilling.
- **Run-dry protection:** after 90 minutes of on time the mist turns off and stays off until you reset the time.
  Running the discs dry destroys them, and nothing measures the water, so always refill both bottles before resetting.
  If you change the bottles, change `MAX_ON_TIME` in [`crates/atomizer-link`](../../crates/atomizer-link/src/lib.rs) and flash both boards.

All of this logic lives in [`crates/atomizer-logic`](../../crates/atomizer-logic/src/lib.rs) and is unit-tested on the host (`mise run test`).

## Controls

- **Mode button:** steps the target mode Off → On → Timed → Off.
- **Remote:** turns the mist on and off, and shows its status.
- **Serial log:** shows `Target:` and `Board:` messages.

## Wiring

One 5V USB battery powers the ESP32 and the mist boards. An IRF3708 MOSFET switches the mist boards' **ground**.

| ESP32 | Goes to | Notes |
|---|---|---|
| GPIO26 | IRF3708 gate, through a 100Ω resistor | Add a 10k resistor from GPIO26 to GND, so the MOSFET stays off while the ESP32 boots. |
| GPIO27 | 2N7000 gate | Add a 10k resistor from gate to GND, so the transistor stays off while the ESP32 boots. |
| GPIO19 | Mode button, other side to GND | Internal pull-up. |
| GND | Battery black | |
| VIN (5V on some boards) | Battery red | Unplug this wire before connecting the ESP32 to a computer. |

| Mist board | Goes to |
|---|---|
| Red (5V) | Battery red |
| Brown (ground) | IRF3708 drain. The IRF3708 source goes to battery black. |
| Orange (button, signal side) | 2N7000 drain. The source goes to ESP32 GND. |
| Yellow (button, ground side) | Nothing. Tape the end. |

Never connect brown, or the ground side of a button, to the ESP32 or battery ground. The mist would never turn off.

Transistor legs:

- **IRF3708**, label facing you, left to right: gate, drain, source.
  Put in backwards, it never turns on, because the gate and source swap.
  Its metal tab is also the drain, so keep other wires and resistor legs off it.
  It needs no heatsink for two mist boards.
- **2N7000**, flat side facing you, left to right: source, gate, drain.

### Using a relay instead of the MOSFET

A 3V relay module also works without firmware changes, but it clicks every time the mist turns on or off.
Leave out the IRF3708 and its two resistors.

- IN to GPIO26, with the module's jumper on H. VCC to 3V3 and GND to GND.
- COM to battery black, NO to brown.

### Before wiring

1. **Find the button's ground side.** With the power off, it beeps against brown on a multimeter.
   If neither button wire beeps, or both do, the 2N7000 circuit won't work as described.
2. **Check the battery.** Each mist board draws about 300–500 mA at 5V, so use a battery rated for at least 2 A.
   Never power the mist boards from the ESP32's 3.3V pin.
3. **Check the timing.** If presses get missed, increase `press_frames` / `gap_frames` in `main.rs`.
   If the first press after power-on is missed, increase `settle_frames`.
4. **Find out what "Timed" does.** Run the board in mode 2 with a stopwatch.
   Usually it is either an on/off interval or an auto-off timer.
5. **Test without water first.** Check the switching with the mist boards unplugged.

### Two boards in parallel

- Join red to red, brown to brown, and the two signal-side button wires.
- If one board misses a trigger press, the boards get out of step: one mists while the other doesn't.
  Turn the mist off and on again. Cutting the power puts both boards back in Off.

Keep the electronics above the water line, and use drip loops on the cables.

## Simulation

`diagram.json` uses stand-in parts: a blue LED for board power, a yellow LED for the trigger and a green mode button.

- **Interactive (click the button):** open the project in VS Code, `mise run build atomizer`, open `diagram.json`, then run **Wokwi: Start Simulator**.
- **Headless serial output:** `mise run sim atomizer`
- **Scenario test (mode cycle):** `mise run test-sim atomizer`

To check the transistor circuits themselves, sketch them in [Falstad CircuitJS](https://www.falstad.com/circuit/).
Wokwi simulates logic levels, not currents.

## Next steps

- Humidity sensor (DHT22 or SHT31) and a humidistat: on below one level, off above a higher one.
  `Controller::request` already accepts a target mode from any source.
- MQTT control.
- A custom Wokwi chip that behaves like the real board (counts trigger presses, resets when unpowered), replacing the stand-in LEDs.
