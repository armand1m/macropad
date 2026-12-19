"""Rust -> LLVM IR -> llvm-cbe -> C -> SDCC -> s51: build, check against engine.c, measure.

  LLVM_CBE=/path/to/llvm-cbe python3 -I research/rust-on-8051/run.py

Builds p4rs/ for msp430 (16-bit pointers) with stable Rust + RUSTC_BOOTSTRAP, turns the
IR into C with llvm-cbe, compiles it with SDCC next to engine.c's own versions (ref.c),
runs both on SDCC's s51 simulator and compares. Outputs go to ./out (git-ignored).
"""

import os
import re
import subprocess
import sys

D = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(D, "out")
CBE = os.environ.get("LLVM_CBE") or sys.exit(
    "set LLVM_CBE to an llvm-cbe binary (github.com/JuliaHubOSS/llvm-cbe, LLVM 22)"
)


def sh(*a, cwd=None, env=None):
    r = subprocess.run(a, cwd=cwd or OUT, capture_output=True, text=True, env=env)
    if r.returncode:
        sys.exit(f"{' '.join(a)}\n{r.stdout}{r.stderr}")
    return r.stdout + r.stderr


os.makedirs(OUT, exist_ok=True)
for f in ("harness.c", "ref.c"):
    open(f"{OUT}/{f}", "w").write(open(f"{D}/{f}").read())
deps = f"{D}/p4rs/target/msp430-none-elf/release/deps"
if os.path.isdir(deps):
    for f in os.listdir(deps):
        if f.endswith(".ll"):
            os.remove(f"{deps}/{f}")
# Cargo skips a crate it considers fresh and wouldn't re-emit the .ll removed above.
os.utime(f"{D}/p4rs/src/lib.rs")
sh(
    "cargo",
    "rustc",
    "-q",
    "--release",
    "--target",
    "msp430-none-elf",
    "-Zbuild-std=core",
    "--",
    "--emit=llvm-ir",
    "-Zshare-generics=no",
    cwd=f"{D}/p4rs",
    env={**os.environ, "RUSTC_BOOTSTRAP": "1"},
)
ll = [f for f in os.listdir(deps) if f.endswith(".ll")][0]
sh(CBE, f"{deps}/{ll}", "-o", "rust_raw.c")
src = open(f"{OUT}/rust_raw.c").read()
# llvm-cbe writes GCC/MSVC spellings; SDCC speaks C11
src = src.replace("__attribute__((noreturn))", "_Noreturn").replace(
    "__attribute__((always_inline)) inline", "inline"
)
# SDCC 4.6.0 miscompiles `*(T*)(&((T*)p)[i])` on generic pointers (repro/): write `(T*)p + i`
src, n = re.subn(r"\(&\(\((\w+\*)\)(\w+)\)\[(\(\(int16_t\)-?\d+\))\]\)", r"(((\1)\2) + \3)", src)
print(f"rewrote {n} indexed address(es)")
open(f"{OUT}/rust.c", "w").write(src)

CF = ["-mmcs51", "--model-small", "--std-c11", "--opt-code-size"]
out = ""
for f in ["harness", "ref", "rust"]:
    out += sh("sdcc", *CF, "-c", f"{f}.c")
out += sh(
    "sdcc",
    *CF,
    "--xram-size",
    "0x400",
    "--code-size",
    "0x3000",
    "harness.rel",
    "ref.rel",
    "rust.rel",
    "-o",
    "t.ihx",
)
warn = [line for line in out.splitlines() if "warning" in line.lower()]


def area(rel, name):
    for line in open(f"{OUT}/{rel}"):
        m = re.match(rf"A {name} size ([0-9A-F]+)", line)
        if m:
            return int(m.group(1), 16)
    return 0


def sym(name):
    for line in open(f"{OUT}/t.map"):
        m = re.match(r"\s*C:\s+([0-9A-F]+)\s+" + re.escape(name) + r"\s", line)
        if m:
            return int(m.group(1), 16)
    sys.exit(f"no {name}")


o = subprocess.run(
    ["s51", "-t", "8052", "t.ihx"],
    cwd=OUT,
    input="step 3000000\ndump xram 0x300 0x30b\nquit\n",
    capture_output=True,
    text=True,
    timeout=600,
).stdout
o = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", o)
m = re.search(r"^0x0300\s+((?:[0-9a-f]{2} ){8})", o, re.M)
m2 = re.search(r"^0x0308\s+((?:[0-9a-f]{2} ){4})", o, re.M)
v = [int(x, 16) for x in (m.group(1) + m2.group(1)).split()]
res = [v[i] | v[i + 1] << 8 for i in range(0, 12, 2)]
# timer 0 counts machine cycles; the CH552 at 16 MHz runs most 8051 instructions in one cycle
# (1T core), the classic 8052 that s51 models in 12 clocks. Report cycles, not microseconds.
print(f"hue_rgb mismatches (256 hues x 5 levels): {res[0]}")
print(
    f'crc16 of 275 bytes: rust {res[1]:#06x}, engine.c {res[2]:#06x}; rust on "123456789": {res[3]:#06x} (want 0x29b1)'
)
print(f"crc16 machine cycles: rust {res[4]}, engine.c {res[5]} ({res[4] / res[5]:.2f}x)")
print(
    f"code size: rust.c {area('rust.rel', 'CSEG')} B (+ scale8 + panic stub), ref.c {area('ref.rel', 'CSEG')} B"
)
print(
    f"data: rust.c DSEG {area('rust.rel', 'DSEG')} B OSEG {area('rust.rel', 'OSEG')} B; ref.c DSEG {area('ref.rel', 'DSEG')} B OSEG {area('ref.rel', 'OSEG')} B"
)
print(f"sdcc warnings: {len(warn)}")
[print("  ", w) for w in warn[:8]]
