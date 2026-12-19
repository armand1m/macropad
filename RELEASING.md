# Releasing Push-4

Releases are cut from version tags on `main`. The tag `vX.Y.Z` must match the versions
in `Cargo.toml`, `Cargo.lock`, `editors/vscode/package.json` and
`editors/vscode/package-lock.json`; the release workflow refuses to publish otherwise.

## What one tag produces

Pushing `vX.Y.Z` runs [`.github/workflows/release.yml`](.github/workflows/release.yml):

1. **Checks and firmware** — `tools/check-version.py`, `make check` (lint, Rust tests
   including `p4-lsp` and the website tests, the C engine on the host, the firmware in
   SDCC's `s51` simulator), and a firmware build with pinned SDCC 4.6.0.
2. **VS Code extension** — `npm ci`, type-check, bundle and `vsce package`.
3. **Binaries** — `push4` and `p4-lsp` built natively for:
   - `aarch64-apple-darwin` (macOS Apple Silicon, built on `macos-15`)
   - `x86_64-apple-darwin` (macOS Intel, built on `macos-15-intel`)
   - `x86_64-unknown-linux-gnu` (built on `ubuntu-22.04` for glibc 2.35+)
   - `aarch64-unknown-linux-gnu` (built on `ubuntu-22.04-arm` for glibc 2.35+)
   - `x86_64-pc-windows-msvc` (built on `windows-2025`)
4. **Installer smoke tests** — on Linux, macOS and Windows the workflow downloads all
   artifacts, builds a local release fixture, serves it over HTTP, runs `install.sh` or
   `install.ps1`, checks the installed `push4 --version` and `p4-lsp --version`, then
   corrupts the checksum file and verifies that the installer refuses to install
   anything.
5. **Publish** — only on a tag push. The job creates the GitHub Release (or reuses an
   existing one) and uploads the assets:

   | Asset | What it is |
   |---|---|
   | `push4-aarch64-apple-darwin.tar.gz`, `push4-x86_64-apple-darwin.tar.gz` | `push4` + `p4-lsp` |
   | `push4-x86_64-unknown-linux-gnu.tar.gz`, `push4-aarch64-unknown-linux-gnu.tar.gz` | `push4` + `p4-lsp` |
   | `push4-x86_64-pc-windows-msvc.zip` | `push4.exe` + `p4-lsp.exe` |
   | `p4-vscode.vsix` | VS Code extension |
   | `push4-firmware.bin` | Engine firmware built by the same run |
   | `install.sh`, `install.ps1` | The installers for this release |
   | `SHA256SUMS` | SHA-256 for every asset above |

   Asset names are stable so `releases/latest/download/<asset>` always resolves to the
   newest non-prerelease release. Prerelease tags (for example `v0.2.0-rc.1`) create a
   prerelease and do not become "latest". Tags are created with `--generate-notes`.

The first release of a version line is tagged only after the change is on `main`. The
workflow is never triggered by a branch push.

## Dry run

Before tagging, run the **Release** workflow manually (`workflow_dispatch`) on `main`:

```sh
gh workflow run release.yml --ref main
gh run watch
```

It runs every job, including packaging and the installer smoke tests, but the `publish`
job is skipped. Download the `firmware`, `vscode-vsix` and `binaries-*` artifacts from
the run summary if you want to inspect them.

## Cutting a release

1. Start from an up-to-date `main` with green CI.
2. Bump the version in every place:
   - `Cargo.toml` → `[workspace.package] version`
   - `editors/vscode/package.json` → `"version"` (and refresh
     `editors/vscode/package-lock.json`: `cd editors/vscode && npm install --package-lock-only`)
   - run `cargo check` so `Cargo.lock` records the new workspace versions
3. Commit the bump (`chore: release vX.Y.Z`) and merge it to `main`.
4. Verify locally:

   ```sh
   python3 tools/check-version.py vX.Y.Z
   make check
   ```

5. Tag and push the tag:

   ```sh
   git tag -a vX.Y.Z -m "Push-4 vX.Y.Z"
   git push origin vX.Y.Z
   ```

6. Watch the **Release** workflow. When it finishes:
   - Open the release page and confirm every asset and `SHA256SUMS` is present.
   - Confirm the firmware asset is named `push4-firmware.bin`.
   - Install from the published one-liner into a clean directory and run
     `push4 --version` and `p4-lsp --version`.
   - Download `p4-vscode.vsix`, install it in VS Code, open a `.p4` file and check that
     completion and diagnostics appear.
   - Only then announce the release.

## If something goes wrong

- **A job failed before publishing:** fix the problem on `main` (or re-run the failed
  jobs if it was infrastructure). Re-pushing the same tag is not necessary for a
  transient failure; for a code problem, delete the tag, fix, and tag the next patch
  version.
- **A bad release was published:** delete the GitHub Release and the tag, bump to the
  next patch version, and publish that. Do not move a version tag that users may have
  installed; the installers and `SHA256SUMS` are tied to it.
- **A single asset upload failed after the release was created:** re-run the workflow.
  The `publish` job updates an existing release and uploads assets with `--clobber`.
- **Installer smoke test fails:** check `install.sh` / `install.ps1` against the fixture
  locally with `PUSH4_RELEASES_URL` pointing at any HTTP server laid out as
  `<root>/releases/latest/download/`. Never bypass checksum verification to make a
  smoke test pass.

## Versions and compatibility

- Workspace and extension versions move together.
- A change to the config blob format or the USB protocol that older firmware or tools
  can't read is breaking: bump `p4_blob::VERSION` (`BLOB_VERSION` in C), follow the
  commit convention `feat(blob)!:` with a `BREAKING CHANGE:` footer, and mention the
  required firmware/CLI pairing in the release notes.
- The release keeps CLI, language server, extension and firmware from the same tag, so
  they always speak the same protocol.

## Website and first-time setup

The static site in `docs/` is deployed by [`.github/workflows/pages.yml`](.github/workflows/pages.yml)
on pushes to `main` that touch `docs/` (or by manual dispatch). One-time repository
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
