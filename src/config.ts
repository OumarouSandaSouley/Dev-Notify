import { existsSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import {
  DEFAULTS,
  type CliFlags,
  type DevNotifyConfig,
  type ResolvedOptions,
} from "./types.js";

const CONFIG_NAMES = [
  ".devnotifyrc",
  ".devnotifyrc.json",
  "devnotify.config.json",
] as const;

function tryParseConfig(path: string): DevNotifyConfig | null {
  try {
    const raw = readFileSync(path, "utf8");
    const parsed = JSON.parse(raw) as unknown;
    if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
      console.warn(`devnotify: ignoring invalid config (not an object): ${path}`);
      return null;
    }
    return parsed as DevNotifyConfig;
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    console.warn(`devnotify: ignoring invalid config ${path}: ${message}`);
    return null;
  }
}

export function findConfigPath(explicitPath?: string): string | null {
  if (explicitPath) {
    return existsSync(explicitPath) ? explicitPath : null;
  }

  const searchDirs = [process.cwd(), homedir()];
  for (const dir of searchDirs) {
    for (const name of CONFIG_NAMES) {
      const candidate = join(dir, name);
      if (existsSync(candidate)) {
        return candidate;
      }
    }
  }
  return null;
}

export function loadConfigFile(explicitPath?: string): DevNotifyConfig {
  const path = findConfigPath(explicitPath);
  if (!path) {
    if (explicitPath) {
      console.warn(`devnotify: config file not found: ${explicitPath}`);
    }
    return {};
  }
  return tryParseConfig(path) ?? {};
}

export function resolveOptions(
  cliFlags: CliFlags,
  fileConfig: DevNotifyConfig = {},
): ResolvedOptions {
  return {
    desktop:
      cliFlags.desktop ?? fileConfig.desktop ?? DEFAULTS.desktop,
    sound: cliFlags.sound ?? fileConfig.sound ?? DEFAULTS.sound,
    minDuration:
      cliFlags.minDuration ?? fileConfig.minDuration ?? DEFAULTS.minDuration,
    successTitle:
      cliFlags.successTitle ??
      fileConfig.successTitle ??
      DEFAULTS.successTitle,
    failureTitle:
      cliFlags.failureTitle ??
      fileConfig.failureTitle ??
      DEFAULTS.failureTitle,
    remote: cliFlags.remote ?? fileConfig.remote ?? DEFAULTS.remote,
    apiUrl: cliFlags.apiUrl ?? fileConfig.apiUrl,
  };
}
