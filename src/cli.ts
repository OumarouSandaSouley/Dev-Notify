import { readFileSync } from "node:fs";
import { hostname } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { Command } from "commander";
import { loadConfigFile, resolveOptions } from "./config.js";
import {
  credentialsPath,
  deleteCredentials,
  resolveApiKey,
  resolveApiUrl,
} from "./credentials.js";
import { login } from "./login.js";
import { notifyFinished } from "./notify.js";
import { fetchWhoami, postRemoteEvent } from "./remote.js";
import { runCommand } from "./run.js";
import type { CliFlags } from "./types.js";
import { installShortcut } from "./windows-shortcut.js";

function packageVersion(): string {
  try {
    const pkgPath = join(
      dirname(fileURLToPath(import.meta.url)),
      "..",
      "package.json",
    );
    const pkg = JSON.parse(readFileSync(pkgPath, "utf8")) as {
      version?: string;
    };
    return pkg.version ?? "0.0.0";
  } catch {
    return "0.0.0";
  }
}

/**
 * If `--` is present, everything after it is the wrapped command and
 * everything before is parsed as devnotify flags.
 * Otherwise the full argv is parsed; passThroughOptions keeps wrapped flags intact.
 */
function splitOnDoubleDash(argv: string[]): {
  flagArgv: string[];
  commandFromDd: string[] | null;
} {
  const ddIndex = argv.indexOf("--");
  if (ddIndex === -1) {
    return { flagArgv: argv, commandFromDd: null };
  }
  return {
    flagArgv: argv.slice(0, ddIndex),
    commandFromDd: argv.slice(ddIndex + 1),
  };
}

async function runInstallShortcut(): Promise<void> {
  if (process.platform !== "win32") {
    console.log(
      "devnotify: --install-shortcut only applies to Windows; nothing to do.",
    );
    return;
  }
  try {
    const path = await installShortcut();
    console.log(`devnotify: Start Menu shortcut registered at ${path}`);
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    console.error(`devnotify: could not register the shortcut: ${message}`);
    process.exit(1);
  }
}

const ACCOUNT_COMMANDS = ["login", "logout", "whoami"] as const;
type AccountCommand = (typeof ACCOUNT_COMMANDS)[number];

function isAccountCommand(value: string): value is AccountCommand {
  return (ACCOUNT_COMMANDS as readonly string[]).includes(value);
}

function readApiUrlFlag(argv: string[]): string | undefined {
  const index = argv.indexOf("--api-url");
  if (index === -1) {
    return undefined;
  }
  const value = argv[index + 1];
  if (!value || value.startsWith("-")) {
    throw new Error("--api-url requires a value");
  }
  return value;
}

async function runAccountCommand(
  command: AccountCommand,
  argv: string[],
): Promise<void> {
  if (argv.includes("-h") || argv.includes("--help")) {
    console.log(`Usage: devnotify ${command} [--api-url <url>]`);
    return;
  }

  if (command === "logout") {
    const removed = deleteCredentials();
    console.log(
      removed
        ? `devnotify: logged out (removed ${credentialsPath()})`
        : "devnotify: already logged out",
    );
    return;
  }

  const fileConfig = loadConfigFile();
  const apiUrl = resolveApiUrl({
    flag: readApiUrlFlag(argv),
    config: fileConfig.apiUrl,
  });

  if (command === "login") {
    await login(apiUrl);
    console.log(`devnotify: machine linked. Credentials saved to ${credentialsPath()}`);
    return;
  }

  const apiKey = resolveApiKey();
  if (!apiKey) {
    console.error(
      "devnotify: not logged in. Run `devnotify login` or set DEVNOTIFY_API_KEY.",
    );
    process.exit(1);
  }

  const me = await fetchWhoami(apiUrl, apiKey);
  const keyLabel = me.keyName ?? me.keyId;
  console.log(`devnotify: ${me.login} (key: ${keyLabel})`);
}

async function publishRemoteEvent(input: {
  apiUrl: string;
  commandLabel: string;
  exitCode: number;
  durationMs: number;
}): Promise<void> {
  const apiKey = resolveApiKey();
  if (!apiKey) {
    console.error(
      "devnotify: --remote set but no API key. Run `devnotify login` or set DEVNOTIFY_API_KEY.",
    );
    return;
  }

  try {
    await postRemoteEvent(input.apiUrl, apiKey, {
      command: input.commandLabel,
      exitCode: input.exitCode,
      durationMs: input.durationMs,
      hostname: hostname(),
      cwd: process.cwd(),
      startedAt: new Date(Date.now() - input.durationMs).toISOString(),
    });
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    console.error(`devnotify: could not send remote event: ${message}`);
  }
}

