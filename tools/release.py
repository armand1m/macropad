#!/usr/bin/env python3
"""Versions, changelog and site notes from Conventional Commits.

Every merge to main runs this in the Release workflow:

  release.py plan              the next version (empty when nothing user-facing changed)
  release.py prepare VERSION   bump every version file, write CHANGELOG.md and the
                               "What's new" block of docs/index.html
  release.py notes VERSION     that version's CHANGELOG.md section, for the GitHub Release

The bump comes from the commits since the newest vX.Y.Z tag. A squash merge counts
each "* type(scope): summary" line of its body (one per squashed commit); any other
commit counts its subject. `!` or a BREAKING CHANGE footer is a major bump (minor
before 1.0), feat is minor, fix and perf are patch. Other types release nothing.
"""

from __future__ import annotations

import datetime
import html
import json
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPO = "https://github.com/armand1m/macropad"
CRATES = ("p4-blob", "p4-cli", "p4-lang", "p4-lsp", "p4-sim")
SECTIONS = (
    ("breaking", "Breaking changes"),
    ("feat", "Features"),
    ("fix", "Fixes"),
    ("perf", "Performance"),
)
CHANGELOG_HEAD = """# Changelog

Every release of the Push-4 tools and firmware. The Release workflow writes this file from
[Conventional Commits](https://www.conventionalcommits.org/) when a change reaches `main`
(see [RELEASING.md](RELEASING.md)); edit an entry by hand only to fix its wording.
"""
SITE_START = "<!-- whats-new:start (written by tools/release.py) -->"
SITE_END = "<!-- whats-new:end -->"

HEADER = re.compile(r"^(?P<type>[a-z]+)(?:\((?P<scope>[^)]*)\))?(?P<bang>!)?: (?P<desc>.+)$")
PR_REF = re.compile(r"\s*\(#(?P<pr>\d+)\)$")
BREAKING = re.compile(r"^BREAKING[ -]CHANGE: ", re.MULTILINE)


@dataclass
class Change:
    type: str
    scope: str | None
    desc: str
    breaking: bool
    pr: str | None

    @property
    def section(self) -> str | None:
        if self.breaking:
            return "breaking"
        return self.type if self.type in ("feat", "fix", "perf") else None


def parse_commit(subject: str, body: str) -> list[Change]:
    """The changes one commit carries: its squashed bullets, or else its subject."""
    pr = None
    m = PR_REF.search(subject)
    if m:
        pr, subject = m["pr"], subject[: m.start()]
    # A squash body is "* subject\n\nbody\n\n* subject ...": split it per commit.
    parts = re.split(r"^\* ", body, flags=re.MULTILINE)
    bullets = []
    for part in parts[1:]:
        first, _, rest = part.partition("\n")
        h = HEADER.match(first.strip())
        if h:
            bullets.append((h, rest))
    if not bullets:
        h = HEADER.match(subject.strip())
        bullets = [(h, body)] if h else []
    return [
        Change(
            type=h["type"],
            scope=h["scope"] or None,
            desc=h["desc"].strip(),
            breaking=bool(h["bang"]) or bool(BREAKING.search(rest)),
            pr=pr,
        )
        for h, rest in bullets
    ]


def git(*args: str) -> str:
    return subprocess.run(
        ["git", *args], cwd=ROOT, check=True, capture_output=True, text=True
    ).stdout


def last_tag() -> str | None:
    tags = git("tag", "--merged", "HEAD", "--list", "v[0-9]*").split()
    released = [t for t in tags if re.fullmatch(r"v\d+\.\d+\.\d+", t)]
    return max(released, key=lambda t: tuple(int(x) for x in t[1:].split(".")), default=None)


def changes_since(tag: str | None) -> list[Change]:
    span = f"{tag}..HEAD" if tag else "HEAD"
    log = git("log", "--no-merges", "--format=%s%x00%b%x1e", span)
    out = []
    for record in log.split("\x1e"):
        if record.strip():
            subject, _, body = record.strip("\n").partition("\x00")
            out.extend(parse_commit(subject, body))
    return out


