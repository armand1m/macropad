#!/usr/bin/env python3
"""Check that a release tag matches every version in the repository.

Usage: python3 tools/check-version.py v0.1.0
Prints the bare version on success. Exits 1 with every mismatch listed otherwise.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def cargo_version() -> str:
    text = (ROOT / "Cargo.toml").read_text()
    section = text.split("[workspace.package]", 1)[1].split("\n[", 1)[0]
    match = re.search(r'^version\s*=\s*"([^"]+)"', section, re.MULTILINE)
    if not match:
        raise SystemExit("no [workspace.package] version in Cargo.toml")
    return match.group(1)


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: check-version.py vX.Y.Z", file=sys.stderr)
        return 2
    tag = sys.argv[1]
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?", tag):
        print(
            f"error: tag '{tag}' is not vMAJOR.MINOR.PATCH (optionally -prerelease)",
            file=sys.stderr,
        )
        return 1
    version = tag[1:]
    cargo = cargo_version()
    vscode = json.loads((ROOT / "editors/vscode/package.json").read_text())["version"]
    npm_lock = json.loads((ROOT / "editors/vscode/package-lock.json").read_text())
    npm_lock_versions = {
        npm_lock.get("version"),
        npm_lock.get("packages", {}).get("", {}).get("version"),
    }
    lock = (ROOT / "Cargo.lock").read_text()
    lock_versions = {}
    for name in ("p4-cli", "p4-lsp", "p4-lang", "p4-blob", "p4-sim"):
        match = re.search(
            rf'\[\[package\]\]\nname = "{re.escape(name)}"\nversion = "([^"]+)"', lock
        )
        lock_versions[name] = match.group(1) if match else "<missing>"
    mismatches = []
    if cargo != version:
        mismatches.append(f"Cargo.toml workspace version is {cargo}")
    if vscode != version:
        mismatches.append(f"editors/vscode/package.json version is {vscode}")
    if npm_lock_versions != {version}:
        mismatches.append(
            f"editors/vscode/package-lock.json version is {sorted(str(v) for v in npm_lock_versions)}"
        )
    for name, found in lock_versions.items():
        if found != version:
            mismatches.append(f"Cargo.lock has {name} {found}")
    if mismatches:
        print(f"error: tag {tag} does not match the repository:", file=sys.stderr)
        for item in mismatches:
            print(f"  - {item}", file=sys.stderr)
        print(
            "Bump Cargo.toml (workspace.package.version), run cargo check, and update editors/vscode/package.json before tagging.",
            file=sys.stderr,
        )
        return 1
    print(version)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
