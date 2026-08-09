import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

function assetsDir(): string {
  return join(dirname(fileURLToPath(import.meta.url)), "..", "assets");
}

export function soundPath(kind: "success" | "failure"): string {
  return join(assetsDir(), kind === "success" ? "success.wav" : "failure.wav");
}

/** Bundled notification logo, or undefined when the asset is missing. */
export function bundledIconPath(): string | undefined {
  const path = join(assetsDir(), "icon.png");
  return existsSync(path) ? path : undefined;
}

/** Windows-only .ico used as the Start Menu shortcut icon. */
export function bundledIcoPath(): string {
  return join(assetsDir(), "icon.ico");
}

export function shortcutInstallerScript(): string {
  return join(assetsDir(), "install-shortcut.ps1");
}