def bump(version: str, changes: list[Change]) -> str | None:
    major, minor, patch = (int(x) for x in version.split("."))
    kinds = {c.section for c in changes} - {None}
    if not kinds:
        return None
    if "breaking" in kinds:
        return f"{major + 1}.0.0" if major else f"0.{minor + 1}.0"
    if "feat" in kinds:
        return f"{major}.{minor + 1}.0"
    return f"{major}.{minor}.{patch + 1}"


def plan() -> str | None:
    tag = last_tag()
    return bump(tag[1:] if tag else "0.0.0", changes_since(tag))


# ---- writing ---------------------------------------------------------------------------


def entry(c: Change) -> str:
    scope = f"**{c.scope}:** " if c.scope else ""
    pr = f" ([#{c.pr}]({REPO}/pull/{c.pr}))" if c.pr else ""
    return f"- {scope}{c.desc}{pr}"


def section(version: str, date: str, changes: list[Change]) -> str:
    out = [f"## [{version}]({REPO}/releases/tag/v{version}) - {date}", ""]
    seen = set()
    for key, title in SECTIONS:
        lines = [entry(c) for c in changes if c.section == key]
        lines = [line for line in lines if not (line in seen or seen.add(line))]
        if lines:
            out += [f"### {title}", "", *lines, ""]
    return "\n".join(out).rstrip() + "\n"


def split_changelog(text: str) -> tuple[str, list[tuple[str, str]]]:
    """The preamble, then (version, section text) newest first."""
    chunks = re.split(r"^(?=## \[)", text, flags=re.MULTILINE)
    out = []
    for chunk in chunks[1:]:
        version = re.match(r"## \[([^\]]+)\]", chunk)[1]
        out.append((version, chunk.rstrip() + "\n"))
    return chunks[0], out


def write_changelog(path: Path, version: str, new: str) -> None:
    text = path.read_text() if path.exists() else CHANGELOG_HEAD
    _, sections = split_changelog(text)
    # Preparing the same version again (a failed release re-run) replaces its section.
    sections = [(v, s) for v, s in sections if v != version]
    body = "\n".join(s for _, s in [(version, new), *sections])
    path.write_text(CHANGELOG_HEAD + "\n" + body)


def notes(version: str, changelog: str) -> str:
    for v, text in split_changelog(changelog)[1]:
        if v == version:
            body = text.split("\n", 1)[1].strip()
            return (
                body + "\n\n### Install or update\n\n"
                "- Already installed: `push4 update`\n"
                f"- macOS / Linux: `curl -fsSL {REPO}/releases/latest/download/install.sh | sh`\n"
                f'- Windows: `powershell -ExecutionPolicy Bypass -c "irm {REPO}/releases/latest/download/install.ps1 | iex"`\n'
                "- Firmware (a flash write, so only when these notes mention it): "
                "`push4 flash-firmware push4-firmware.bin`\n"
            )
    raise SystemExit(f"CHANGELOG.md has no section for {version}")


def inline_html(md: str) -> str:
    """The Markdown this file writes: **bold**, `code` and [links](url)."""
    out, pos = [], 0
    token = re.compile(r"\*\*(.+?)\*\*|`([^`]+)`|\[([^\]]+)\]\(([^)\s]+)\)")
    for m in token.finditer(md):
        out.append(html.escape(md[pos : m.start()]))
        if m[1] is not None:
            out.append(f"<b>{html.escape(m[1])}</b>")
        elif m[2] is not None:
            out.append(f"<code>{html.escape(m[2])}</code>")
        else:
            out.append(f'<a href="{html.escape(m[4])}" rel="noopener">{html.escape(m[3])}</a>')
        pos = m.end()
    out.append(html.escape(md[pos:]))
    return "".join(out)


