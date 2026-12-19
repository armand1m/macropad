"""Checks on the built 8051 firmware that the host engine test cannot make.

    make -C firmware check          (after `make`)

Each check guards a bug that only showed on the real chip:

1. Interrupt safety (static, from SDCC's .asm output). Functions reached from the USB
   interrupt shared SDCC's overlay segment with the engine; an interrupt during
   enumeration overwrote engine locals and the chip crashed into the bootloader.
   Checked: nothing reachable from an interrupt owns overlay RAM, calls a non-reentrant
   library helper, or is also called from the main loop.
2. Startup (simulated in ucsim's s51). SDCC clears iRAM but not xRAM, so after a jump
   from the bootloader every __xdata variable held leftovers. Checked: xRAM filled with
   two different garbage patterns is all zero by main(), and 400 engine ticks run
   from garbage without the CPU sliding into empty flash.
3. Bootloader jump (simulated). The firmware re-attached within a millisecond, so macOS
   never saw it leave. Checked: hal_bootloader turns USB off and waits >= 50 ms before
   reaching the bootloader.
4. Budgets: stack headroom, code and xRAM size.
5. USB descriptors (read from the image): the configuration descriptor is well formed,
   its interfaces and endpoints are the ones the firmware sets up, and the USB-MIDI
   function's class-specific lengths add up. A descriptor a host rejects means a board
   that doesn't enumerate, and fixing it costs a flash write.
"""

import os
import re
import shutil
import subprocess
import sys

BUILD = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "..", "build")
IHX = os.path.join(BUILD, "push4.ihx")
CLOCK = 192e6  # s51 runs a 12-clock 8051; 12 x 16 MHz approximates the CH552
MIN_STACK = 128  # bytes of iRAM stack that must stay free
BOOT_ADDR = 0x3800
EMPTY_FLASH = 0x3000  # config slots: never executed
SFR_UDEV_CTRL, SFR_USB_CTRL = 0xD1, 0xE2
# Library helpers that use only registers, so they are safe from an interrupt.
REENTRANT_LIB = {"__gptrget", "__gptrput", "__sdcc_banked_call", "__sdcc_banked_ret"}

failures = []


def check(name, ok, detail=""):
    print(f"{'ok  ' if ok else 'FAIL'} {name}")
    if not ok:
        failures.append(name)
        if detail:
            print("     " + detail.replace("\n", "\n     "))


# ---- 1. static interrupt-safety checks -------------------------------------------------
def parse_asm():
    """Functions (labels in code areas), their calls, overlay owners, interrupt roots."""
    calls, overlay, roots, defined = {}, {}, set(), set()
    for name in sorted(os.listdir(BUILD)):
        if not name.endswith(".asm"):
            continue
        area, func, osym, vectors = None, None, [], False
        for line in open(os.path.join(BUILD, name)):
            if line.startswith("__interrupt_vect:"):
                vectors = True
            elif re.match(r"^\w+:", line):
                vectors = False
            m = re.match(r"\s*\.area\s+(\w+)", line)
            if m:
                area = m.group(1)
                continue
            label = re.match(r"^(_\w+):", line)
            if label and area == "OSEG":
                osym.append(label.group(1))
            elif label and area == "CSEG":
                func = label.group(1)
                defined.add(func)
                calls.setdefault(func, set())
            call = re.match(r"\s*(?:lcall|ljmp|acall|ajmp)\s+(_\w+)", line)
            if call:
                if area == "CSEG" and func:
                    calls[func].add(call.group(1))
                elif vectors and call.group(1) != "__sdcc_gsinit_startup":
                    roots.add(call.group(1))  # interrupt vector (the reset vector excluded)
        for sym in osym:  # overlay symbols are named _<func>_<local>
            owner = max((f for f in defined if sym.startswith(f + "_")), key=len, default=None)
            if owner:
                overlay.setdefault(owner, []).append(sym)
    return calls, overlay, roots, defined


def reachable(calls, roots):
    seen, todo = set(), list(roots)
    while todo:
        f = todo.pop()
        if f not in seen:
            seen.add(f)
            todo.extend(calls.get(f, ()))
    return seen


