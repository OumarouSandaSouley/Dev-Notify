import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { Command } from "commander";
import { loadConfigFile, resolveOptions } from "./config.js";
import { notifyFinished } from "./notify.js";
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

async function main(): Promise<void> {
  const rawArgv = process.argv.slice(2);
  const { flagArgv, commandFromDd } = splitOnDoubleDash(rawArgv);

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
    .option("--icon <path>", "image shown in the desktop notification")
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
    icon?: string;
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
    icon: opts.icon,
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
  if (shouldNotify && (options.desktop || options.sound)) {
    await notifyFinished({
      success: result.exitCode === 0,
      exitCode: result.exitCode,
      commandLabel: command.join(" "),
      options,
    });
  }

  process.exit(result.exitCode);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
