import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { bundledIcoPath, shortcutInstallerScript } from "./assets.js";

/**
 * Windows shows the notification's app name and header icon from a registered
 * AppUserModelID, not from the toast payload. That means a Start Menu shortcut
 * carrying this ID must exist before notifications can be branded.
 */
export const APP_USER_MODEL_ID = "dev.devnotify.cli";

export function shortcutPath(): string {
  const appData = process.env.APPDATA ?? "";
  return join(
    appData,
    "Microsoft",
    "Windows",
    "Start Menu",
    "Programs",
    "devnotify.lnk",
  );
}

export function isShortcutInstalled(): boolean {
  if (process.platform !== "win32" || !process.env.APPDATA) {
    return false;
  }
  return existsSync(shortcutPath());
}

export function installShortcut(): Promise<string> {
  const target = shortcutPath();
  return new Promise((resolve, reject) => {
    execFile(
      "powershell",
      [
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        shortcutInstallerScript(),
        "-ShortcutPath",
        target,
        "-TargetPath",
        process.execPath,
        "-IconPath",
        bundledIcoPath(),
        "-AppId",
        APP_USER_MODEL_ID,
      ],
      (err, _stdout, stderr) => {
        if (err) {
          reject(new Error(stderr.trim() || err.message));
          return;
        }
        resolve(target);
      },
    );
  });
}