async function main(): Promise<void> {
  const rawArgv = process.argv.slice(2);
  const { flagArgv, commandFromDd } = splitOnDoubleDash(rawArgv);

  if (commandFromDd === null && rawArgv[0] && isAccountCommand(rawArgv[0])) {
    await runAccountCommand(rawArgv[0], rawArgv.slice(1));
    return;
  }

  const program = new Command();
  program
    .name("devnotify")
    .description(
      "Run a command and get notified when it finishes (desktop and/or sound)",
    )
    .version(packageVersion())
    .option("--sound", "enable sound notification")
    .option("--no-sound", "disable sound notification")
    .option("--desktop", "enable desktop notification")
    .option("--no-desktop", "disable desktop notification")
    .option(
      "--min-duration <seconds>",
      "only notify if the command runs at least this many seconds",
      (v) => Number(v),
    )
    .option("-c, --config <path>", "path to a config file")
    .option("--remote", "send the finished command to your devnotify dashboard")
    .option("--no-remote", "do not send the finished command to the dashboard")
    .option("--api-url <url>", "devnotify API base URL")
    .option(
      "--install-shortcut",
      "Windows only: register the Start Menu shortcut so notifications show the devnotify name and logo",
    )
    .argument("[command...]", "command to run")
    .passThroughOptions()
    .allowUnknownOption(true)
    .helpOption("-h, --help")
    .addHelpText(
      "after",
      `
Examples:
  $ devnotify npm run build
  $ devnotify --min-duration 10 -- npm test -- --watch=false
  $ devnotify --no-sound docker compose up --build
  $ devnotify --remote -- npm test
  $ devnotify login
  $ devnotify whoami
  $ devnotify --install-shortcut
`,
    );

  const parseArgv =
    commandFromDd !== null
      ? ["node", "devnotify", ...flagArgv]
      : ["node", "devnotify", ...rawArgv];

  program.parse(parseArgv, { from: "node" });

  const opts = program.opts<{
    sound?: boolean;
    desktop?: boolean;
    minDuration?: number;
    config?: string;
    remote?: boolean;
    apiUrl?: string;
    installShortcut?: boolean;
  }>();

  if (opts.installShortcut) {
    await runInstallShortcut();
    return;
  }

  const command =
    commandFromDd !== null ? commandFromDd : program.args;

  if (command.length === 0) {
    program.help({ error: true });
  }

  const cliFlags: CliFlags = {
    config: opts.config,
  };
  if (Object.prototype.hasOwnProperty.call(opts, "sound")) {
    cliFlags.sound = opts.sound;
  }
  if (Object.prototype.hasOwnProperty.call(opts, "desktop")) {
    cliFlags.desktop = opts.desktop;
  }
  if (
    opts.minDuration !== undefined &&
    !Number.isNaN(opts.minDuration)
  ) {
    cliFlags.minDuration = opts.minDuration;
  }
  if (Object.prototype.hasOwnProperty.call(opts, "remote")) {
    cliFlags.remote = opts.remote;
  }
  if (opts.apiUrl) {
    cliFlags.apiUrl = opts.apiUrl;
  }

  const fileConfig = loadConfigFile(cliFlags.config);
  const options = resolveOptions(cliFlags, fileConfig);

  let result;
  try {
    result = await runCommand(command);
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    console.error(`devnotify: failed to start command: ${message}`);
    process.exit(1);
  }

  const shouldNotify = result.durationMs >= options.minDuration * 1000;
  const tasks: Promise<void>[] = [];
  if (shouldNotify && (options.desktop || options.sound)) {
    tasks.push(
      notifyFinished({
        success: result.exitCode === 0,
        exitCode: result.exitCode,
        commandLabel: command.join(" "),
        options,
      }),
    );
  }
  if (shouldNotify && options.remote) {
    tasks.push(
      publishRemoteEvent({
        apiUrl: resolveApiUrl({
          flag: cliFlags.apiUrl,
          config: fileConfig.apiUrl,
        }),
        commandLabel: command.join(" "),
        exitCode: result.exitCode,
        durationMs: result.durationMs,
      }),
    );
  }
  await Promise.all(tasks);

  process.exit(result.exitCode);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
