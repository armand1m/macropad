#!/usr/bin/env python3
"""Write a portable SHA256SUMS file for the regular files in a directory.

Usage: python3 tools/sha256sums.py DIR [OUTPUT]
Without OUTPUT the checksums are printed. With OUTPUT (which may be DIR/SHA256SUMS)
the file itself is not included in the listing. Sorted by filename.
"""

from __future__ import annotations

import hashlib
import sys
from pathlib import Path


def main() -> int:
    if len(sys.argv) not in (2, 3):
        print(__doc__.strip(), file=sys.stderr)
        return 2
    directory = Path(sys.argv[1])
    if not directory.is_dir():
        print(f"not a directory: {directory}", file=sys.stderr)
        return 1
    output = Path(sys.argv[2]) if len(sys.argv) == 3 else None
    lines = []
    for path in sorted(p for p in directory.iterdir() if p.is_file()):
        if output is not None and path.resolve() == output.resolve():
            continue
        if path.name == "SHA256SUMS":
            continue
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        lines.append(f"{digest}  {path.name}\n")
    text = "".join(lines)
    if output is None:
        sys.stdout.write(text)
    else:
        output.write_text(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
