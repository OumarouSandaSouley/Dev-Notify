# devnotify

Get notified when long-running commands finish.

Prefix any command with `devnotify` — it runs the command as usual (stdout/stderr pass through in real time), then sends a desktop and/or sound notification when it exits. Success and failure are distinguished via the exit code.

## Install

```bash
npm install -g devnotify
```

## Usage

```bash
devnotify npm run build
devnotify npm test
devnotify docker compose up --build
devnotify npm install
```

Separate `devnotify` flags from the wrapped command with `--` when needed:

```bash
devnotify --min-duration 10 -- npm test -- --watch=false
```

## Options

| Flag | Description |
|------|-------------|
| `--sound` / `--no-sound` | Enable or disable sound notification |
| `--desktop` / `--no-desktop` | Enable or disable desktop notification |
| `--min-duration <seconds>` | Only notify if the command ran at least this long (default: `5`) |
| `-c, --config <path>` | Use a specific config file |
| `--icon <path>` | Image shown in the desktop notification (defaults to the bundled logo) |
| `-h, --help` | Show help |
| `-V, --version` | Show version |

CLI flags override values from the config file.

## Configuration

Optional JSON config. First file found wins, searched in the current directory then the home directory:

- `.devnotifyrc`
- `.devnotifyrc.json`
- `devnotify.config.json`

Example:

```json
{
  "desktop": true,
  "sound": true,
  "minDuration": 5,
  "successTitle": "Command succeeded",
  "failureTitle": "Command failed",
  "icon": "/absolute/path/to/logo.png"
}
```

Priority: **built-in defaults** &lt; **config file** &lt; **CLI flags**.

## Behavior

- **Transparent I/O** — the wrapped command keeps colors and interactivity (`stdio: inherit`).
- **Exit code** — `devnotify` exits with the same code as the wrapped command (compatible with scripts and CI).
- **Duration threshold** — commands shorter than `minDuration` do not trigger notifications.
- **Success vs failure** — exit `0` → success title/sound; anything else → failure title/sound.

## Platform notes

Desktop notifications use [node-notifier](https://github.com/mikaelbr/node-notifier) (macOS, Linux, Windows). Bundled WAV sounds are played when possible; if playback fails, the notifier’s native sound is used as a fallback. Behavior can vary slightly per OS — verify on your machine if something seems off.

The bundled logo (`assets/icon.png`) is passed as the notification icon. It renders as the notification image on Windows and Linux. On macOS the small app icon is always the initiator's (Terminal), so the logo is attached as the content image instead.

## Local development

```bash
npm install
npm run build
node dist/cli.js --min-duration 0 -- echo hello
```

## License

MIT
