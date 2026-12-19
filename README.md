<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/brand/push4-logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/brand/push4-logo-light.svg">
    <img src="docs/assets/brand/push4-logo-light.svg" alt="Push-4 logo: a four-key macropad with four colored LEDs and the tagline 'Four keys. One small language.'" width="660">
  </picture>
</p>

<p align="center">
  <a href="https://armand1m.github.io/macropad/"><strong>Website</strong></a> ·
  <a href="https://armand1m.github.io/macropad/#language"><strong>Language guide</strong></a> ·
  <a href="https://armand1m.github.io/macropad/#editors"><strong>Editor setup</strong></a> ·
  <a href="https://armand1m.github.io/macropad/how-it-works.html"><strong>How it works</strong></a> ·
  <a href="https://github.com/armand1m/macropad/releases/latest"><strong>Releases</strong></a>
</p>

Push-4 is firmware and tools for the Concept & Code Push-4 macropad. The board has 4 keys, 4 RGB LEDs, and a CH552G 8051 microcontroller.

Write one `.p4` file to set the layers, colors, LED effects, and key actions. `push4` compiles the file and sends it to the board over USB. The new layout is live in less than one second. You do not flash the chip to change a layout.

The [website](https://armand1m.github.io/macropad/) has an interactive guide to the language, editor setup, and the flash cycle. Use it to try the engine in your browser before you install the tools.

## Install

Use one installer for macOS, Linux, or Windows. The installer downloads the archive for your computer. It compares the SHA-256 hash with `SHA256SUMS`. Then it installs `push4` and the `p4-lsp` language server.

```sh
# macOS or Linux
curl -fsSL https://github.com/armand1m/macropad/releases/latest/download/install.sh | sh

# Windows (PowerShell)
powershell -ExecutionPolicy Bypass -c "irm https://github.com/armand1m/macropad/releases/latest/download/install.ps1 | iex"
```

The default folder is `~/.local/bin` on macOS and Linux. On Windows, it is `%LOCALAPPDATA%\Programs\push4\bin`. The installer does not use `sudo` or administrator rights. If the folder is not in `PATH`, the installer shows the command to add it.

### Updates

Once a day, `push4` checks for a newer release and shows a one-line notice after the command output. The check runs in the background and never delays a command. It does not run in scripts or CI (if the output is not a terminal, or if `CI` is set). To turn it off, set `PUSH4_NO_UPDATE_CHECK=1`.

```sh
push4 update --check    # Is a newer release available?
push4 update            # Install the newer push4 and p4-lsp in the folder of the current push4
```

`push4 update` downloads the archive for your computer. Before it replaces a file, it compares the SHA-256 hash with the release's `SHA256SUMS`. A mismatch stops the update, and no file changes. `push4 update` does not change the firmware on the board. If the release notes mention firmware, update it separately with `push4 flash-firmware`. That command writes to flash and asks for confirmation. All changes are in [CHANGELOG.md](CHANGELOG.md).

To install a different version on macOS or Linux, add `--version v0.1.0` or `--install-dir DIR` to `install.sh`. On Windows, download `install.ps1` from [Releases](https://github.com/armand1m/macropad/releases/latest) and run it with `-Version v0.1.0` or `-InstallDir DIR`.

Releases include binaries for macOS (Apple Silicon and Intel), Linux (x86_64 and arm64), and Windows x64. Linux binaries need glibc 2.35 or newer and `libudev`. Prebuilt binaries, `push4-firmware.bin`, and the VS Code extension (`p4-vscode.vsix`) are on [Releases](https://github.com/armand1m/macropad/releases/latest).

To build from source, install Rust and clone the repository. On Linux, also install `libudev-dev` and `pkg-config`.

```sh
git clone https://github.com/armand1m/macropad.git
cd macropad
cargo install --locked --path crates/p4-cli
cargo install --locked --path crates/p4-lsp
```

## The layout cycle

Write `layout.p4`, then use this cycle:

```sh
push4 check  layout.p4     # Find errors before you use the board.
push4 sim    layout.p4     # Test the layout on the real engine. No board is necessary.
push4 upload layout.p4     # Make the layout live. This writes RAM only.
push4 save                 # Keep the live layout. This writes config flash.
```

- `push4 check` shows the exact line and a suggestion for each error.
- `push4 sim` runs the firmware `engine.c` on your computer. The terminal shows LED colors and HID reports.
- `push4 upload` sends the compiled config to RAM. You can upload again as often as you want. Unplug the board to remove the layout. Flash gets no writes.
- `push4 save` writes the live layout to one of 4 config-flash slots. The board keeps the layout after a power cycle. `push4` asks for confirmation before it writes.
- `push4 upload layout.p4 --save` runs the upload and the save together. It asks for confirmation one time.

**Layout changes do not flash firmware.** `push4 flash-firmware` is only for engine updates. See [Flash and firmware updates](#flash-and-firmware-updates).

## The .p4 language

```p4
device {
  tapping_term 200ms      # a tap is shorter than this, a hold is longer
  combo_term 50ms         # how close together combo keys must land
  brightness 63%          # 0-255, or a percentage
}

palette { ocean #0050ff  amber #ffc800 }

layer media color ocean idle breathe(3s) press ripple(300ms, white) {
  k1 media prev
  k2 media play_pause
  k3 media next
  k4 tap layer next | hold { wait 3s  bootloader }
}

layer edit color amber idle solid(dim(layer)) press fade(300ms) {
  k1 cmd+c
  k2 cmd+v
  k3 { cmd+a  wait 30ms  cmd+c  type "copied!" }
  k4 layer next
}

combo k1+k3 -> media mute
```

Keys are `k1` to `k4`, from left to right. `#` starts a comment. You must write at least one `layer`. All other blocks are optional. [`examples/default.p4`](examples/default.p4) is the built-in layout. [`examples/demo.p4`](examples/demo.p4) shows all features.

### Actions

| Write | Action |
|---|---|
| `cmd+shift+4`, `ctrl+alt+delete`, `f13`, `enter` | A keyboard shortcut. The board holds the keys while you hold the key. |
| `media play_pause` | A media key. Use one of the names below, or a usage such as `media 0x00cd`. |
| `mouse click left` | A mouse button: `left`, `right`, or `middle`. The board holds it while you hold the key. |
| `mouse move 0,-6`, `mouse scroll -2` | Move or scroll one time. Add `repeat 10ms` to continue while you hold the key. |
| `type "hello\n"` | Type text. Use ASCII and a US keyboard layout. The maximum is 255 characters. |
| `{ ... }` or `macro { ... }` | A macro. The actions run in sequence. Shortcuts and clicks become taps. |
| `wait 300ms` | Pause in a macro. Use a multiple of 5 ms. |
| `keydown shift`, `keyup shift` | Press or release a key without the other action. Use these in macros. |
| `layer next`, `layer prev` | Select the next or previous layer. |
| `layer to edit`, `layer toggle edit` | Go to a layer, or toggle a layer on and off. |
| `layer while fn` | Use a layer only while you hold the key. |
| `bootloader` | Restart into the USB bootloader. |
| `midi note c4`, `midi cc 64 127`, `midi program 5` | Send a MIDI message. Refer to [MIDI](#midi). |
| `none` | Do no action. |

Media names are `play_pause`, `next`, `prev`, `stop`, `eject`, `fast_forward`, `rewind`, `mute`, `volume_up`, `volume_down`, `brightness_up`, and `brightness_down`.

`tap ACTION | hold ACTION` gives one key two actions. A press shorter than `tapping_term` is a tap. A longer press starts the hold action. If you release the key during the hold action, the board cancels the action. This rule makes `hold { wait 3s bootloader }` safe.

Modifiers are `cmd` `ctrl` `alt` (or `opt`) `shift`, plus `rcmd` `rctrl` `ralt` `rshift`. Join modifiers and one key with `+`, for example `cmd+shift+4`.

Keys are letters, digits, and `f1` to `f24`. These are the named keys:

- `enter`, `esc`, `backspace`, `tab`, `space`, `minus`, `equal`, `lbracket`, `rbracket`, `backslash`
- `semicolon`, `quote`, `grave`, `comma`, `period`, `slash`, `capslock`, `insert`, `delete`, `home`
- `end`, `pageup`, `pagedown`, `up`, `down`, `left`, `right`, `printscreen`, `scrolllock`, `pause`

### MIDI

The board is also a USB-MIDI device. Music apps show it as a MIDI input with the name Push-4. A layer of MIDI actions makes the pad a small MIDI controller. This feature needs engine firmware 0.3 or later. `push4 upload` tells you when the board has older firmware. [`examples/midi.p4`](examples/midi.p4) is a complete MIDI layout.

```p4
layer synth color #b400ff {
  k1 midi note c4                    # note on when you press, note off when you release
  k2 midi note e4 velocity 80        # velocity 1 to 127, the default is 100
  k3 tap midi cc 64 127 | hold midi cc 64 0
  k4 midi program 5 channel 2        # channel 1 to 16, the default is 1
}
```

| Write | Message |
|---|---|
| `midi note NOTE` | Note on when you press the key, and note off when you release it. In a macro, or with `repeat`, the note is a tap. |
| `midi cc NUMBER VALUE` | One control change when you press the key. |
| `midi program NUMBER` | One program change when you press the key. |

A note is a number from 0 to 127, or a name. A name is a letter from `a` to `g`, then `s` for sharp or `b` for flat, then the octave. `c4` is middle C (60). Examples are `fs3` and `bb2`. You cannot use `#` for sharp, because `#` starts a comment. Numbers for `cc` and `program` are 0 to 127. Add `channel N` to all messages and `velocity N` to notes.

The board sends the messages of one 5 ms tick in one USB packet, with a maximum of 4 messages. If no app reads MIDI, the board discards the messages after 100 ms. Thus the board does not send old notes when an app starts.

### LEDs

Each layer has a `color`, an `idle` effect, and a `press` effect. The idle effect shows at rest. The press effect draws on top when a key goes down.

| Idle effect | Result |
|---|---|
| `solid`, `solid(COLOR)` | A steady color. The default is the layer color. |
| `breathe(3s)`, `breathe(3s, COLOR)` | A slow swell. The period is 100 ms to 25.5 s. |
| `rainbow(SPEED, BRIGHTNESS)` | Colors move across the keys. Speed is 1 to 255. 16 is about 5 s for one cycle. Brightness is a level or a percentage. |
| `gradient(COLOR)` | The layer color blends into COLOR across the keys. |
| `off` | The LEDs stay dark until you press a key. |

| Press effect | Result |
|---|---|
| `flash(150ms)`, `flash(150ms, COLOR)` | Full color for the set time. |
| `fade(300ms)` | Full color at once, then a fade to idle. |
| `ripple(400ms, white)` | Light spreads to the near keys. Keys that are farther away are dimmer. |
| `none` | No press effect. |

A color can be `#rrggbb`, a palette name, `white`, `black`, `layer`, `dim(COLOR)`, or `dim(COLOR, 30%)`. `dim(COLOR)` divides each channel by six. `layer` is the layer color. You can use it only in effect colors. If a layer has no `idle` or `press`, it uses `solid(dim(layer))` and `fade(300ms)`.

### Limits

A layout can have at most 16 layers and 8 combos. The compiled config uses at most 508 bytes. The compiler stores identical actions one time. The default layout has 4 layers and uses 275 bytes. If a layout breaks a limit, the compiler shows the line that caused the error.

## Flash and firmware updates

WCH rates the CH552 program flash for about **200 write cycles**. `push4` keeps layout changes out of flash. It also asks before each operation that writes flash.

| Goal | Command | Result | Flash cost |
|---|---|---|---|
| Try a layout | `push4 upload layout.p4` | Live at once. Lost when you unplug the board. | None |
| Keep a layout | `push4 save` | The board keeps it after you unplug it. A firmware update does not remove it. | 1 config-slot write (about 800 total) |
| Update the engine | `push4 flash-firmware IMAGE` | Replaces the firmware. Keeps saved layouts. | 1 code-flash program cycle (about 200 total) |

`push4` shows these guardrails before a flash write:

- For `push4 save` and `push4 upload --save`, `push4` shows the save count, the target config-flash slots, and the RAM-only option. The default answer is no.
- For a firmware update, `push4` shows the image size, code-flash range, wear cost, and the data that it keeps. It asks before it restarts the board.
- To accept a warning in a script, add `--yes`. If the shell has no terminal and you do not add `--yes`, `push4` stops with an error and writes nothing.
- `push4` skips a save when the layout matches the stored layout. If a save fails, `push4` reports the cause and keeps the previous layout.

### Update the firmware

Download `push4-firmware.bin` from [Releases](https://github.com/armand1m/macropad/releases/latest). Then run:

```sh
curl -fLO "https://github.com/armand1m/macropad/releases/latest/download/push4-firmware.bin"

# Compare the board with the image. This writes nothing and does not ask for confirmation.
push4 flash-firmware --verify-only push4-firmware.bin

# Read the warning, then type y to write code flash.
push4 flash-firmware push4-firmware.bin
```

`push4 flash-firmware --verify-only` writes nothing. The board still restarts into its bootloader for the comparison.

`push4 flash-firmware` restarts the board into the WCH bootloader. It erases only the 12 KB code area (`0x0000` to `0x2FFF`). It writes the image, verifies it, and restarts the board. The 4 config slots at `0x3000` to `0x37FF` and the bootloader at `0x3800` do not change. Your saved layout survives the update.

If a firmware update fails or the board does not respond, hold **key 1** while you plug in the board. The board starts in the bootloader. Run `push4 flash-firmware` again. On macOS, accept the **“Allow accessory to connect?”** prompt when it appears. macOS hides the board until you accept the prompt.

To build the firmware from source, install SDCC 4.6.0. On macOS, run `brew install sdcc`. Run `make -C firmware`, then run `push4 flash-firmware firmware/build/push4.bin`.

## Editor support

`p4-lsp` is a language server that uses the same compiler as `push4 check`. It supplies diagnostics with compiler suggestions, completion with documentation and snippets, hover text, an outline, and code folding. The installer adds `p4-lsp` with `push4`. Editors start it with `p4-lsp --stdio`. The [website editor guide](https://armand1m.github.io/macropad/#editors) has complete setup steps for each editor.

- **VS Code:** Download `p4-vscode.vsix` from [Releases](https://github.com/armand1m/macropad/releases/latest). Then run `code --install-extension p4-vscode.vsix`. If the extension cannot find `p4-lsp`, set `p4.lsp.path` to its full path. Then run **Push-4: Restart Language Server**. The extension source is in `editors/vscode/`.
- **Neovim:** Add `editors/vim/` to `runtimepath` for syntax, indentation, and color swatches. Use Neovim 0.11 or newer to enable `p4-lsp` with `vim.lsp.enable`. The [website editor guide](https://armand1m.github.io/macropad/#editors) has the complete Lua configuration.
- **Vim:** Add `editors/vim/` to `runtimepath`. With vim-plug, use `Plug 'armand1m/macropad', { 'rtp': 'editors/vim' }`. Use `p4-lsp --stdio` with an LSP client for filetype `p4`, such as coc.nvim or vim-lsp. To disable the color swatches, set `let g:p4_color_swatches = 0`.

Tests check that every language word is in the Vim syntax, the VS Code grammar, and the documentation. Tests also compile each complete `.p4` example on the website and check each local link.

## Simulator

`push4 sim layout.p4` runs the layout on `engine.c`, the same C code as the chip. The terminal shows the LED colors and the HID reports. Press `1` to `4` for the keys. In kitty, WezTerm, and Ghostty, hold a key in a normal way. In other terminals, `1` to `4` taps a key, and `Shift` plus a number toggles a hold. Press `r` to reload the file.

`--script` prints a timeline in place of the interactive view. Steps are `tap K`, `hold K 300ms`, `press K`, `release K`, and `wait 1s`. `K` is `1` to `4`, or a chord such as `1+3`. Here is a shortened example:

```text
$ push4 sim examples/demo.p4 --script "tap 4; hold 1 400ms; tap 1+3"
   start  layer 0 (media)
    20ms  tap k4
          layer → 1 (typing)  (+55ms)
   170ms  hold k1 400ms
          key shift  (+300ms)
   670ms  tap k1+k3
          media mute  (+10ms)
```

## Repository layout

| Path | Contents |
|---|---|
| `crates/p4-lang` | `.p4` lexer, parser, checker, compiler, error renderer, language docs, and editor intelligence |
| `crates/p4-blob` | Binary config format. It generates `firmware/src/blob_format.h`. |
| `crates/p4-sim` | Host build of `engine.c` with Rust hardware hooks. |
| `crates/p4-cli` | `push4`: check, sim, build, upload, save, flash-firmware, and other commands. |
| `crates/p4-lsp` | `p4-lsp`: stdio language server for VS Code, Neovim, Vim, and other editors. |
| `firmware/` | C engine for the chip (SDCC): keys, tap-hold, combos, macros, LEDs, and USB. |
| `examples/` | `default.p4` (the built-in layout) and `demo.p4`. |
| `editors/vim/` | Vim and Neovim syntax, color swatches, and indentation. |
| `editors/vscode/` | VS Code extension: grammar, language configuration, and `p4-lsp` client. |
| `docs/` | Static website for GitHub Pages: `index.html` and the `how-it-works.html` explainer. |
| `docs/assets/brand/` | Light and dark Push-4 logo files. |
| `install.sh`, `install.ps1` | Release installers for macOS/Linux and Windows. They verify SHA-256 and do not use sudo. |
| `research/rust-on-8051/` | Experiment with Rust on the chip, and its findings. |

The chip is an 8051, and Rust cannot target the 8051. For this reason, the firmware is C and the host tools are Rust. The Rust code generates the C header and the built-in layout. A test fails if the generated C files are stale.

## Development

### Tests and lint

```sh
make check                 # Run all lint and test steps that do not need a board.
make fmt                   # Format Rust, C, and Python.
make -C firmware           # Build the firmware. You need SDCC 4.6.0 (on macOS: brew install sdcc).
make -C firmware flash     # Write firmware with push4 flash-firmware. Saved layouts stay.
```

`make test` runs the Rust tests and the host C engine tests (`firmware/test/engine_test.c`). It also runs the 8051 firmware checks in SDCC's `s51` simulator (`firmware/test/check_firmware.py`). Each bug found on the real chip has a regression test.

`make lint` checks format and lints without changes. It runs rustfmt, clippy with warnings as errors, clang-format on our C files, and ruff on Python files. clang-format and ruff use pinned versions through `uvx` from [uv](https://docs.astral.sh/uv/), so you do not need other tools. The firmware build has no warnings. SDCC treats each new warning as an error.

### CI and firmware size

CI (`.github/workflows/ci.yml`) runs `make check` on each push and pull request. `rust-toolchain.toml` pins Rust. `tools/install-sdcc.sh` pins SDCC 4.6.0 with a checksum.

On pull requests, CI also builds the firmware at the merge base. It posts a comment with the change in flash, RAM, and stack headroom. The report groups the change by module and by function (`tools/firmware_size.py`). To run the comparison locally, use:

```sh
python3 tools/firmware_size.py measure firmware/build > head.json
python3 tools/firmware_size.py compare base.json head.json
```

### Releases and website

Releases are automatic. Each push to `main` with a `feat`, `fix`, `perf`, or breaking commit starts a release. `tools/release.py` calculates the next semantic version from the [Conventional Commits](https://www.conventionalcommits.org/) since the last tag. Then `.github/workflows/release.yml` does these steps:

1. It commits the version bump, a new [CHANGELOG.md](CHANGELOG.md) section, and the "What's new" section of the website to `main`.
2. It runs `make check`, builds the firmware with pinned SDCC, builds `push4` and `p4-lsp` for five targets, and packages the VS Code extension.
3. It tests both installers with a local release fixture.
4. It tags the commit and publishes one GitHub Release with the changelog section as notes, fixed asset names, and `SHA256SUMS`.
5. It deploys the website again.

A manual Release run is a dry run: it shows the planned version and notes, and publishes nothing. See [RELEASING.md](RELEASING.md).

`.github/workflows/pages.yml` deploys `docs/` to GitHub Pages after each release and on each push to `main` that changes `docs/`. The site uses plain HTML, CSS, and JavaScript with local fonts. No build step is necessary. To preview the site, run `python3 -m http.server -d docs 8000`.

### Bootloader protocol

`push4 flash-firmware` uses the WCH bootloader protocol directly through `nusb`. It does not use libusb. It erases only the 12 KB code area, so saved layouts survive. Test vectors pin its packets to [ch55xtool](https://github.com/MarsTechHAN/ch552tool). `tools/wch_vectors.py` generates those vectors from the ch55xtool source. You need Python and ch55xtool only when you regenerate the vectors.

## Credits

The USB, LED, and delay code comes from the CH55x projects of Stefan Wagner ([github.com/wagiminator](https://github.com/wagiminator)). It comes to this repository through Concept & Code's [push-n-turn](https://github.com/concept-code-design/push-n-turn). That repository also supplied the Push-4 pin map.