def check_interrupts():
    calls, overlay, roots, defined = parse_asm()
    check("found the USB interrupt vector", "_USB_ISR" in roots, f"vector targets: {sorted(roots)}")
    isr = reachable(calls, roots)
    main = reachable(calls, {"_main"})

    owners = {f: overlay[f] for f in isr if f in overlay}
    check(
        "nothing reached from an interrupt uses overlay RAM",
        not owners,
        "\n".join(f"{f}: {', '.join(s)}" for f, s in sorted(owners.items()))
        + "\nbuild its file with --nooverlay (ISR_OBJS in the Makefile)",
    )

    lib = sorted(f for f in isr if f not in defined and f not in REENTRANT_LIB)
    check("no non-reentrant library helper is called from an interrupt", not lib, ", ".join(lib))

    shared = sorted(isr & main - set(roots))
    check(
        "no function is called from both the interrupt and the main loop",
        not shared,
        ", ".join(shared) + "\ntheir static locals would be overwritten mid-call",
    )


# ---- 2/3. simulation -------------------------------------------------------------------
def sym(name):
    for line in open(os.path.join(BUILD, "push4.map")):
        m = re.match(r"\s*C:\s+([0-9A-F]+)\s+" + re.escape(name) + r"\s", line)
        if m:
            return int(m.group(1), 16)
    raise SystemExit(f"symbol {name} not in push4.map")


def s51(commands):
    out = subprocess.run(
        ["s51", "-t", "8052", "-X", f"{CLOCK:g}", IHX],
        input="\n".join(commands + ["quit"]) + "\n",
        capture_output=True,
        text=True,
        timeout=120,
    ).stdout
    out = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", out)
    stops = [int(m.group(1), 16) for m in re.finditer(r"Stop at 0x([0-9a-f]+)", out)]
    ticks = [int(m.group(1)) for m in re.finditer(r"Simulated (\d+) ticks", out)]
    return out, stops, ticks


def xram_dump(out):
    mem = {}
    for m in re.finditer(r"^0x(0[0-3][0-9a-f]{2})\s+((?:[0-9a-f]{2} ){1,8})", out, re.M):
        base = int(m.group(1), 16)
        for i, b in enumerate(m.group(2).split()):
            mem[base + i] = int(b, 16)
    return mem


def sfr(out, addr):
    m = list(re.finditer(rf"^0x{addr:02x}\s+([0-9a-f]{{2}})", out, re.M))
    return int(m[-1].group(1), 16) if m else None


def check_simulation():
    if not shutil.which("s51"):
        check("s51 simulator available (part of SDCC)", False, "install sdcc")
        return
    main, tick, hal_boot = sym("_main"), sym("_engine_tick"), sym("_hal_bootloader")

    dumps = []
    for fill in (0xA5, 0x5A):
        out, _, _ = s51(
            [f"fill xram 0 0x3ff {fill:#x}", f"break {main:#x}", "run", "dump xram 0 0x3ff"]
        )
        dumps.append((fill, xram_dump(out)))
    left = [a for a in range(0x400) if all(d.get(a) == fill for fill, d in dumps)]
    check(
        "startup clears all 1 KB of xRAM before main()",
        len(dumps[0][1]) == 0x400 and not left,
        f"{len(left)} bytes kept the garbage, first at {left[0]:#06x}"
        if left
        else f"read {len(dumps[0][1])} of 1024 bytes",
    )

    out, stops, _ = s51(
        [
            "fill xram 0 0x3ff 0x5a",
            f"break {EMPTY_FLASH:#x}",
            f"break {BOOT_ADDR:#x}",
            f"break {tick:#x} 400",
            "run",
        ]
    )
    check(
        "400 engine ticks from garbage xRAM without crashing",
        stops[-1:] == [tick],
        f"stopped at {[hex(s) for s in stops]}",
    )

    out, stops, ticks = s51(
        [
            f"break {tick:#x} 3",
            "run",
            f"dump sfr {SFR_USB_CTRL:#x} {SFR_USB_CTRL:#x}",
            f"pc {hal_boot:#x}",
            f"break {BOOT_ADDR:#x}",
            "run",
            f"dump sfr {SFR_UDEV_CTRL:#x} {SFR_UDEV_CTRL:#x}",
            f"dump sfr {SFR_USB_CTRL:#x} {SFR_USB_CTRL:#x}",
        ]
    )
    detached_ms = ticks[-1] / CLOCK * 1000 if len(ticks) >= 2 else 0  # s51 times each run
    check(
        "hal_bootloader reaches the bootloader",
        stops[-1:] == [BOOT_ADDR],
        f"stopped at {[hex(s) for s in stops]}",
    )
    check(
        "hal_bootloader turns USB off first",
        sfr(out, SFR_USB_CTRL) == 0 and sfr(out, SFR_UDEV_CTRL) == 0,
        f"USB_CTRL={sfr(out, SFR_USB_CTRL)} UDEV_CTRL={sfr(out, SFR_UDEV_CTRL)}",
    )
    check(
        f"hal_bootloader stays detached >= 50 ms (simulated {detached_ms:.0f} ms)",
        detached_ms >= 50,
    )


