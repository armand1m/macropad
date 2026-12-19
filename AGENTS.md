# AGENTS.md

Notes for coding agents working on this repository. Read `README.md` for what the project
is and how to use it. This file holds what isn't obvious from the code: hard limits, facts
verified on the real chip, decisions already made, and traps that have cost time before.

## The one rule: flash writes are scarce

The CH552's program flash is rated for **about 200 write cycles** (CH552DS1 §6.2). About 11
have been used (as of 2026-12-19). Every firmware update costs one, and so does every
`push4 save`, spread over 4 config slots.

- **Never flash to "try something".** Prove changes first with `make check`, `push4 sim`
  and the `s51` simulator (below), and flash only to ship a finished, tested change.
  Batch firmware changes into one release. Tell the user before flashing.
- `push4 flash-firmware --verify-only` checks what the board runs **without writing**.
- `push4 update` replaces only the CLI and language server. Never make it, or anything
  else automatic, flash the board.
- Config changes go to RAM (`push4 upload`): unlimited, no wear. Never make anything
  save to flash automatically or on every edit. `push4 save` stays an explicit step.
- Reading flash costs nothing; only writes wear it.

## Architecture in one paragraph

A `.p4` file (`crates/p4-lang`) compiles to a versioned binary config blob
(`crates/p4-blob`). `push4` (`crates/p4-cli`) uploads it over a vendor HID interface
(64-byte feature reports) into RAM on the chip. There, a fixed C engine
(`firmware/src/engine.c`) interprets it every 5 ms tick. The chip is an 8051 that Rust
can't target, so the engine is C (SDCC) and everything else is Rust.
`research/rust-on-8051/` explains why and what it would take. `p4-lsp` (`crates/p4-lsp`)
is a stdio language server over the same `p4-lang` compiler; editors are clients, with
the VS Code extension in `editors/vscode/` and runtime files for Vim/Neovim in
`editors/vim/`. The static site is `docs/` (landing page plus the interactive
`how-it-works.html`); releases and Pages are driven by `.github/workflows/release.yml`
and `pages.yml`.

## Generated files and sources of truth

- `examples/default.p4` **is** the built-in default config, and `examples/demo.p4` is the
  demo. Edit those, never their generated forms.
- `firmware/src/blob_format.h`, `firmware/src/default_blob.c` and `firmware/test/demo_blob.c`
  are generated: run `cargo run -p p4-lang --bin gen-header`. A test fails when they're stale.
- The blob format is defined once, in `crates/p4-blob`. Changing it means bumping
  `p4_blob::VERSION` (`BLOB_VERSION` in C), regenerating, and updating `engine.c`.