def site_block(version: str, date: str, changelog: str) -> str:
    """The landing page's "What's new" band, from the version's changelog section."""
    text = dict(split_changelog(changelog)[1])[version]
    groups: list[tuple[str, list[str]]] = []
    for line in text.splitlines()[1:]:
        if line.startswith("### "):
            groups.append((line[4:], []))
        elif line.startswith("- ") and groups:
            groups[-1][1].append(line[2:])
    d = datetime.date.fromisoformat(date)
    pretty = f"{d:%B} {d.day}, {d.year}"
    cols = []
    for title, items in groups:
        lis = "\n".join(f"          <li>{inline_html(i)}</li>" for i in items)
        cols.append(
            f'      <div class="news-group">\n        <h3>{html.escape(title)}</h3>\n'
            f"        <ul>\n{lis}\n        </ul>\n      </div>"
        )
    url = f"{REPO}/releases/tag/v{version}"
    return f"""{SITE_START}
<section class="section news" id="whats-new" aria-labelledby="whats-new-title">
  <div class="container">
    <div class="news-head">
      <p class="eyebrow">Latest release</p>
      <h2 id="whats-new-title">What's new in <em>v{version}</em></h2>
      <p class="news-meta"><time datetime="{date}">{pretty}</time> · <a href="{url}" rel="noopener">Release notes and downloads <span aria-hidden="true">↗</span></a> · <a href="{REPO}/blob/main/CHANGELOG.md" rel="noopener">Full changelog</a> · Already installed? Run <code>push4 update</code>.</p>
    </div>
    <div class="news-groups">
{chr(10).join(cols)}
    </div>
  </div>
</section>
{SITE_END}"""


def write_site(path: Path, block: str) -> None:
    page = path.read_text()
    start, end = page.find(SITE_START), page.find(SITE_END)
    if start < 0 or end < start:
        raise SystemExit(f"{path} has no {SITE_START} ... {SITE_END} block")
    path.write_text(page[:start] + block + page[end + len(SITE_END) :])


def set_versions(version: str) -> None:
    cargo = ROOT / "Cargo.toml"
    text = cargo.read_text()
    head, sep, rest = text.partition("[workspace.package]")
    rest = re.sub(
        r'^version\s*=\s*"[^"]+"', f'version = "{version}"', rest, count=1, flags=re.MULTILINE
    )
    cargo.write_text(head + sep + rest)

    lock = ROOT / "Cargo.lock"
    text = lock.read_text()
    for name in CRATES:
        text = re.sub(
            rf'(\[\[package\]\]\nname = "{re.escape(name)}"\nversion = )"[^"]+"',
            rf'\g<1>"{version}"',
            text,
        )
    lock.write_text(text)

    for rel in ("editors/vscode/package.json", "editors/vscode/package-lock.json"):
        path = ROOT / rel
        data = json.loads(path.read_text())
        data["version"] = version
        if "" in data.get("packages", {}):
            data["packages"][""]["version"] = version
        indent = "\t" if path.read_text().startswith("{\n\t") else 2
        path.write_text(json.dumps(data, indent=indent, ensure_ascii=False) + "\n")


def prepare(version: str, date: str) -> None:
    changes = changes_since(last_tag())
    changelog = ROOT / "CHANGELOG.md"
    write_changelog(changelog, version, section(version, date, changes))
    write_site(ROOT / "docs/index.html", site_block(version, date, changelog.read_text()))
    set_versions(version)


def main(argv: list[str]) -> int:
    if argv[1:] == ["plan"]:
        print(plan() or "")
    elif len(argv) == 3 and argv[1] == "prepare":
        prepare(argv[2], datetime.date.today().isoformat())
    elif len(argv) == 3 and argv[1] == "notes":
        print(notes(argv[2], (ROOT / "CHANGELOG.md").read_text()), end="")
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
