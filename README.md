# Push-4

Firmware and tooling for the Concept & Code **Push-4**, a 4-key macropad with 4 RGB LEDs
and a CH552G (8051) microcontroller.

**Website:** [armand1m.github.io/macropad](https://armand1m.github.io/macropad/) — an
interactive tour of the language, editor setup, the CLI, installation and flashing.

You describe the macropad in one `.p4` file: layers, colours, LED effects and what each
key does. `push4` compiles it and uploads it over USB in a second, with no reflashing.

## Install

One installer downloads the release for your laptop, checks its SHA-256 against the
release's `SHA256SUMS`, and installs both `push4` and the `p4-lsp` language server. It
needs no sudo; the default destination is `~/.local/bin` (or
`%LOCALAPPDATA%\Programs\push4\bin` on Windows).

```sh
# macOS or Linux
curl -fsSL https://github.com/armand1m/macropad/releases/latest/download/install.sh | sh

# Windows (PowerShell)
powershell -ExecutionPolicy Bypass -c "irm https://github.com/armand1m/macropad/releases/latest/download/install.ps1 | iex"
```

Pass `--version v0.1.0` or `--install-dir DIR` to pin a release or choose a folder. The
archive covers macOS (Apple Silicon, Intel), Linux x86_64/arm64 (glibc) and Windows x64;
the script prints a PATH hint if needed. Prebuilt binaries, `push4-firmware.bin` and the
VS Code extension (`p4-vscode.vsix`) are attached to
[Releases](https://github.com/armand1m/macropad/releases/latest).

From a source checkout (needs Rust; on Linux also `libudev-dev` and `pkg-config`):

```sh
git clone https://github.com/armand1m/macropad.git
cd macropad
cargo install --locked --path crates/p4-cli
cargo install --locked --path crates/p4-lsp
```

Then the everyday loop:

```sh
push4 check  layout.p4          # find mistakes, with the exact line and a suggestion
push4 sim    layout.p4          # try it in the terminal on the real engine, no macropad needed
push4 upload layout.p4          # try it live (RAM only: unplugging undoes it)
push4 upload layout.p4 --save   # RAM, then keep it in config flash (asks before writing)
```

`make -C firmware` builds the on-chip image (SDCC 4.6.0); `make check` runs everything
that needs no board.

## The `.p4` language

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

Keys are `k1` to `k4`, left to right. `#` starts a comment. Everything except at least one
`layer` is optional. [`examples/default.p4`](examples/default.p4) is the built-in layout
and [`examples/demo.p4`](examples/demo.p4) tours every feature.

### Actions

| Write | Does |
|---|---|
| `cmd+shift+4`, `ctrl+alt+delete`, `f13`, `enter` | a shortcut, held while the key is held |
| `media play_pause` | a media key: `play_pause` `next` `prev` `stop` `mute` `volume_up` `volume_down` `brightness_up` `brightness_down` `fast_forward` `rewind` `eject`, or a usage like `media 0x00cd` |
| `mouse click left` | a mouse button (`left` `right` `middle`), held while the key is held |
| `mouse move 0,-6`, `mouse scroll -2` | move or scroll once; add `repeat 10ms` to keep going while held |
| `type "hello\n"` | type text (ASCII, US layout, up to 255 characters) |
| `{ ... }` or `macro { ... }` | a macro: the actions in order. Shortcuts and clicks become taps |
| `wait 300ms` | pause inside a macro (any multiple of 5 ms) |
| `keydown shift`, `keyup shift` | press or release without the other half, in macros |
| `layer next`, `layer prev` | cycle layers |
| `layer to edit`, `layer toggle edit` | jump to a layer; toggle it on and off |
| `layer while fn` | that layer only while the key is held |
| `bootloader` | reboot into the USB bootloader |
| `none` | nothing |

`tap ACTION | hold ACTION` gives a key two actions. A press shorter than `tapping_term`
is a tap. Longer, the hold action starts, and releasing the key cancels it if it's still
running (that's how "hold 3 s for the bootloader" stays safe).

Modifiers are `cmd` `ctrl` `alt` (or `opt`) `shift`, plus `rcmd` `rctrl` `ralt` `rshift`.
Keys are letters, digits, `f1`-`f24`, `enter` `esc` `backspace` `tab` `space` `minus`
`equal` `lbracket` `rbracket` `backslash` `semicolon` `quote` `grave` `comma` `period`
`slash` `capslock` `insert` `delete` `home` `end` `pageup` `pagedown` `up` `down`
`left` `right` `printscreen` `scrolllock` `pause`.

### LEDs

Each layer has a `color`, an `idle` effect for its resting glow and a `press` effect
drawn on top when a key goes down.

| Idle | |
|---|---|
| `solid` / `solid(COLOR)` | steady colour (the layer's by default) |
| `breathe(3s)` / `breathe(3s, COLOR)` | slow swell, period 100 ms to 25.5 s |
| `rainbow(SPEED, BRIGHTNESS)` | hues walk across the keys; speed 1-255 (16 is about 5 s a cycle) |
| `gradient(COLOR)` | the layer colour blending into COLOR across the keys |
| `off` | dark until pressed |

| Press | |
|---|---|
| `flash(150ms)` / `flash(150ms, COLOR)` | full colour for the duration |
| `fade(300ms)` | jumps to full and fades back to idle |
| `ripple(400ms, white)` | spreads to the neighbouring keys, dimmer with distance |
| `none` | no press effect |

Colours are `#rrggbb`, a `palette` name, `white`, `black`, `layer` (the layer's own
colour), `dim(COLOR)` (one sixth as bright) or `dim(COLOR, 30%)`. Without `idle` and
`press`, a layer gets `solid(dim(layer))` and `fade(300ms)`.

### Limits

A config holds up to 16 layers and 8 combos in 508 bytes. Identical actions are stored
once, so the four-layer default takes 275. The compiler checks every limit and reports
the line that broke it.

## Simulator

`push4 sim layout.p4` runs your config on the firmware's own engine code (`engine.c`,
compiled for your computer), so what you see is what the chip does: the LEDs animate in
the terminal and a log shows what the computer would receive. Press 1-4 for the keys.
Terminals that report key releases (kitty, WezTerm, Ghostty) let you hold keys for
real. Elsewhere 1-4 tap and shift+1-4 toggle a hold. `r` reloads the file after an edit.

`--script` prints a timeline instead, handy for checking timing:

```
$ push4 sim examples/demo.p4 --script "tap 4; hold 1 400ms; tap 1+3"
   start  layer 0 (media)   ...
    20ms  tap k4
          layer → 1 (typing)  (+55ms)
   170ms  hold k1 400ms
          key shift  (+300ms)
          keys up  (+405ms)
   670ms  tap k1+k3
          media mute  (+10ms)
          media up  (+55ms)
```

Steps are `tap K`, `hold K 300ms`, `press K`, `release K` and `wait 1s`, where `K` is
1-4 or a chord like `1+3`. Here `key shift` comes at +300 ms rather than at the 250 ms
tapping term: key 1 is part of a combo, so the engine first waits the 50 ms combo window.

## Editor support

`p4-lsp` is a real language server built on the same compiler as `push4 check`. It gives
editors compiler diagnostics with the compiler's own suggestions, context-aware
completion with documentation and snippets, hover docs, an outline and folding. The
release installer puts it next to `push4`; editors start it with `p4-lsp --stdio`.
Step-by-step setup, kept up to date with the release, is on the
[website](https://armand1m.github.io/macropad/#editors).

- **VS Code:** install the released `p4-vscode.vsix` (Extensions → … → Install from
  VSIX, or `code --install-extension p4-vscode.vsix`). The source lives in
  `editors/vscode/`. If `p4-lsp` is not on `PATH` or in an installer directory, set
  `p4.lsp.path` and run **Push-4: Restart Language Server**. Completion, hover and
  diagnostics are powered by `p4-lsp`; grammar coverage is checked by a test.
- **Neovim (0.11+):** add `editors/vim/` to `runtimepath` for syntax, indentation and
  colour swatches, then enable `p4-lsp` and point `omnifunc` at
  `v:lua.vim.lsp.omnifunc`:

  ```lua
  vim.lsp.config("p4_lsp", {
    cmd = { "p4-lsp", "--stdio" },
    filetypes = { "p4" },
    root_markers = { ".git" },
  })
  vim.lsp.enable("p4_lsp")
  vim.api.nvim_create_autocmd("LspAttach", {
    callback = function(args)
      vim.bo[args.buf].omnifunc = "v:lua.vim.lsp.omnifunc"
    end,
  })
  ```
- **Vim:** `editors/vim/` adds syntax highlighting, each `#rrggbb` drawn in its own
  colour, `#` comments and indentation. With vim-plug:

  ```vim
  Plug 'armand1m/macropad', { 'rtp': 'editors/vim' }
  ```

  or without a plugin manager, `set runtimepath+=/path/to/macropad/editors/vim` before
  `filetype plugin indent on`. Set `let g:p4_color_swatches = 0` to turn the swatches off.
  `p4-lsp --stdio` works with coc.nvim, vim-lsp or any other LSP client for filetype `p4`.

A test fails if the language gains a word that the Vim syntax, the VS Code grammar or
the completion/hover documentation doesn't know. `p4-lang` also tests that every complete
`.p4` example on the site compiles and that its local links resolve.

## Flash wear

The CH552's program flash is rated for only about **200 writes**. So:

- `push4 upload` puts a config in RAM. It's unlimited, instant, and unplugging undoes it.
  Nothing is written to flash and nothing is asked.
- `push4 save` (or `upload --save`) writes the live config to the next of 4 config-flash
  slots, for about 800 saves in total. Before writing, it prints what will be written,
  which region it lives in, the wear cost and the RAM-only alternative, then asks for
  confirmation (default: no). A save identical to the stored one is skipped. A failed
  save reports what went wrong, and the previous config stays in use.
- `push4 flash-firmware` updates the engine. It explains first that it will erase only
  the 12 KB code area, use one code-flash program cycle from a rated ~200, and keep saved
  configs and the bootloader. It asks for confirmation, then reboots the board into its
  bootloader, erases, writes, verifies and restarts. `--verify-only` checks what the board
  runs without writing (and never prompts).
- `--yes` accepts a flash warning without asking, for scripts. Without a terminal and
  without `--yes`, `push4` refuses to write flash instead of hanging or guessing; nothing
  is written.

## Layout of this repository

| | |
|---|---|
| `crates/p4-lang` | the `.p4` language: lexer, parser, checker, compiler, error rendering, language docs and editor intelligence |
| `crates/p4-blob` | the binary config format, shared with the firmware: it generates `firmware/src/blob_format.h` |
| `crates/p4-sim` | the firmware's `engine.c` compiled for the host, with its hardware hooks in Rust |
| `crates/p4-cli` | `push4`: check, sim, build, upload, save, flash-firmware, and more |
| `crates/p4-lsp` | `p4-lsp`: the language server (stdio LSP) used by VS Code, Neovim, Vim and other editors |
| `firmware/` | the C engine running on the chip (SDCC): keys, tap-hold, combos, macros, LEDs, USB |
| `examples/` | `default.p4` (compiled into the firmware as its fallback) and `demo.p4` |
| `editors/vim/` | `.p4` syntax highlighting, colour swatches and indentation for Vim and Neovim |
| `editors/vscode/` | the VS Code extension: grammar, language configuration and the `p4-lsp` client |
| `docs/` | the static website published to GitHub Pages (`index.html` and the deeper `how-it-works.html` explainer) |
| `install.sh`, `install.ps1` | release installers for macOS/Linux and Windows; checksum-verified, no sudo |
| `research/rust-on-8051/` | an experiment running Rust on the chip itself, and its findings |

The chip is an 8051, which Rust can't target, so the code on the chip is C and everything
around it is Rust. The Rust side generates the C header and the built-in config
(`cargo run -p p4-lang --bin gen-header`), so the two can't drift apart.

## Development

```sh
make check                      # lint + test: everything that needs no board
make fmt                        # format Rust, C and Python
make -C firmware                # build the firmware (needs `brew install sdcc`)
make -C firmware flash          # update it (= push4 flash-firmware): writes and verifies, keeps saved configs
```

`make test` runs the Rust tests, the C engine on the host (`firmware/test/engine_test.c`)
and checks on the compiled 8051 firmware in SDCC's `s51` simulator
(`firmware/test/check_firmware.py`). Each bug found on the real chip has a test that fails
if it comes back.

`make lint` checks formatting and lints without changing anything: rustfmt and clippy
(warnings are errors), clang-format on the C we wrote (the vendored CH55x files keep
upstream's layout), and ruff on the Python. clang-format and ruff run through
[uv](https://docs.astral.sh/uv/)'s `uvx` at pinned versions, so nothing else needs
installing. The firmware builds with no warnings, and SDCC treats any new one as an error.

**CI** (`.github/workflows/ci.yml`) runs `make check` on every push and pull request,
with SDCC 4.6.0 pinned by checksum (`tools/install-sdcc.sh`) and Rust pinned by
`rust-toolchain.toml`. On a pull request it also builds the firmware at the merge base
and comments the change in flash, RAM and stack headroom, by module and by function
(`tools/firmware_size.py`). Run the comparison locally with:

```sh
python3 tools/firmware_size.py measure firmware/build > head.json
python3 tools/firmware_size.py compare base.json head.json
```

`push4 flash-firmware` speaks WCH's bootloader protocol itself (over `nusb`, no libusb).
It erases only the 12 KB code area, so saved configs survive. `--verify-only` checks
what the board runs without writing anything. Its packets are pinned to
[ch55xtool](https://github.com/MarsTechHAN/ch552tool)'s by test vectors that
`tools/wch_vectors.py` generates from ch55xtool's own code. That script is the only
thing that still needs Python and ch55xtool, and only to regenerate the vectors.

**Releases:** pushing a `vX.Y.Z` tag runs `.github/workflows/release.yml`, which runs
`make check`, builds the firmware with pinned SDCC, builds `push4` and `p4-lsp` for five
targets, packages the VS Code extension, exercises both installers against a local
release fixture, and publishes one GitHub Release with stable asset names and
`SHA256SUMS`. A manual **Release** workflow run is a dry run that publishes nothing.
The tag must match the workspace version, `editors/vscode/package.json` and `Cargo.lock`
(`tools/check-version.py`). See [RELEASING.md](RELEASING.md) for the exact steps.

**Website:** `.github/workflows/pages.yml` deploys `docs/` to GitHub Pages on pushes to
`main`. The site is plain HTML, CSS and JavaScript with self-hosted fonts; no build step
is needed. Preview it locally with `python3 -m http.server -d docs 8000`.

**Recovery:** hold key 1 while plugging the board in to start the bootloader, whatever the
firmware is doing. On macOS, accept the "Allow accessory to connect?" prompt when it
appears. Until you do, macOS hides the device completely.

## Credits

The USB, LED and delay code comes from Stefan Wagner's CH55x projects
(github.com/wagiminator), via Concept & Code's
[push-n-turn](https://github.com/concept-code-design/push-n-turn), which also supplied
the Push-4 pin map.