- A test compiles every ```` ```p4 ```` block in `README.md`, so documentation examples must compile.
- On the website, complete configs are marked `data-p4-example`: a test compiles each
  one and checks that local links, anchors and assets resolve. Snapshot examples
  (snippets) are not full configs and must not be marked complete.
- Language words are documented in `crates/p4-lang/src/docs.rs`; completion, hover and
  the LSP read those entries. Tests require every word the parser knows to appear there,
  in `editors/vim/syntax/p4.vim` and in `editors/vscode/syntaxes/p4.tmLanguage.json`.
- Versions, `CHANGELOG.md` and the "What's new" block of `docs/index.html` are written
  by the Release workflow (`tools/release.py`) on every merge to `main`. Don't bump
  versions or add changelog sections by hand; a test checks the site block matches the
  newest changelog section.
- The 275 bytes of the shipped default config are pinned by a golden test
  (`default_p4_compiles_to_the_shipped_bytes`). Changing the default layout or the
  encoder means deliberately updating it.

## Commands

```sh
make check                                  # lint + test, needs no board: run before every commit
make fmt                                    # rustfmt, clang-format, ruff (pinned, via uvx)
make -C firmware                            # build; prints flash use (limit 12,288 B)
cargo run -q -p p4-cli -- sim FILE.p4 --script "tap 4; hold 1 400ms"   # engine timeline, no board
cargo run -q -p p4-cli -- check|upload|info|read|save ...
cargo run -q -p p4-lsp                      # language server on stdio (also: cargo test -p p4-lsp)
make -C firmware flash                      # = push4 flash-firmware: a flash write, see above
(cd editors/vscode && npm ci && npm run typecheck && npm run build && npm run package)
python3 -m http.server -d docs 8000         # preview the site locally
python3 tools/release.py plan               # the version the next merge would release
```

Every flash-writing command (`upload --save`, `save`, `flash-firmware` without
`--verify-only`) prints a warning and asks for confirmation first. `--yes` skips the
prompt for scripts; a non-interactive shell without `--yes` refuses before touching the
board. Keep it that way: tests cover the warnings and prompt logic, and flash writes
must never happen before confirmation. `RELEASING.md` documents releases and installers;
the installers live at `install.sh` / `install.ps1` and are tested by the Release dry run.

CI runs the same `make check` on every push and PR, and comments firmware size deltas on
PRs (`tools/firmware_size.py`). Its SDCC (4.6.0) and Rust (1.92.0) are pinned; sizes are
only comparable between builds from the same SDCC, so bump `tools/install-sdcc.sh` and the
local compiler together.

`make test` runs: Rust tests (language, format, flasher against a fake bootloader, simulator),
the C engine on the host (`firmware/test/engine_test.c`), and `firmware/test/check_firmware.py`,
which inspects the compiled 8051 build and runs it in SDCC's `s51` simulator.

## Resource budget (firmware, as of 2026-12-19)

| | used | limit |
|---|---|---|
| program flash | 10,133 B (9,891 B before MIDI) | 12,288 B (code must end below the config slots at 0x3000) |
| external RAM (xdata) | 745 B | 768 B (0x0100-0x03FF; USB buffers are below 0x0100) |
| internal RAM | full | stack has 138 B; `check_firmware.py` requires at least 128 |
| config blob | 275 B (default) | 508 B, 16 layers, 8 combos |

The 508-byte `cfg` buffer in xRAM is deliberate: live uploads run from RAM. Don't "save
RAM" by running the config from flash. That breaks live uploads or keeps the buffer anyway.
Program space is the real constraint for new features.

USB layout: interface 0 is the HID keyboard/consumer/mouse (EP1 IN; keyboard LED
output reports arrive on EP0 and are ignored), interface 1 the vendor config HID (EP3
IN, feature reports on EP0), interfaces 2-3 a send-only USB-MIDI 1.0 function (bulk
EP2 IN, 16 bytes = 4 event packets). `main.c` batches one tick's MIDI messages into one
packet and drops a packet no host has read after 100 ms. `check_firmware.py` walks the
configuration descriptor in the built image; change descriptors only with it passing.

## Chip facts verified on this board

- CH552G at 16 MHz, 5 V (code-flash writes need 5 V). Keys: P1.1, P1.7, P1.6, P1.5 (key 1
  is P1.1). NeoPixels (4) on P3.4, GRB order. Bootloader at 0x3800 (WCH v2.50, USB
  `4348:55e0`), which times out back to the app after about 10 s.
- Flash map: 0x0000-0x2FFF code, 0x3000-0x37FF four 512-byte config slots, 0x3800 bootloader.
  `push4 flash-firmware` erases only the code pages, so **saved configs survive firmware
  updates** (verified).
- Code-flash writes (IAP): `ROM_DATA_L` goes to the **even** address. WCH's examples imply
  the opposite, which swapped every byte pair. Writing over unerased words works.
- WCH bootloader over USB: on macOS it enumerates unconfigured (call `set_configuration`
  before claiming). The `SET_KEY` reply's first byte is the sum of the key it derived.
  `VERIFY` really compares. The final reset command never gets a reply, and that's not an error.
- USB IDs: engine firmware `1209:0001` ("Push-4"), bootloader `4348:55e0`.

## Bugs found only on the chip (each has a regression test)

1. **SDCC overlay sharing.** Functions reachable from the USB interrupt shared overlay RAM
   with the main loop, and the chip crash-looped. The ISR-path files (`usb_handler`,
   `usb_hid`, `proto`) are built with `--nooverlay`, and `check_firmware.py` checks the call graph.
2. **SDCC doesn't clear xRAM.** The startup hook clears it, and it must be named
   `__sdcc_external_startup` (two underscores in C), or it silently isn't linked.
3. **Jumping to the bootloader.** USB must be detached for about 100 ms first, or macOS never
   notices the device left.
4. **Combo keys lost fast taps.** A press and release replayed in the same tick sent the host
   only the release.
5. **Flash byte order** (above). A failed `push4 save` reports the stage, `ROM_STATUS` and the first
   mismatched byte, and `push4 peek 0x3000` dumps raw flash.

When something works in tests but not on the chip, suspect SDCC/8051 specifics first, and
reproduce in `s51` before flashing a fix.

## macOS traps

- **"Allow accessory to connect?"** Every new USB identity (bootloader, new firmware PID)
  is hidden until the user accepts this prompt. "Device not detected" usually means the
  prompt is pending, not a cable problem. While it's pending, `ioreg` shows vendor 0.
- Recovery when nothing responds: hold key 1 while plugging in, which starts the bootloader.

## Tooling traps

- **zsh doesn't word-split `$VAR`.** `sdcc $CF file.c` passes all the flags as one argument
  and fails, sometimes silently when stderr is hidden. Use bash for multi-flag variables, or
  `${=CF}`. A "test result" from a build that never ran is worse than no result.
- **s51 breakpoints** don't fire on a function that is a single `RET`. Run a fixed number of
  steps and read results from xRAM, or time with the 8051's own timer 0 (see
  `research/rust-on-8051/harness.c`).
- macOS has no `timeout` command. Use `perl -e 'alarm N; exec @ARGV' cmd ...`.
- **SDCC 4.6 miscompiles `*(T *)(&p[i])` on generic pointers**, storing to internal RAM.
  Write `p[i]` or `*(p + i)`. Filed upstream as
  [SDCC #4365](https://sourceforge.net/p/sdcc/bugs/4365/).
- On the 8051, Rust-style `int` habits cost: prefer `uint8_t` loop counters and 8-bit maths.
  16-bit and especially 32-bit arithmetic is slow and large under SDCC.

## Writing small code for SDCC (what shrank the firmware by 1 KB)

SDCC's mcs51 port ignores `--opt-code-size`, and it keeps every function, called or not.
Size comes from the shape of the C:

- Reaching struct fields through an xRAM pointer is expensive at every access. Copy hot
  state into a `DATA` (internal RAM) variable or locals, work there, store once
  (`task_run` and `cur`). Internal RAM is scarce: watch the stack check.
- Read a 16-bit xRAM value once into a local rather than repeating the expression.
- `%` or `/` on a value promoted to `int` links SDCC's library routines (over 100 B).
  Use `&` for powers of two, and keep operands `uint8_t`.
- Generic pointers (no `__xdata`/`__code`) call `__gptrget`; merging two loops through
  one can cost more than it saves.
- Measure, don't guess: per-function and per-line sizes come from `build/*.lst`.
- When reworking `engine.c` for size, run the old and new engine on the host over a long
  key script and diff every report and LED frame; behaviour must not change.
- For the USB, store and protocol code, do the same in `s51`: save the old build, then
  call the old and new function (`pc`, a return address pushed above the stack start at
  0x73, a breakpoint on it) with the same inputs and compare SFRs, xRAM and return
  registers. Feed s51 its commands on stdin (with `-C` it runs them before loading the
  image). The CH55x-only `MOVX @DPTR1` in `USB_EP0_copyDescr` doesn't exist in s51:
  patch it to `RET` and compare `pDescr` and lengths instead of bytes.
- What paid off in the 2026-12 pass (-870 B): table-driven USB string descriptors and
  one ENDPOINT_HALT path (-334), checking each flash word as it's written instead of
  re-reading the slot (-206), one copy loop for all of `proto.c` (-41), all idle LED
  effects as one blend per channel (-243), 8-bit `sat_add` and layer offsets (-46).

## Decisions already made (don't relitigate)

- The DSL is a custom language with a hand-written lexer and parser, and errors rendered with
  `ariadne`. Errors must point at the exact span and suggest fixes.
- Live config upload over USB into RAM. Saving to flash is explicit.
- **No `push4 watch` command:** the user declined it.
- The on-chip engine stays C. Rust on the 8051 was explored and rejected (see `research/`).
  On-chip Rust would mean a different MCU (CH32V or RP2040).
- Flashing is pure Rust (`crates/p4-cli/src/wch.rs`, `nusb`). The Python/ch55xtool scripts
  were removed. `tools/wch_vectors.py` only regenerates its test vectors.

## Conventions

- Commits follow [Conventional Commits](https://www.conventionalcommits.org/):
  `type(scope): summary`, in the imperative and lower case, with no trailing period.
  - Types: `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `ci`, `build`, `chore`.
    Size reductions in the firmware are `perf`.
  - Scopes: `firmware`, `lang`, `blob`, `cli`, `sim`, `flasher`, `editor`, `research`,
    `ci`. Leave it out when a change spans several.
  - A change to the blob format or the USB protocol that old firmware or tools can't
    read is breaking: `feat(blob)!:` plus a `BREAKING CHANGE:` footer.
  - The body explains *why*. Examples: `fix(firmware): detach USB before jumping to the
    bootloader`, `perf(firmware): run tasks from internal RAM`.
  - **Commit types are the release process.** Every merge to `main` with a `feat`, `fix`,
    `perf` or breaking commit is published as a release, and each such commit becomes a
    changelog line (`**scope:** summary (#PR)`) on GitHub and the website. Write the
    summary for users. Squash merges count every squashed commit listed in the body;
    a single-commit PR counts its title. Use `docs`, `test`, `ci`, `chore`, `refactor`
    or `build` for changes that shouldn't ship a release. See `RELEASING.md`.
- Keep commits focused, and run `make check` first.
- Formatting: `make fmt`. C formatting covers only our files (`C_SOURCES` in the root
  Makefile). Dense tables and inline `__asm` sit between `// clang-format off` and `on`:
  clang-format can't parse SDCC assembly and mangles it. After formatting C, confirm
  `firmware/build/push4.ihx` is byte-identical to the build before.
- The firmware builds with SDCC `--Werror` and no warnings. Keep it that way.
- A new language word must go into `editors/vim/syntax/p4.vim`, `editors/vscode/syntaxes/p4.tmLanguage.json` and `crates/p4-lang/src/docs.rs` as well; tests enforce all three. Completion and hover live in `crates/p4-lang/src/editor.rs` with tests for each context.
- New behaviour gets a test, and bugs found on hardware get a regression test that fails
  without the fix.
- Prefer checking timing and LED behaviour with `push4 sim --script` before any hardware test.
