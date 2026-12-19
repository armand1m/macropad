"""Firmware size report, and the comparison CI posts on pull requests.

    python3 tools/firmware_size.py measure firmware/build > size.json
    python3 tools/firmware_size.py compare base.json head.json > comment.md

`measure` reads an SDCC build directory: totals from push4.mem, code per module from
the .rel files, code per function from the .lst listings (which, unlike the map, include
static functions).
"""

import json
import os
import re
import sys

# Mirrors firmware/Makefile and firmware/test/check_firmware.py.
FLASH_LIMIT = 12288
XRAM_LIMIT = 768
MIN_STACK = 128
MARKER = "<!-- firmware-size-report -->"


def measure(build):
    mem = open(os.path.join(build, "push4.mem")).read()

    def used(name):
        m = re.search(rf"{name}\s+0x\w+\s+0x\w+\s+(\d+)\s+(\d+)", mem)
        return int(m.group(1))

    stack = int(re.search(r"with (\d+) bytes available", mem).group(1))
    modules, functions = {}, {}
    for name in sorted(os.listdir(build)):
        base, ext = os.path.splitext(name)
        path = os.path.join(build, name)
        if ext == ".rel":
            size = 0
            for line in open(path):
                m = re.match(r"A (CSEG|CONST|HOME) size ([0-9A-F]+)", line)
                if m:
                    size += int(m.group(2), 16)
            modules[base] = size
        elif ext == ".lst":
            functions.update(lst_functions(path, base))
    flash = used("ROM/EPROM/FLASH")
    # What no module owns: SDCC's library routines (division, pointers) and startup code.
    modules["(SDCC library + startup)"] = flash - sum(modules.values())
    return {
        "flash": flash,
        "xram": used("EXTERNAL RAM"),
        "stack": stack,
        "modules": modules,
        "functions": functions,
    }


def lst_functions(path, module):
    """Code bytes per function: each CSEG label runs to the next one."""
    area, labels, end = None, [], 0
    for line in open(path):
        a = re.search(r"\.area\s+(\w+)", line)
        if a:
            area = a.group(1)
        if area != "CSEG":
            continue
        m = re.match(r"\s+([0-9A-F]{6})\s.*?\d+\s(_\w+):", line)
        if m:
            labels.append((int(m.group(1), 16), m.group(2)))
        o = re.match(r"\s+([0-9A-F]{6})\s+([0-9A-F*\s]+?)\s+\[\d+\]", line)
        if o:
            end = int(o.group(1), 16) + len(re.findall(r"[0-9A-F]{2}", o.group(2)))
    out = {}
    for (addr, name), nxt in zip(labels, [a for a, _ in labels[1:]] + [end]):
        out[f"{module}:{name.lstrip('_')}"] = nxt - addr
    return out


def delta(a, b):
    d = b - a
    if d == 0:
        return "0"
    pct = f" ({d / a * 100:+.1f}%)" if a else ""
    return f"**{d:+,}**{pct}"


def compare(base, head):
    rows = [
        ("Program flash", "flash", f"{FLASH_LIMIT:,} B", head["flash"] > FLASH_LIMIT * 0.95),
        ("External RAM", "xram", f"{XRAM_LIMIT:,} B", head["xram"] > XRAM_LIMIT * 0.98),
        ("Stack headroom", "stack", f"at least {MIN_STACK} B", head["stack"] < MIN_STACK + 8),
    ]
    out = [MARKER, "### Firmware size", ""]
    if all(base[k] == head[k] for _, k, _, _ in rows) and base["functions"] == head["functions"]:
        out.append(
            f"No change: {head['flash']:,} B of flash, {head['xram']} B of xRAM, "
            f"{head['stack']} B of stack headroom."
        )
        return "\n".join(out) + "\n"
    out += ["| | base | this PR | change | limit |", "|---|---:|---:|---:|---|"]
    for label, key, limit, warn in rows:
        free = ""
        if key == "flash":
            free = f" ({FLASH_LIMIT - head['flash']:,} B free)"
        elif key == "xram":
            free = f" ({XRAM_LIMIT - head['xram']} B free)"
        flag = " ⚠️" if warn else ""
        out.append(
            f"| {label}{flag} | {base[key]:,} B | {head[key]:,} B | "
            f"{delta(base[key], head[key])} | {limit}{free} |"
        )

    def changes(kind, title, top):
        names = sorted(set(base[kind]) | set(head[kind]))
        diff = [(head[kind].get(n, 0) - base[kind].get(n, 0), n) for n in names]
        diff = [d for d in diff if d[0]]
        if not diff:
            return
        diff.sort(key=lambda d: (-abs(d[0]), d[1]))
        out.extend(
            [
                "",
                f"<details><summary>{title} ({len(diff)} changed)</summary>",
                "",
                "| | base | this PR | change |",
                "|---|---:|---:|---:|",
            ]
        )
        for d, n in diff[:top]:
            b, h = base[kind].get(n), head[kind].get(n)
            fmt = lambda v: "new" if v is None else f"{v:,} B"  # noqa: E731
            out.append(
                f"| `{n}` | {fmt(b) if b is not None else '—'} | "
                f"{fmt(h) if h is not None else 'removed'} | {d:+,} |"
            )
        if len(diff) > top:
            out.append(f"| … {len(diff) - top} more | | | |")
        out.extend(["", "</details>"])

    changes("modules", "Code by module", 40)
    changes("functions", "Code by function", 25)
    out += [
        "",
        "<sub>Measured with the pinned SDCC from `tools/install-sdcc.sh`, "
        "base and PR built by the same compiler.</sub>",
    ]
    return "\n".join(out) + "\n"


def summary(head):
    return (
        f"Firmware: {head['flash']:,} of {FLASH_LIMIT:,} B flash, "
        f"{head['xram']} of {XRAM_LIMIT} B xRAM, {head['stack']} B stack headroom\n"
    )


if __name__ == "__main__":
    cmd, *args = sys.argv[1:]
    if cmd == "measure":
        json.dump(measure(args[0]), sys.stdout, indent=1, sort_keys=True)
    elif cmd == "compare":
        sys.stdout.write(compare(*(json.load(open(a)) for a in args)))
    elif cmd == "summary":
        sys.stdout.write(summary(json.load(open(args[0]))))
    else:
        sys.exit(__doc__)
