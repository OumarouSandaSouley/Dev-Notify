import {
  chmodSync,
  existsSync,
  mkdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { DEFAULTS } from "./types.js";

export type StoredCredentials = {
  apiKey: string;
  apiUrl: string;
};

function credentialsDir(): string {
  return join(homedir(), ".devnotify");
}

export function credentialsPath(): string {
  return join(credentialsDir(), "credentials.json");
}

export function loadCredentials(): StoredCredentials | null {
  const path = credentialsPath();
  if (!existsSync(path)) {
    return null;
  }
  try {
    const parsed = JSON.parse(readFileSync(path, "utf8")) as unknown;
    if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
      return null;
    }
    const record = parsed as { apiKey?: unknown; apiUrl?: unknown };
    if (typeof record.apiKey !== "string" || record.apiKey.length === 0) {
      return null;
    }
    if (typeof record.apiUrl !== "string" || record.apiUrl.length === 0) {
      return null;
    }
    return { apiKey: record.apiKey, apiUrl: stripTrailingSlash(record.apiUrl) };
  } catch {
    return null;
  }
}

export function saveCredentials(credentials: StoredCredentials): void {
  const dir = credentialsDir();
  mkdirSync(dir, { recursive: true });
  const path = credentialsPath();
  writeFileSync(path, `${JSON.stringify({
    apiKey: credentials.apiKey,
    apiUrl: stripTrailingSlash(credentials.apiUrl),
  }, null, 2)}\n`, { mode: 0o600 });
  try {
    chmodSync(path, 0o600);
  } catch {
    // Windows may reject POSIX modes; the file is still user-profile local.
  }
}

export function deleteCredentials(): boolean {
  const path = credentialsPath();
  if (!existsSync(path)) {
    return false;
  }
  rmSync(path, { force: true });
  return true;
}

/** Env wins over the credentials file so CI can run without `devnotify login`. */
export function resolveApiKey(): string | null {
  const fromEnv = process.env.DEVNOTIFY_API_KEY?.trim();
  if (fromEnv) {
    return fromEnv;
  }
  return loadCredentials()?.apiKey ?? null;
}

/**
 * Priority: flag, then DEVNOTIFY_API_URL, then config file, then the URL
 * saved at login, then the built-in default.
 */
export function resolveApiUrl(input?: {
  flag?: string;
  config?: string;
}): string {
  const flag = input?.flag?.trim();
  if (flag) {
    return stripTrailingSlash(flag);
  }
  const fromEnv = process.env.DEVNOTIFY_API_URL?.trim();
  if (fromEnv) {
    return stripTrailingSlash(fromEnv);
  }
  const fromConfig = input?.config?.trim();
  if (fromConfig) {
    return stripTrailingSlash(fromConfig);
  }
  const stored = loadCredentials()?.apiUrl;
  if (stored) {
    return stored;
  }
  return DEFAULTS.apiUrl;
}

function stripTrailingSlash(url: string): string {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    throw new Error(`invalid api url: ${url}`);
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    throw new Error(`api url must be http or https: ${url}`);
  }
  return parsed.toString().replace(/\/+$/, "");
}
