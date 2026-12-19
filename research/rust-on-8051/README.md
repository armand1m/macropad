# Rust on the CH552 (8051): a time-boxed experiment

**Question:** can any Rust run on the Push-4's CH552G, and could we "make a rustc 8051
target and contribute it back"?

**Short answer:** Rust functions *can* run on it today through a chain of existing tools.
Two functions ported from `engine.c` gave correct results on a simulated 8051. But the
result is bigger and slower, uses much more of the scarce RAM, and depends on unstable
flags and text rewriting. A real rustc target isn't realistic: it needs an LLVM backend
for the 8051, and none exists. The upstream contributions that *are* within reach are
small: an SDCC bug found along the way, and an SDCC-friendly output mode for llvm-cbe.

## The pipeline

```
Rust (no_std)  --rustc, msp430 target-->  LLVM IR  --llvm-cbe-->  C  --3 rewrites-->  SDCC  -->  8051
```

1. **rustc can't emit 8051 code**, but it can emit LLVM IR for another 16-bit target.
   `msp430-none-elf` has 16-bit pointers and `usize`, like SDCC's 8051 model. It's a tier 3
   target, so `core` has to be built from source: `-Zbuild-std=core`, which needs nightly or
   `RUSTC_BOOTSTRAP=1` on stable (1.92 here), plus the `rust-src` component.
2. **[llvm-cbe](https://github.com/JuliaHubOSS/llvm-cbe)** (built against LLVM 22) turns
   the IR into C. LLVM 22 reads the LLVM 21 IR that Rust 1.92 writes.
3. **Three text rewrites** make the C acceptable to SDCC: `__attribute__((noreturn))` becomes
   `_Noreturn`, `always_inline` becomes `inline`, and every `&((T*)p)[i]` becomes `(T*)p + i`
   to dodge the SDCC bug below.
4. **SDCC 4.6** compiles it next to the real code, and SDCC's `s51` simulator runs it.

`run.py` does all of this and compares against `engine.c`'s own versions (`ref.c`):

```sh
LLVM_CBE=/path/to/llvm-cbe python3 -I research/rust-on-8051/run.py
```

## Results

Ported: `scale8`, `hue_rgb` (the rainbow effect) and `crc16` (the config check), as safe,
idiomatic Rust (slices, iterators, tuples, `[u8; 3]` out-parameter). See `p4rs/src/lib.rs`.

| | Rust via llvm-cbe | engine.c | |
|---|---|---|---|
| `hue_rgb`, 256 hues × 5 brightness levels | 0 wrong of 1,280 | - | correct |
| `crc16`, 275 bytes / `"123456789"` | `0xcd41` / `0x29b1` | `0xcd41` | correct |
| `crc16` time, 275 bytes | 55,542 cycles | 49,561 cycles | **+12%** |
| code size of the three functions | 503 B | 343 B | **+47%** |
| RAM for locals (DSEG + overlay) | 22 B | 6 B | **3.7×** |

The RAM figure matters most. The 8051 has 256 bytes of internal RAM for registers,
variables and the stack. Our firmware leaves 151 bytes for the stack. llvm-cbe gives every
SSA value and PHI node its own C variable, and SDCC's non-reentrant model turns each of
those into a static byte. A whole engine translated this way would not fit.

## What it took, and what blocks going further

- **Shared generics.** `core`'s slice iterator wasn't inlined at first; it became a call
  into `core`, which wouldn't exist on the chip. `-Zshare-generics=no` fixes it. Anything
  that reaches panic formatting (bounds-checked indexing, `unwrap`) would pull in
  `core::fmt`, which is far too large. Code has to be written so panics provably fold away,
  or use nightly's `panic_immediate_abort`.
- **`i32` by default.** `for _ in 0..8` made a 32-bit loop counter, because Rust's default
  integer is `i32`. That's free on a PC and costly on an 8-bit CPU. Every literal has to be
  typed (`0..8u8`).
- **Address spaces.** The 8051 has separate internal RAM, external RAM (`__xdata`), code
  (`__code`) and SFR spaces. LLVM IR from msp430 has one flat space, so every pointer
  becomes SDCC's 3-byte *generic* pointer, which is checked at run time on each access.
  SFRs (GPIO, USB, timers) can't be named from Rust at all; they need C shims.
- **Interrupts, banked registers and `__naked` startup code** have no Rust equivalent on
  this path. The USB stack and the startup hook would stay C.
- **An SDCC bug** (`sdcc-bug/repro.c`). On generic pointers, `*(uint8_t *)(&p[1]) = x`
  stores to the wrong place, while `p[1] = x` and `*(p + 1) = x` are fine. llvm-cbe emits
  the failing form for every store at an offset, so `hue_rgb` came out with only its first
  byte right until the rewrite in step 3. The repro is ten lines of plain C.
- **Unstable flags.** `RUSTC_BOOTSTRAP=1`, `-Zbuild-std` and `-Zshare-generics` are nightly
  features. This could break with any Rust update.

## Could we contribute a rustc 8051 target?

A rustc target sits on an LLVM backend, and LLVM has no MCS-51 backend, upstream or
maintained out of tree. Writing one means instruction selection for an accumulator machine
with several memory spaces, an 8-bit stack in 256 bytes, and register banks. That's months
to years of compiler work, and LLVM would only accept it with long-term maintainers. The
Game Boy project rust-gb shows the scale: it maintains its own forks of both rustc and LLVM
with an SM83 backend. Out of reach for this project.

What *is* within reach, each small and useful on its own:

1. **Report the SDCC bug** with `sdcc-bug/repro.c`. It affects plain C users too. Filed as
   [SDCC bug #4365](https://sourceforge.net/p/sdcc/bugs/4365/) on 2026-12-19.
2. **An SDCC-friendly mode for llvm-cbe:** emit `p + i` rather than `&p[i]`, C11 spellings
   instead of GCC attributes, and fewer temporaries. That would remove the rewrite step and
   help any SDCC target (8051, Z80, STM8, 6502).
3. **Document the recipe** (this directory) for anyone else trying Rust on SDCC targets.

## Recommendation

Keep the on-chip engine in C. Rust already owns everything around it: the language, the
compiler, the format, the flasher and the simulator. If running Rust on the macropad itself
matters, change chips rather than compilers. WCH's own CH32V-series RISC-V parts (CH32V203,
CH32X035; USB, similar price) have a real Rust target with `embassy` support, as does the
RP2040. The config format, the language and `push4` would carry over unchanged. Only
the C engine would be rewritten, in Rust this time.
