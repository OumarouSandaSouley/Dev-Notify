<div align="center">

![devnotify logo](assets/icon.png)

# devnotify

**Get notified when long-running commands finish.** Prefix any command with `devnotify` — keep working, get pinged when it's done.

[![npm](https://img.shields.io/npm/v/@oumarou_sanda_souley/devnotify.svg?style=flat-square)](https://www.npmjs.com/package/@oumarou_sanda_souley/devnotify)
[![license](https://img.shields.io/badge/license-MIT-blue.svg?style=flat-square)](LICENSE)
[![node](https://img.shields.io/badge/node-%3E%3D18-brightgreen.svg?style=flat-square)](#requirements)

</div>

---

## Why

Builds, tests, installs and Docker builds take time. Instead of staring at the terminal, wrap the command with `devnotify`. It streams stdout/stderr exactly like a normal run, then fires a desktop and/or sound notification when the process exits — with a different title and sound for success vs failure.

## Features

- **Transparent wrapping** — stdout, stderr and stdin are inherited; colors and interactivity stay intact
- **Desktop notifications** — native toasts on macOS, Linux and Windows
- **Sound notifications** — success / failure sounds, independent from the desktop toast
- **Success vs failure** — based on the exit code (`0` = success, anything else = failure)
- **Duration threshold** — skip notifications for commands that finish under a minimum duration (default: 5s)
- **Config file + CLI flags** — defaults < config file < flags
- **Exit code passthrough** — scripts and CI keep working as before
- **Cloud history** — optional `--remote` posts the result to your dashboard (GitHub login, one API key per machine)

## Requirements

- Node.js **18+**
- A desktop environment that can show notifications (Windows Toast, macOS Notification Center, or `notify-send` on Linux)

## Install

```bash
npm install -g @oumarou_sanda_souley/devnotify
```

Or run without installing:

```bash
npx @oumarou_sanda_souley/devnotify npm run build
```

The CLI command remains `devnotify` after a global install.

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
| `--remote` / `--no-remote` | Send the finished command to your dashboard. Off unless you set it |
| `--api-url <url>` | API base URL (default: `https://devnotify.app`, or the URL saved at login) |
| `--install-shortcut` | Windows only: register the Start Menu shortcut used for notification branding |
| `-h, --help` | Show help |
| `-V, --version` | Show version |

Account commands (not wrapped commands — use `devnotify -- login` if you need to run a program named `login`):

| Command | Description |
|---------|-------------|
| `devnotify login [--api-url <url>]` | Open the browser, sign in with GitHub, and store a machine API key in `~/.devnotify/credentials.json` |
| `devnotify logout` | Delete the saved credentials |
| `devnotify whoami` | Print the GitHub login and key name for the current API key |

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
  "failureTitle": "Command failed",
  "remote": false,
  "apiUrl": "https://devnotify.app"
}
```

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `desktop` | `boolean` | `true` | Show a desktop notification |
| `sound` | `boolean` | `true` | Play a success / failure sound |
| `minDuration` | `number` | `5` | Minimum runtime in seconds before notifying |
| `successTitle` | `string` | `"Command succeeded"` | Desktop notification title on success |
| `failureTitle` | `string` | `"Command failed"` | Desktop notification title on failure |
| `remote` | `boolean` | `false` | POST the result to the dashboard when the command is long enough to notify |
| `apiUrl` | `string` | `"https://devnotify.app"` | Dashboard API base URL |

Priority: **built-in defaults** < **config file** < **CLI flags**.

## Behavior

| Topic | Detail |
|-------|--------|
| I/O | The wrapped command keeps colors and interactivity (`stdio: inherit`) |
| Exit code | `devnotify` exits with the same code as the wrapped command |
| Duration | Commands shorter than `minDuration` do not trigger notifications |
| Success / failure | Exit `0` → success title + sound; anything else → failure title + sound |
| Remote | With `--remote` (or `remote: true`), the same duration threshold gates a POST to the dashboard. A network failure prints a warning and does not change the exit code |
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

## Cloud

The dashboard is a separate Next.js app, sibling of this repository (`../web`). It stores runs in Postgres (Neon in production) and signs users in with GitHub. This CLI folder stays a standalone package. Remote posting is off until you opt in with `--remote`.

### One-time server setup

1. Create a Postgres database and copy its connection string.
2. Create a GitHub OAuth App. Authorization callback URL:

```text
{APP_URL}/api/auth/callback/github
```

For local development that is `http://localhost:3000/api/auth/callback/github`.

3. In the sibling `web` folder, copy `.env.example` to `.env.local`:

| Variable | Purpose |
|----------|---------|
| `DATABASE_URL` | Postgres connection string (Neon, or local Postgres) |
| `BETTER_AUTH_SECRET` | Random secret, `openssl rand -base64 32` |
| `BETTER_AUTH_URL` | Public origin, `http://localhost:3000` locally. On Vercel Production set the real domain; leave it unset on Preview |
| `GITHUB_CLIENT_ID` | GitHub OAuth client id |
| `GITHUB_CLIENT_SECRET` | GitHub OAuth client secret |
| `RESEND_API_KEY` | Resend API key used to email finished commands. If unset, runs are stored and no email is sent |
| `RESEND_FROM` | From address on a domain verified in Resend, for example `Devnotify <notify@example.com>` |

4. Apply the schema and start the app from that folder. On Vercel, the project root is the `web` folder itself.

```bash
cd ../web
npm install
npm run db:push
npm run dev
```

### Link a machine

```bash
devnotify login
devnotify whoami
devnotify logout
```

`login` opens the browser. After GitHub sign-in, confirm **Link this machine**. The CLI stores the API key in `~/.devnotify/credentials.json` (mode `0600` where the OS allows it). The raw key is not shown again.

Create or revoke more keys on the **Keys** page. A revoked key can no longer post events. For CI, skip login and set:

```bash
export DEVNOTIFY_API_KEY=dn_...
export DEVNOTIFY_API_URL=https://devnotify.app
```

Those two variables override the credentials file. URL priority for a request is `--api-url`, then `DEVNOTIFY_API_URL`, then `apiUrl` in the config file, then the URL saved at login, then `https://devnotify.app`.

### Send a result

```bash
devnotify --remote -- npm test
devnotify --api-url http://localhost:3000 --remote --min-duration 0 -- echo hello
```

The dashboard records the command (truncated, with obvious tokens redacted), exit code, duration, hostname, working directory, and the key's name. Commands shorter than `minDuration` are not sent. The account is limited to 120 events per hour per key.

Email is off until you turn it on under **Settings**. Choose all remote runs, or failures only. The GitHub address on the account always receives the message, and you can add other addresses there. `--remote` is still the only trigger: nothing is emailed for a purely local notification.

## Local development

```bash
git clone https://github.com/OumarouSandaSouley/Dev-Notify.git
cd Dev-Notify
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
│   ├── windows-shortcut.ts # Start Menu AUMID registration
│   ├── credentials.ts      # ~/.devnotify/credentials.json
│   ├── login.ts            # browser login callback
│   └── remote.ts           # dashboard HTTP client
├── package.json
└── README.md
```

## Contributing

Contributions are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow, coding conventions and how to open a good pull request.

Quick version:

1. Fork the repo and create a feature branch from `main`
2. Make your change (keep commits focused)
3. Run `npm run build` and smoke-test locally
4. Open a pull request describing the *why*

## License

[MIT](LICENSE) © the devnotify contributors
