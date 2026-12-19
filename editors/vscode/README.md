# Push-4 for VS Code

`.p4` language support for the Push-4 macropad: syntax highlighting, snippets,
completion with documentation, hover, diagnostics and an outline. Completion and
diagnostics come from `p4-lsp`, the same compiler as `push4 check`.

## Install

1. Install the CLI and language server with the release installer:

   ```sh
   curl -fsSL https://github.com/armand1m/macropad/releases/latest/download/install.sh | sh
   ```

   On Windows, use `install.ps1` from the same release.

2. Install `p4-vscode.vsix` from the [latest release](https://github.com/armand1m/macropad/releases/latest):
   Extensions → `…` → **Install from VSIX…** (or `code --install-extension p4-vscode.vsix`).

3. Open any `.p4` file. The extension finds `p4-lsp` on `PATH` or in the
   installer's usual locations. If you keep it somewhere else, set `p4.lsp.path`
   to the executable.

The installer is the usual way to get `p4-lsp`. If the extension cannot find
it, the error message links to the install guide and the relevant setting.
`Push-4: Restart Language Server` restarts it after changing the path.

## Development

```sh
cd editors/vscode
npm ci
npm run typecheck
npm run build
npm run package       # writes dist/p4-vscode.vsix
```

Press F5 in VS Code with this folder open to launch an Extension Development
Host. The language server binary must be installed separately.
