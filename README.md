# Push-4 Layers

Layered HID macropad firmware for the Concept & Code **Push-4**, a 4-key USB-C macropad
built around a WCH **CH552G** with one NeoPixel per key. It replaces the stock USB-MIDI
firmware with a USB keyboard and media-key device.

- Keys 1–3 send the current layer's actions; **key 4** switches layers
- All four LEDs show the current layer's color; a held key lights up brighter
- Works on macOS (and anywhere else that supports USB HID) without drivers

## Default layout

| Layer | LED color | Key 1 | Key 2 | Key 3 |
|---|---|---|---|---|
| 0 Media  | blue   | previous track | play/pause | next track |
| 1 Volume | green  | volume down | mute | volume up |
| 2 Edit   | yellow | ⌘C | ⌘V | ⌘Z |
| 3 System | purple | Spotlight (⌘Space) | screenshot (⌘⇧4) | lock screen (⌃⌘Q) |

**Key 4:** tap → next layer. Hold 3 s → USB bootloader for flashing (LEDs go orange).

Edit [`src/keymap.h`](src/keymap.h) to change the layers, actions and colors.

## Hardware

| | |
|---|---|
| MCU | CH552G (U9) |
| Keys | P1.1, P1.7, P1.6, P1.5 (key 1–4), active low |
| NeoPixels | 4× on P3.4, GRB |
| USB ID | 1209:0001 (pid.codes test PID); stock firmware is 1209:CAC1 |

## Build and flash

Requirements (macOS): `brew install sdcc libusb`, then

```sh
python3 -m venv .venv && .venv/bin/pip install ch55xtool pyserial
make          # build build/push4-layers.bin
make flash    # enter the bootloader and flash
```

`make flash` gets the board into the bootloader by itself when it's running the stock
MIDI firmware. When it's running this firmware, hold **key 4 for 3 seconds** when asked.
If nothing else works, hold **key 1 while plugging the board in**.

On Apple-silicon Macs, accept the **"Allow accessory to connect?"** prompt for both the
firmware and the bootloader; until then the device doesn't show up and flashing fails.

## Credits

- USB/HID/NeoPixel framework for the CH55x by Stefan Wagner
  ([wagiminator](https://github.com/wagiminator)), via the `legacy-arduino/macropad-hid-src`
  folder of [concept-code-design/push-n-turn](https://github.com/concept-code-design/push-n-turn).
- Pin map from `include/device_push4.h` in the same repository.
