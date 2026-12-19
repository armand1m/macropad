# Changelog

Every release of the Push-4 tools and firmware. The Release workflow writes this file from
[Conventional Commits](https://www.conventionalcommits.org/) when a change reaches `main`
(see [RELEASING.md](RELEASING.md)); edit an entry by hand only to fix its wording.

## [0.1.0](https://github.com/armand1m/macropad/releases/tag/v0.1.0) - 2026-12-19

### Features

- the `.p4` layout language, with errors that point at the exact token and suggest fixes ([#2](https://github.com/armand1m/macropad/pull/2))
- **cli:** `push4` uploads a layout live over USB, saves it to flash on request, and flashes firmware in pure Rust ([#2](https://github.com/armand1m/macropad/pull/2))
- **sim:** `push4 sim` runs the real engine in the terminal, no board needed ([#2](https://github.com/armand1m/macropad/pull/2))
- **editor:** `p4-lsp` language server, a VS Code extension, and Vim and Neovim support ([#2](https://github.com/armand1m/macropad/pull/2))
- installers for macOS, Linux and Windows that verify SHA-256 checksums ([#2](https://github.com/armand1m/macropad/pull/2))