# ---- 4. budgets -------------------------------------------------------------------------
def check_budgets():
    mem = open(os.path.join(BUILD, "push4.mem")).read()
    stack = int(re.search(r"with (\d+) bytes available", mem).group(1))
    check(f"stack headroom {stack} B >= {MIN_STACK} B", stack >= MIN_STACK)
    for name in ("EXTERNAL RAM", "ROM/EPROM/FLASH"):
        m = re.search(rf"{re.escape(name)}\s+\S+\s+\S+\s+(\d+)\s+(\d+)", mem)
        check(f"{name.lower()} {m.group(1)} of {m.group(2)} B", int(m.group(1)) <= int(m.group(2)))
    startup = [
        line
        for line in open(os.path.join(BUILD, "push4.map"))
        if "___sdcc_external_startup" in line
    ]
    check(
        "our xRAM-clearing startup hook is the one linked",
        any(line.split()[-1] == "main" for line in startup),
        "".join(startup),
    )


# ---- 5. USB descriptors ----------------------------------------------------------------
def image():
    """The code image as a bytearray, from the Intel HEX file."""
    mem = bytearray(0x3000)
    for line in open(IHX):
        n, addr, kind = int(line[1:3], 16), int(line[3:7], 16), int(line[7:9], 16)
        if kind == 0:
            mem[addr : addr + n] = bytes.fromhex(line[9 : 9 + 2 * n])
    return mem


def check_descriptors():
    mem = image()
    cfg = sym("_CfgDescr")
    total = mem[cfg + 2] | mem[cfg + 3] << 8
    d = mem[cfg : cfg + total]
    descs, i = [], 0
    while i < total and d[i] >= 2:
        descs.append(bytes(d[i : i + d[i]]))
        i += d[i]
    check("configuration descriptor lengths add up to wTotalLength", i == total, f"{i} != {total}")
    itfs = [x for x in descs if x[1] == 4]
    eps = {x[2]: x for x in descs if x[1] == 5}
    check(
        "bNumInterfaces matches the interface descriptors",
        d[4] == len(itfs) and [x[2] for x in itfs] == list(range(len(itfs))),
        f"bNumInterfaces {d[4]}, interfaces {[x[2] for x in itfs]}",
    )
    eps_of = []
    for x in descs:
        if x[1] == 4:
            eps_of.append([x[4], 0])
        elif x[1] == 5:
            eps_of[-1][1] += 1
    check(
        "each interface declares the endpoints that follow it",
        all(want == got for want, got in eps_of),
        str(eps_of),
    )
    check(
        "endpoints: 0x81 interrupt (HID), 0x82 bulk (MIDI), 0x83 interrupt (config)",
        {a: e[3] for a, e in eps.items()} == {0x81: 3, 0x82: 2, 0x83: 3},
        str({hex(a): e[3] for a, e in eps.items()}),
    )
    ms = [i for i, x in enumerate(descs) if x[1] == 4 and x[5:7] == bytes([1, 3])]
    ac = [x for x in descs if x[1] == 0x24 and x[2] == 1 and len(x) == 9]
    ok = len(ms) == 1 and len(ac) == 1
    if ok:
        start = ms[0] + 1
        hdr = descs[start]
        ms_total = sum(len(x) for x in descs[start:])
        ok = hdr[1] == 0x24 and (hdr[5] | hdr[6] << 8) == ms_total and ac[0][8] == itfs[-1][2]
        jacks = {x[4]: x for x in descs[start:] if x[1] == 0x24 and x[2] in (2, 3)}
        cs_ep = descs[-1]
        ok = (
            ok
            and cs_ep[1] == 0x25
            and all(j in jacks and jacks[j][2] == 3 for j in cs_ep[4 : 4 + cs_ep[3]])
        )
    check("USB-MIDI: AC header names the MS interface, MS lengths add up, endpoint jack exists", ok)


check_interrupts()
check_simulation()
check_budgets()
check_descriptors()
print("all passed" if not failures else f"FAILED: {len(failures)}")
sys.exit(1 if failures else 0)
