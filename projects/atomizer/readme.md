# Atomizer

Controls ultrasonic mist maker boards from an ESP32, using its own button or the wireless [remote](../atomizer_remote/readme.md).
Two boards wired in parallel act as one: they share the same power and the same trigger.

The board has a separate power input and a push-button trigger.
Each press cycles the board through modes: **Off → On → Timed → Off**.
The board doesn't report which mode it is in, so the firmware works it out:

- **Turning on:** power the board (it always boots in Off), wait for it to settle, then press the trigger 1 time for On or 2 times for Timed.
- **Turning off:** cut the power. This is instant and always leaves the board in a known state.
- **Auto-off:** the mist stops after 30 minutes, even if the remote is out of range. Change `MAX_ON_TIME` in `main.rs`.
  Nothing monitors the water level, and running the discs dry destroys them.
  Set `MAX_ON_TIME` shorter than a full tank lasts.

All of this logic lives in [`crates/atomizer-logic`](../../crates/atomizer-logic/src/lib.rs) and is unit-tested on the host (`mise run test`).

## Controls

- **Mode button:** steps the target mode Off → On → Timed → Off.
- **Remote:** turns the mist on and off, and shows its status.
- **Serial log:** shows `Target:` and `Board:` messages.

## Wiring

| ESP32 | Goes to | Notes |
|---|---|---|
| GPIO26 | MOSFET gate (through 100Ω) | Logic-level N-MOSFET (e.g. AO3400) switches the board's **ground**. Add a 10k resistor from gate to GND so the board stays off while the ESP32 boots. |
| GPIO27 | Optocoupler LED anode (through 330Ω) | PC817 or similar. Cathode to GND. The optocoupler's transistor goes across the board's trigger pads. |
| GPIO19 | Mode button, other side to GND | Internal pull-up. |
| GND | Atomizer supply GND | Common ground with the 5V atomizer supply. |

### Before wiring

1. **Measure the trigger pads.** With the board powered, measure the voltage across the button pads and note which pad is +.
   The optocoupler's collector goes to the + pad and its emitter to the other.
   If the transistor is in backwards, presses won't register.
2. **Power the atomizer separately.** It draws about 300–500 mA at 5V.
   Two boards need about 600–1000 mA, so use a supply rated for at least 2 A.
   Give them their own 5V supply and never power them from the ESP32's 3.3V pin.
3. **Check the timing.** If presses get missed, increase `press_frames` / `gap_frames` in `main.rs`.
   If the first press after power-on is missed, increase `settle_frames`.
4. **Find out what "Timed" does.** Run the board in mode 2 with a stopwatch.
   Usually it is either an on/off interval or an auto-off timer.
5. **Test dry first.** Check the power and trigger switching with the disc out of the water, using LEDs or a multimeter, before adding water.

### Two boards in parallel

- Join the two + trigger pads together, and the two other pads together.
- If one board misses a trigger press, the boards get out of step: one mists while the other doesn't.
  Turn the mist off and on again. Cutting the power puts both boards back in Off.

Keep the electronics above the water line, and use drip loops on the cables.

## Simulation

`diagram.json` uses stand-in parts: a blue LED for board power, a yellow LED for the trigger and a green mode button.

- **Interactive (click the button):** open the project in VS Code, `mise run build atomizer`, open `diagram.json`, then run **Wokwi: Start Simulator**.
- **Headless serial output:** `mise run sim atomizer`
- **Scenario test (mode cycle):** `mise run test-sim atomizer`

To check the MOSFET and optocoupler circuit itself, sketch it in [Falstad CircuitJS](https://www.falstad.com/circuit/).
Wokwi simulates logic levels, not currents.

## Next steps

- Humidity sensor (DHT22 or SHT31) and a humidistat: on below one level, off above a higher one.
  `Controller::request` already accepts a target mode from any source.
- MQTT control.
- A custom Wokwi chip that behaves like the real board (counts trigger presses, resets when unpowered), replacing the stand-in LEDs.
