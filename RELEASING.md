# Releasing Push-4

Releases are automatic: **every push to `main` that carries a user-facing change is a
release.** Nobody bumps versions or pushes tags by hand. What decides a release is the
[Conventional Commit](https://www.conventionalcommits.org/) type of what was merged, so
commit messages and PR titles matter (AGENTS.md has the convention).

## How the version is chosen

`tools/release.py plan` reads the commits since the newest `vX.Y.Z` tag. A squash merge
counts each `* type(scope): summary` line of its body, one per squashed commit, so a PR
titled `perf: ...` that also squashed a `feat` commit is a feature release. Any other
commit counts its subject.

| Commits since the last tag | From 1.4.2 | From 0.4.2 |
|---|---|---|
| `!` after the type, or a `BREAKING CHANGE:` footer | `2.0.0` | `0.5.0` |
| `feat` | `1.5.0` | `0.5.0` |
| `fix` or `perf` | `1.4.3` | `0.4.3` |
| only `docs`, `ci`, `test`, `chore`, `refactor`, `build`, `style` | no release | no release |

Breaking changes bump the minor version while the major version is 0, as SemVer allows.
Going to 1.0.0 is a deliberate, manual step (below).

## What one release does

A push to `main` runs [`.github/workflows/release.yml`](.github/workflows/release.yml):

1. **Plan** — `tools/release.py plan`. When there is nothing to release the run ends
   here. Otherwise `tools/release.py prepare X.Y.Z`:
   - sets the version in `Cargo.toml`, `Cargo.lock`, `editors/vscode/package.json` and
     `editors/vscode/package-lock.json`;
   - writes the version's section at the top of [`CHANGELOG.md`](CHANGELOG.md):
     breaking changes, features, fixes and performance, each entry with its scope and
     PR link;
   - rewrites the "What's new" block of `docs/index.html` (between the
     `whats-new:start` and `whats-new:end` comments) from that section;

   then commits `chore(release): vX.Y.Z` to `main` as `github-actions[bot]`. That commit
   is pushed with the workflow's own token, so it starts no further workflows.
2. **Checks and firmware** — `tools/check-version.py`, `make check` (lint, Rust tests,
   the release tool's tests, the website tests, the C engine on the host, the firmware
   in SDCC's `s51` simulator), and a firmware build with pinned SDCC 4.6.0. Every job
   from here on builds the release commit.
3. **VS Code extension** — `npm ci`, type-check, bundle and `vsce package`.
4. **Binaries** — `push4` and `p4-lsp` built natively for:
   - `aarch64-apple-darwin` (macOS Apple Silicon, built on `macos-15`)
   - `x86_64-apple-darwin` (macOS Intel, built on `macos-15-intel`)
   - `x86_64-unknown-linux-gnu` (built on `ubuntu-22.04` for glibc 2.35+)
   - `aarch64-unknown-linux-gnu` (built on `ubuntu-22.04-arm` for glibc 2.35+)
   - `x86_64-pc-windows-msvc` (built on `windows-2025`)
5. **Installer smoke tests** — on Linux, macOS and Windows the workflow downloads all
   artifacts, builds a local release fixture, serves it over HTTP, runs `install.sh` or
   `install.ps1`, checks the installed `push4 --version` and `p4-lsp --version`, then
   corrupts the checksum file and verifies that the installer refuses to install
   anything.
6. **Publish** — tags the release commit `vX.Y.Z`, creates the GitHub Release with
   that version's `CHANGELOG.md` section as its notes (plus install and update
   commands), uploads the assets, and starts the Pages workflow, so the site's "What's
   new" shows the release as soon as it is out.

| Asset | What it is |
|---|---|
| `push4-aarch64-apple-darwin.tar.gz`, `push4-x86_64-apple-darwin.tar.gz` | `push4` + `p4-lsp` |
| `push4-x86_64-unknown-linux-gnu.tar.gz`, `push4-aarch64-unknown-linux-gnu.tar.gz` | `push4` + `p4-lsp` |
| `push4-x86_64-pc-windows-msvc.zip` | `push4.exe` + `p4-lsp.exe` |
| `p4-vscode.vsix` | VS Code extension |
| `push4-firmware.bin` | Engine firmware built by the same run |
| `install.sh`, `install.ps1` | The installers for this release |
| `SHA256SUMS` | SHA-256 for every asset above |

Asset names are stable, so `releases/latest/download/<asset>` always resolves to the
newest release. `push4 update` and the installers read the same layout.

Releases are serialised (one `release` concurrency group, never cancelled). A run plans
from the newest `main`, so changes merged while a release builds go out in the next one.

## Dry run

Run the **Release** workflow manually (`workflow_dispatch`) without a version:

```sh
gh workflow run release.yml --ref main
gh run watch
```

The run summary shows the version and notes it would publish. Every build and installer
job runs on the current commit; nothing is committed, tagged or published. Locally:

```sh
python3 tools/release.py plan          # the next version, or nothing
python3 tools/release.py notes 0.2.0   # a released version's notes
```

## Editing the changelog

`CHANGELOG.md` is generated, but it is a normal file: fix an entry's wording in a PR
(as `docs: ...`, which releases nothing). Run `python3 tools/release.py prepare X.Y.Z`
on a scratch branch to see what a release would write. The site test
(`tools/test_release.py`) checks that the "What's new" block matches the newest
`CHANGELOG.md` section, so edit the newest section only together with that block.

## Going to 1.0.0, or any version by hand

The workflow never picks a major version on its own before 1.0. Run it manually with a
version, and it releases exactly that version from `main` (changelog, commit, tag,
release, site), with the changes since the last tag as its notes:

```sh
gh workflow run release.yml --ref main -f version=1.0.0
```

## If something goes wrong

- **A job failed after the release commit landed:** fix the problem on `main`. The next
  push plans the same version again (there is still no tag), rewrites its changelog
  section with everything merged since, and publishes. Or re-run the failed jobs if it
  was infrastructure.
- **A bad release was published:** delete the GitHub Release (keep or delete the tag),
  and merge a `fix:` — it becomes the next patch release. Never move a published tag:
  the installers, `push4 update` and `SHA256SUMS` are tied to it.
- **A single asset upload failed:** re-run the failed jobs. `publish` reuses an existing
  tag and release and uploads with `--clobber`.
- **Installer smoke test fails:** check `install.sh` / `install.ps1` against the fixture
  locally with `PUSH4_RELEASES_URL` pointing at any HTTP server laid out as
  `<root>/releases/latest/download/`. Never bypass checksum verification to make a
  smoke test pass.
- **`main` gets branch protection:** the `plan` job pushes the release commit with
  `GITHUB_TOKEN`. Allow GitHub Actions to bypass the rule, or the job's push fails.

## Versions and compatibility

- Workspace and extension versions move together, and only the release workflow moves
  them.
- A change to the config blob format or the USB protocol that older firmware or tools
  can't read is breaking: bump `p4_blob::VERSION` (`BLOB_VERSION` in C), commit it as
  `feat(blob)!:` with a `BREAKING CHANGE:` footer saying which firmware and CLI go
  together. The footer text is the changelog entry's context; the `!` makes the release.
- The release keeps CLI, language server, extension and firmware from the same commit,
  so they always speak the same protocol. Firmware updates are never automatic:
  `push4 update` replaces the tools only, and the release notes say when to run
  `push4 flash-firmware`.

## Website and first-time setup

The static site in `docs/` is deployed by [`.github/workflows/pages.yml`](.github/workflows/pages.yml)
after every release, on pushes to `main` that touch `docs/`, and by manual dispatch. One-time repository
setup: **Settings → Pages → Build and deployment → Source: GitHub Actions**. The
published URL is <https://armand1m.github.io/macropad/>; installer and extension links
on the site point at `releases/latest`, so publish a release before sharing the site.

## Not automated

- **Code signing / notarization:** the binaries are unsigned. The documented installers
  fetch with `curl`/`Invoke-WebRequest` and verify SHA-256, so they do not set the macOS
  quarantine flag, but users who download and unpack a tarball in a browser may need to
  allow it. Windows SmartScreen may warn about an unsigned downloaded installer.
- **VS Code Marketplace / Open VSX:** the extension is published as a `.vsix` attached to
  each GitHub Release. Publishing to a marketplace needs publisher credentials and is a
  separate step.
- **Crates.io:** `push4` and `p4-lsp` are workspace crates with path dependencies; they
  are distributed as release binaries, not via crates.io.
