# devnotify

<p align="center">
  <img src="assets/icon.png" alt="devnotify logo" width="160" height="160" />
</p>

<p align="center">
  <strong>Get notified when long-running commands finish.</strong><br />
  Prefix any command with <code>devnotify</code> — keep working, get pinged when it's done.
</p>

<p align="center">
  <a href="https://www.npmjs.com/package/devnotify"><img alt="npm" src="https://img.shields.io/npm/v/devnotify.svg?style=flat-square" /></a>
  <a href="LICENSE"><img alt="license" src="https://img.shields.io/badge/license-MIT-blue.svg?style=flat-square" /></a>
  <a href="#requirements"><img alt="node" src="https://img.shields.io/badge/node-%3E%3D18-brightgreen.svg?style=flat-square" /></a>
</p>

---

## Why

Builds, tests, installs and Docker builds take time. Instead of staring at the terminal, wrap the command with `devnotify`. It streams stdout/stderr exactly like a normal run, then fires a desktop and/or sound notification when the process exits — with a different title and sound for success vs failure.

## Features

- **Transparent wrapping** — stdout, stderr and stdin are inherited; colors and interactivity stay intact
- **Desktop notifications** — native toasts on macOS, Linux and Windows
- **Sound notifications** — success / failure sounds, independent from the desktop toast
- **Success vs failure** — based on the exit code (`0` = success, anything else = failure)
- **Duration threshold** — skip notifications for commands that finish under a minimum duration (default: 5s)
- **Config file + CLI flags** — defaults &lt; config file &lt; flags
- **Exit code passthrough** — scripts and CI keep working as before

## Requirements

- Node.js **18+**
- A desktop environment that can show notifications (Windows Toast, macOS Notification Center, or `notify-send` on Linux)

## Install

```bash
npm install -g devnotify
```

Or run without installing:

```bash
npx devnotify npm run build
```

## Quick start

```bash
devnotify npm run build
devnotify npm test
devnotify docker compose up --build
devnotify npm install
```

On Windows, register the Start Menu shortcut once so notifications show the **devnotify** name and logo instead of `SnoreToast`:

```bash
devnotify --install-shortcut
```

## Usage

```text
devnotify [options] <command...>
devnotify [options] -- <command...>
```

Use `--` to clearly separate `devnotify` flags from the wrapped command (recommended when the command has its own flags):

```bash
devnotify --min-duration 10 -- npm test -- --watch=false
devnotify --no-sound -- docker compose up --build
```

### Options

| Flag | Description |
|------|-------------|
| `--sound` / `--no-sound` | Enable or disable sound notification |
| `--desktop` / `--no-desktop` | Enable or disable desktop notification |
| `--min-duration <seconds>` | Only notify if the command ran at least this long (default: `5`) |
| `-c, --config <path>` | Use a specific config file |
| `--install-shortcut` | Windows only: register the Start Menu shortcut used for notification branding |
| `-h, --help` | Show help |
| `-V, --version` | Show version |

CLI flags always override values from the config file.

## Configuration

Optional JSON config. First file found wins, searched in the current directory then the home directory:

1. `.devnotifyrc`
2. `.devnotifyrc.json`
3. `devnotify.config.json`

Example:

```json
{
  "desktop": true,
  "sound": true,
  "minDuration": 5,
  "successTitle": "Command succeeded",
  "failureTitle": "Command failed"
}
```

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `desktop` | `boolean` | `true` | Show a desktop notification |
| `sound` | `boolean` | `true` | Play a success / failure sound |
| `minDuration` | `number` | `5` | Minimum runtime in seconds before notifying |
| `successTitle` | `string` | `"Command succeeded"` | Desktop notification title on success |
| `failureTitle` | `string` | `"Command failed"` | Desktop notification title on failure |

Priority: **built-in defaults** &lt; **config file** &lt; **CLI flags**.

## Behavior

| Topic | Detail |
|-------|--------|
| I/O | The wrapped command keeps colors and interactivity (`stdio: inherit`) |
| Exit code | `devnotify` exits with the same code as the wrapped command |
| Duration | Commands shorter than `minDuration` do not trigger notifications |
| Success / failure | Exit `0` → success title + sound; anything else → failure title + sound |
| Signals | `SIGINT` / `SIGTERM` are forwarded to the child process |

## Platform notes

Desktop notifications use [node-notifier](https://github.com/mikaelbr/node-notifier). Bundled WAV sounds are played when possible; if playback fails, the notifier’s native sound is used as a fallback. Behavior can vary slightly per OS.

The logo appears as the notification image on Windows and Linux. On macOS the small app icon is always the initiator’s (Terminal), so the logo is attached as the content image instead.

### Windows branding

Windows takes the app name and the small header icon from a registered [AppUserModelID](https://learn.microsoft.com/en-us/windows/win32/shell/appids), not from the notification payload. Without one, toasts are labelled `SnoreToast`.

```bash
devnotify --install-shortcut
```

This creates `devnotify.lnk` in your Start Menu with the `dev.devnotify.cli` app ID. Delete that shortcut to undo it. Until it exists, `devnotify` omits the app ID — Windows silently drops notifications that reference an unregistered one.

## Local development

```bash
git clone <repo-url>
cd dev-notify
npm install
npm run build
node dist/cli.js --min-duration 0 -- echo hello
```

Useful scripts:

| Script | Description |
|--------|-------------|
| `npm run build` | Compile TypeScript to `dist/` with tsup |
| `npm run dev` | Watch mode rebuild |
| `npm run prepublishOnly` | Runs the build before publish |

## Project layout

```text
dev-notify/
├── assets/                 # logo, sounds, Windows shortcut installer
├── src/
│   ├── cli.ts              # commander entrypoint
│   ├── config.ts           # config load + merge
│   ├── notify.ts           # desktop notification
│   ├── run.ts              # spawn + timing + signals
│   ├── sounds.ts           # WAV playback
│   ├── assets.ts           # bundled asset paths
│   ├── types.ts            # shared types / defaults
│   └── windows-shortcut.ts # Start Menu AUMID registration
├── package.json
└── README.md
```

## Contributing

Contributions are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow, coding conventions and how to open a good pull request.

Quick version:

1. Fork the repo and create a feature branch from `master`
2. Make your change (keep commits focused)
3. Run `npm run build` and smoke-test locally
4. Open a pull request describing the *why*

## License

[MIT](LICENSE) © the devnotify contributors
