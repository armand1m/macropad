"""Regenerate crates/p4-cli/tests/wch_*.txt from ch55xtool's own code.

The Rust flasher's test compares its key derivation and WRITE payloads with these, so
it stays byte-compatible with the tool that first flashed the board. Fixed inputs:
a 37-byte key base i*29+11, chip 0x52, UID checksum 0x30, filler byte 0x77, image 0..60.

  .venv/bin/python3 -I tools/wch_vectors.py
"""

import os
import random

from ch55xtool import ch55xtool as t

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates", "p4-cli", "tests")
base = [(i * 29 + 11) & 0xFF for i in range(37)]

values = iter([37] + base)
random.randint = lambda a, b: next(values)
key, key_base = t.__dict__["__gen_key_values"](0x52, 0x30)
assert list(key_base) == base

sent = []
t.cmd_exec = lambda dev, cmd, payload: sent.append(bytes(payload)) or (0, b"\x00")
random.randint = lambda a, b: 0x77


class Ep:
    wMaxPacketSize = 64


class Dev:
    def get_active_configuration(self):
        return {(0, 0): None}


t.usb.util.find_descriptor = lambda *a, **k: Ep()
ok, n = t.__dict__["__flash_ops_write_verify"](Dev(), key, bytes(range(61)))
assert ok and n == 61


def rust(bs):
    return "[" + ", ".join(f"0x{b:02x}" for b in bs) + "]"


with open(os.path.join(OUT, "wch_key.txt"), "w") as f:
    f.write(rust(key) + "\n")
with open(os.path.join(OUT, "wch_payloads.txt"), "w") as f:
    f.write("vec![" + ", ".join("vec!" + rust(p) for p in sent) + "]\n")
print("key", rust(key), "and", len(sent), "payloads")
