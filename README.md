# AJAZZ AK820 Max — Rust Linux driver & configurator

Native Rust port of the reverse-engineered AJAZZ AK820 Windows driver for
Fedora/Linux. Includes a CLI (`ajazz-ak820`) and a GTK4/libadwaita GUI
(`ajazz-ak820-gui`).

Supports two protocols:

| Device | Protocol | Capabilities |
|--------|----------|--------------|
| `0c45:1007`, `320f:505b` (AJAZZ AK820 EVision V2) | HID report ID 4, 64-byte packets | Effects, per-key RGB, live stream, backup/restore, keymap |
| `258a:013b` (Sino Wealth / BY Tech 80%) | HID feature reports `0x0A`/`0x0B` | Lighting modes, speed, brightness, Game Mode mask |

The connected `258a:013b` keyboard is supported by the Rust build; the earlier
Python prototype only spoke EVision V2, so it could not control it.

## Build

```sh
cargo build --release
```

Binaries:

- `target/release/ajazz-ak820` — CLI
- `target/release/ajazz-ak820-gui` — GTK4 GUI

Requirements: Rust toolchain, GTK4 + libadwaita development libraries (already
present on this Fedora install).

## Permissions (one-time, needs root)

Install the udev rules for all supported USB IDs:

```sh
sudo ./scripts/install-udev.sh
```

Then unplug/replug the keyboard (or re-login). Alternatively pass an explicit
node with `--path /dev/hidrawN` while running with sufficient permissions.

## Desktop shortcut

```sh
./scripts/install-desktop-entry.sh
```

Installs **AJAZZ AK820 Max** into the application menu (search `AJAZZ`,
`AK820`, or `RGB`). It points to this project's release GUI binary.

## CLI usage

```sh
./target/release/ajazz-ak820 devices [--all]
./target/release/ajazz-ak820 info
./target/release/ajazz-ak820 effects
./target/release/ajazz-ak820 keys

# EVision V2 persistent effect
./target/release/ajazz-ak820 effect wave --brightness 2 --speed 3 --color ff8800

# Sino Wealth 258a:013b (speed and brightness are 1..5)
./target/release/ajazz-ak820 effect wave 4 5
./target/release/ajazz-ak820 effect breathing --speed 3 --brightness 4

# EVision per-key RGB / backup / keymap / live stream
./target/release/ajazz-ak820 custom show --nonzero
./target/release/ajazz-ak820 custom set W=ff0000 A=00ff00 S=0000ff
./target/release/ajazz-ak820 custom fill 202020
./target/release/ajazz-ak820 backup state.json
./target/release/ajazz-ak820 restore state.json
./target/release/ajazz-ak820 keymap
./target/release/ajazz-ak820 stream --fill 000000
```

Global options: `--path /dev/hidrawN`, `--vid HEX --pid HEX`, `--verbose`,
`--json`.

## GUI

```sh
./target/release/ajazz-ak820-gui
```

For EVision V2 keyboards the GUI provides effect controls, an interactive
82-key painting canvas, custom groups, live preview, backup/restore, and
readback-verified writes. For `258a:013b` it exposes mode, speed and brightness
controls.

## Safety notes

- EVision writes are verified by reading back the changed config/custom area.
- Sino Wealth `0x0A`/`0x0B` writes erase a flash sector on the MCU; the driver
  applies one setting per click and never streams them in a loop.
- Keymap/macro/firmware writes are intentionally not implemented.
- EVision `audio_wave` and `capture` modes are listed but host-side audio/screen
  processing is not implemented.

## Tests

```sh
cargo test
```

## License

MIT. Protocol details and layout geometry were cross-checked against
`evision-rgb` (MIT) and the `258a:013b` firmware analysis/`kb-rgb` reference.
The vendor Windows binary is not included or redistributed.
