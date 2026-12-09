# Stoplight controller

Runs a real, mains-powered stoplight from an ESP32.
The stoplight's red, yellow and green lamps are LED modules, each with its own mains driver, so the ESP32 only has to switch each lamp's mains wire on and off.
Three relay modules do that.

It takes commands from its own two buttons and from the handheld [stoplight remote](../stoplight_remote/readme.md) over ESP-NOW.
The design and the decisions behind it are in [docs/stoplight](../../docs/stoplight/readme.md).
Home Assistant comes next (see [Next steps](#next-steps)).

## Modes

The **mode button** steps through the modes. The **action button** does something different in each one.
The remote can do all of this too, and also show a lamp directly.

| Mode | What it does | Action button |
|---|---|---|
| Traffic | Green 5 s, yellow 2 s, red 5 s, repeating | Restart from green |
| Flashing red | Red blinks once a second, like a signal at night | |
| Flashing yellow | Yellow blinks once a second | |
| Countdown | Dark until started. Then green, yellow for the last minute, and blinking red once the 5 minutes are up | Start, or stop |
| Red Light, Green Light | Waits on red. Once started: green for a random 2–8 s, yellow 0.8 s, red for a random 2–5 s, repeating | Start the game, then call red at any moment as referee |
| Manual | Shows one lamp | Next lamp |
| Off | All lamps off | |

The mode logic lives in [`crates/stoplight-logic`](../../crates/stoplight-logic/src/modes.rs) and is unit-tested on the host (`mise run test`).
All timings are in its `Settings`.

Every mode switches the lamps at most a few times a second, which suits mechanical relays.
Relay contacts switching a small LED driver load last millions of operations, so even hours of flashing don't wear them out.
Fast modes such as music-reactive flashing are deliberately left out: they would need solid-state relays.

## Wiring

> [!WARNING]
> The lamp side carries mains voltage (120 V), which can kill.
> Wire it only with the stoplight unplugged, close the housing before plugging it in, and connect the metal housing to the ground wire.
> Keep the mains wiring away from the low-voltage side.

A wiring diagram, breadboard holes and the step-by-step mains install are in [docs/stoplight/wiring.md](../../docs/stoplight/wiring.md).

### Low-voltage side

Breadboard holes assume the 38-pin board with USB at the top: column A on the left, J on the right.

| ESP32 | Hole | Goes to |
|---|---|---|
| GPIO25 | J11 | Red relay IN |
| GPIO26 | J10 | Yellow relay IN |
| GPIO27 | J9 | Green relay IN |
| GPIO19 | A12 | Mode button, other side to GND |
| GPIO18 | A11 | Action button, other side to GND |
| 5 V | J1 | USB charger, and the LM2596 input |
| GND | A13 | Relay GND, LM2596 GND, buttons |

- **Relays:** the 3 V relay modules, with each module's jumper on **H** so a high pin turns the lamp on.
- **Relay power:** an LM2596 set to 3.3 V feeds all three relays' VCC.
  Each relay coil draws about 120 mA, too much to take from the ESP32's own 3.3 V pin when several are on.
  Set the LM2596 with a multimeter before connecting the relays.
- **Power:** a USB charger outside the stoplight, plugged into the same power strip as the stoplight's own cord.
  The only mains wiring inside the housing then goes to the lamps.

### Mains side

1. Mains hot goes through a 2 A fuse to a lever connector that splits it to each relay's **COM** terminal.
2. Each relay's **NO** terminal goes to the hot wire of its lamp's driver.
3. Mains neutral joins all three drivers' neutral wires in one lever connector.
4. Mains ground goes to the metal housing.

## Build, flash and simulate

```sh
mise run build stoplight_controller
mise run flash stoplight_controller
mise run test-sim stoplight_controller   # Wokwi scenario: traffic, flashing red, countdown
```

In `diagram.json`, three LEDs stand in for the relays and their lamps.

## Remote

The controller listens for the [remote](../stoplight_remote/readme.md) over ESP-NOW and broadcasts its status every half second and whenever it changes: mode, lamps, whether a countdown or game is running, and the time left.
The status also names the light ("Stoplight") and lists the modes it can run, the signal modes above, so the remote's menu shows only those.
The remote may also be talking to a [printed lamp](../stoplight_lamp/readme.md). Each command names the light it's for, by an ID taken from the board's MAC address (logged at startup as `Light ID: ...`), and the controller applies only its own, each once, even though the remote repeats a command until a status acknowledges it.
Every board must have the same `PAIR_ID` from [`crates/stoplight-link`](../../crates/stoplight-link/src/lib.rs). It differs from the atomizer's, so the two projects ignore each other.
Commands from the remote show in the serial log as `Remote: ...`.

## Next steps

1. **Home Assistant:** MQTT with discovery, so Home Assistant creates a mode list, lamp switches, timing settings and Start/Stop buttons on its own.
   Status uses then come for free: homelab alerts, do-not-disturb, "OK to wake".
2. **More modes and games:** Pomodoro, turn timer, reaction test, Simon, quiz buzzer, freeze dance with Home Assistant pausing music on red.
   An HC-SR04 could catch players moving during red.
