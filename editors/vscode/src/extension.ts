import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";

import * as vscode from "vscode";
import { LanguageClient, type LanguageClientOptions, type ServerOptions } from "vscode-languageclient/node";

const INSTALL_URL = "https://armand1m.github.io/macropad/#editors";
const DEFAULT_COMMAND = "p4-lsp";

let client: LanguageClient | undefined;
let output: vscode.LogOutputChannel;
let restarting = false;

function isExecutable(file: string): boolean {
  try {
    fs.accessSync(file, fs.constants.X_OK);
    return fs.statSync(file).isFile();
  } catch {
    return false;
  }
}

/** Where the release installer puts p4-lsp when it is not already on PATH. */
function knownLocations(command: string): string[] {
  const file = process.platform === "win32" ? `${command}.exe` : command;
  const home = os.homedir();
  const places = [path.join(home, ".local", "bin", file), path.join(home, "bin", file)];
  if (process.platform === "win32") {
    const local = process.env.LOCALAPPDATA;
    if (local) {
      places.unshift(path.join(local, "Programs", "push4", "bin", file));
    }
  }
  return places;
}

/**
 * Resolve p4-lsp. GUI apps on macOS and Linux often do not inherit the shell's
 * PATH, so a bare command is also looked up in the installer's directories.
 */
export function resolveServer(configured: string): string | undefined {
  const value = configured.trim() || DEFAULT_COMMAND;
  if (value.includes("/") || value.includes("\\") || path.isAbsolute(value)) {
    const expanded = value.startsWith("~/") ? path.join(os.homedir(), value.slice(2)) : value;
    return isExecutable(expanded) ? expanded : undefined;
  }
  const extensions = process.platform === "win32" ? (process.env.PATHEXT ?? ".EXE;.CMD;.BAT").split(";") : [""];
  const pathDirs = (process.env.PATH ?? "").split(path.delimiter).filter(Boolean);
  for (const ext of extensions) {
    for (const dir of pathDirs) {
      const candidate = path.join(dir, `${value}${ext}`);
      if (isExecutable(candidate)) {
        return candidate;
      }
    }
  }
  for (const candidate of knownLocations(value)) {
    if (isExecutable(candidate)) {
      return candidate;
    }
  }
  return undefined;
}

async function showMissingServer(configured: string): Promise<void> {
  const message = `Push-4: could not find the language server "${configured}". Run the push4 installer or set "p4.lsp.path" to the p4-lsp executable.`;
  output.appendLine(message);
  const choice = await vscode.window.showErrorMessage(message, "Install guide", "Open settings", "Show log");
  if (choice === "Install guide") {
    await vscode.env.openExternal(vscode.Uri.parse(INSTALL_URL));
  } else if (choice === "Open settings") {
    await vscode.commands.executeCommand("workbench.action.openSettings", "p4.lsp.path");
  } else if (choice === "Show log") {
    output.show(true);
  }
}

async function startClient(): Promise<void> {
  const config = vscode.workspace.getConfiguration("p4");
  const configured = config.get<string>("lsp.path", DEFAULT_COMMAND);
  const command = resolveServer(configured);
  if (!command) {
    await showMissingServer(configured);
    return;
  }
  output.appendLine(`Starting ${command} --stdio`);
  const serverOptions: ServerOptions = { command, args: ["--stdio"] };
  const clientOptions: LanguageClientOptions = {
    documentSelector: [
      { scheme: "file", language: "p4" },
      { scheme: "untitled", language: "p4" },
    ],
    outputChannel: output,
  };
  const next = new LanguageClient("p4", "Push-4 Language Server", serverOptions, clientOptions);
  client = next;
  try {
    await next.start();
  } catch (error) {
    output.appendLine(`Language server failed to start: ${String(error)}`);
    if (client === next) {
      client = undefined;
    }
    const choice = await vscode.window.showErrorMessage(
      "Push-4: the language server failed to start. Check that p4-lsp runs from a terminal, then restart it.",
      "Show log",
      "Restart",
    );
    if (choice === "Show log") {
      output.show(true);
    } else if (choice === "Restart") {
      await vscode.commands.executeCommand("p4.restartLanguageServer");
    }
  }
}

async function stopClient(): Promise<void> {
  const current = client;
  client = undefined;
  if (current) {
    try {
      await current.stop();
    } catch (error) {
      output.appendLine(`Stopping the language server failed: ${String(error)}`);
    }
  }
}

async function restartClient(): Promise<void> {
  if (restarting) {
    return;
  }
  restarting = true;
  try {
    await stopClient();
    await startClient();
  } finally {
    restarting = false;
  }
}

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  output = vscode.window.createOutputChannel("Push-4", { log: true });
  context.subscriptions.push(
    output,
    vscode.commands.registerCommand("p4.restartLanguageServer", restartClient),
    vscode.workspace.onDidChangeConfiguration(async (event) => {
      if (event.affectsConfiguration("p4.lsp.path")) {
        await restartClient();
      }
    }),
  );
  await startClient();
}

export async function deactivate(): Promise<void> {
  await stopClient();
}
