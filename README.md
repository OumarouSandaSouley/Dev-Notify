<div align="center">

![devnotify logo](assets/icon.png)

# devnotify

**Get notified when long-running commands finish.** Prefix any command with `devnotify` — keep working, get pinged when it's done.

[![license](https://img.shields.io/badge/license-MIT-blue.svg?style=flat-square)](LICENSE)
[![rust](https://img.shields.io/badge/rust-stable-orange.svg?style=flat-square)](https://rustup.rs/)

</div>

---

## Why

Builds, tests, installs and Docker builds take time. Instead of staring at the terminal, wrap the command with `devnotify`. It forwards output live, then shows a desktop notification and plays a short chime when the process exits — with different titles and sounds for success and failure.

## Features

- **Live output forwarding** — stdout and stderr stream through as they are produced, and stdin is inherited so interactive prompts still work
- **Desktop notifications** — native toasts on Windows, macOS and Linux
- **Sound alerts** — distinct synthesized chimes for success and failure, independent from the toast
- **Success vs failure** — based on the exit code (`0` = success, anything else = failure)
- **Failure excerpt** — the last 30 clean output lines are kept; the most relevant line appears in the failure notification
- **Execution history** — every completed run is saved to embedded SQLite and listed with `devnotify history`
- **Desktop companion** — inspect recent runs in an accessible local app with a system tray entry
- **Terminal inbox** — browse recent running, failed, and completed tasks with `devnotify ui`
- **Retry failures** — rerun the latest failed command with `devnotify retry`
- **Shell wrappers** — `devnotify init` generates bash, zsh, and PowerShell wrappers so `npm install` notifies without typing `devnotify` first
- **Noise controls** — opt into suppressing quick successes or alerts while the terminal is focused
- **Exit code passthrough** — scripts and CI keep working as before

## Requirements

- A recent stable Rust toolchain (the workspace uses edition 2021)
- A desktop environment that can show notifications (Windows Toast, macOS Notification Center, or a Linux notification daemon)
- An audio output device for chimes (optional; failures are non-fatal)

The desktop companion's setup and build steps are documented in
[`docs/features/desktop-companion.md`](docs/features/desktop-companion.md).

## Install

From a clone of the repository:

```bash
cargo install --path crates/devnotify-cli
```

Or build a release binary without installing:

```bash
cargo build --release -p devnotify-cli
# binary: target/release/devnotify  (devnotify.exe on Windows)
```

Run without installing:

```bash
cargo run -p devnotify-cli -- --help
```

## Quick start

```bash
devnotify cargo build
devnotify npm test
devnotify npm install
devnotify docker compose up --build
```

Then check what ran:

```bash
devnotify history
```

Open the keyboard-navigable task inbox with:

```bash
devnotify ui
```

To stop typing `devnotify` for common commands, install a shell wrapper (see
[Shell wrappers](#shell-wrappers)):

```bash
devnotify init bash --install       # or: devnotify init powershell --install
```

## Usage

```text
devnotify [options] <command...>
devnotify [options] -- <command...>
devnotify history [--limit <n>]
devnotify emit < event.json
devnotify ui
devnotify retry
devnotify init [<shell>] [options]
```

Use `--` to clearly separate `devnotify` flags from the wrapped command:

```bash
devnotify --no-sound -- cargo build --release
devnotify --min-duration 10 --suppress-quick-success -- npm test
```

Flags are only parsed **before** the command. Everything after the first command token is passed to the child, including things that look like `devnotify` flags:

```bash
devnotify cargo test --release   # --release goes to cargo
```

### Options

| Flag | Description |
|------|-------------|
| `--sound` / `--no-sound` | Enable or disable the completion chime (default: on) |
| `--desktop` / `--no-desktop` | Enable or disable the desktop toast (default: on) |
| `--suppress-quick-success` / `--no-suppress-quick-success` | Suppress alerts for successful runs shorter than `--min-duration` (default: off) |
| `--suppress-when-focused` / `--no-suppress-when-focused` | Suppress alerts when the terminal is focused (default: off) |
| `--min-duration <seconds>` | Quick-success threshold (default: `3`) |
| `-h`, `--help` | Show help |
| `-V`, `--version` | Show version |

`--min-duration` only affects the quick-success rule. It does **not** gate notifications generally.

### History

```bash
devnotify history
devnotify history --limit 5
```

Output is newest first:

```text
[OK  ]    1.4s  exit=0    cargo build
[FAIL]    3.8s  exit=101  cargo test
```

The SQLite file lives in the platform's local data directory for `devnotify` (for example `%LOCALAPPDATA%\devnotify\devnotify\data\history.db` on Windows or `~/.local/share/devnotify/history.db` on Linux). Override it with `DEVNOTIFY_HISTORY_DB`.

### Retry a failed command

```bash
devnotify retry
```

This reruns the most recent failed command in its saved working directory,
records the retry as a new execution, and returns the command's exit code. If
there is no failed command, `devnotify` explains that there is nothing to retry.
New history rows preserve the original arguments. Older rows may not preserve
argument boundaries and are retried with a warning.

## Shell wrappers

`devnotify init` creates a wrapper block for your shell so common commands notify
automatically. Wrappers are **subcommand-scoped**: `npm install` is wrapped, bare
`npm` is not.

```bash
# Interactive wizard: explains the setup, then saves or updates it
devnotify init

# Print the block without touching anything
devnotify init bash
devnotify init powershell

# Install into the shell profile, or a specific file
devnotify init bash --install
devnotify init powershell --profile "C:\path\to\profile.ps1" --install

# Use for one session only
eval "$(devnotify init zsh)"
```

PowerShell needs the block joined into one string before evaluating it:

```powershell
Invoke-Expression ((& devnotify init powershell) -join "`n")
```

Bare `devnotify init` needs a terminal. It starts with a short explanation, then
arrow-key menus: check the shells installed on this computer (all of them start
checked, including Command Prompt on Windows when `cmd` is present), and check
the tools to wrap. Each tool is labeled with what it is and which
subcommands notify, for example `npm (Node.js packages: install, i, ci, ...)`.
Confirming the tools installs the startup file, or updates it when a setup is
already there. There is no extra confirm menu. Escape cancels and exits `2`.
Without a terminal the command exits `2`; pass a shell and add `--install` to
install non-interactively.

### Supported shells

| Shell | Installs into |
|-------|---------------|
| `bash` | `~/.bashrc` |
| `zsh` | `${ZDOTDIR:-~}/.zshrc` |
| `powershell` | `$PROFILE` (prefers PowerShell 7 `pwsh` when installed, else Windows PowerShell 5.1) |
| `pwsh` | `$PROFILE` of PowerShell 7+ |
| `cmd` | `%APPDATA%\devnotify\cmd-autorun.cmd` on Windows, loaded by the Command Prompt AutoRun registry value |

### Rules

A rule is an argv prefix. `npm install` matches `npm install` and
`npm install express`, but not `npm` or `npm run install`. A trailing `*` is
accepted and means “and any arguments after” (`make *` is the same as `make`).

Built-in defaults:

| Command | Wrapped subcommands |
|---------|---------------------|
| `npm`, `pnpm`, `yarn` | `install`, `i`, `ci`, `add`, `run`, `test`, `publish` |
| `cargo` | `build`, `test`, `run`, `check`, `clippy`, `bench`, `install` |
| `docker` | `build`, `pull`, `push`, `compose up`, `compose build`, `compose pull` |
| `make` | any target |

`docker run` is not wrapped: `devnotify` pipes output, which breaks `docker run -it`.

### Wrapper config

Override the defaults in a TOML file:

```toml
# Windows: %APPDATA%\devnotify\config.toml
# Linux/macOS: $XDG_CONFIG_HOME/devnotify/config.toml, else ~/.config/devnotify/config.toml
version = 1
wrap = ["npm install", "cargo build", "docker compose up", "make *"]
```

- A missing file means built-in defaults.
- `wrap` replaces the defaults; `wrap = []` wraps nothing.
- `DEVNOTIFY_CONFIG` points at a different file.
- `--wrap` on the command line replaces the whole rule set. Repeat it, or pass a
  comma-separated list:
  `devnotify init bash --wrap "npm install" --wrap "make *" --install` or
  `devnotify init bash --wrap "npm install, make *" --install`.

Rules are baked into the generated block, so edit the file and re-run
`devnotify init <shell> --install` to apply changes.

### Bypass and passthrough

```bash
DEVNOTIFY_DISABLED=1 npm install   # bypass for one call (also true / yes, any case)
command npm install                # bash/zsh: call the real command
```

In PowerShell, use `Get-Command npm -CommandType Application | Select-Object -First 1`
and invoke its `.Source`. `DEVNOTIFY_DISABLED=0` does not disable wrapping.

Help and version requests pass through unwrapped when they are the first argument
after the command: `npm --help` and `make --version` pass through, while
`npm install --help` is still wrapped (the flag belongs to the subcommand).

### Installing and removing

`--install` edits the profile in place between `# >>> devnotify >>>` and
`# <<< devnotify <<<` markers. Re-running is idempotent, and a timestamped
`<profile>.devnotify-backup-<unix-seconds>` copy is created whenever the file
actually changes. To uninstall, delete the marked block; there is no `uninstall`
flag yet.

## Behavior

| Topic | Detail |
|-------|--------|
| stdin | Inherited by the child |
| stdout / stderr | Piped by devnotify, forwarded live and flushed per chunk |
| Exit code | Same as the wrapped command (`n` for `n <= 255`, otherwise `1`) |
| Duration | Monotonic wall time from spawn to exit |
| Success / failure | Exit `0` → success title and chime; anything else → failure |
| Quick-success rule | Strictly shorter than `--min-duration`; successful runs only; off by default |
| Focus rule | Suppresses when the hosting terminal is focused; off by default |
| Alerts | Delivery failures print a warning and never change the exit code |
| History | Write failures print a warning and never change the exit code |

Because stdout and stderr are pipes, wrapped commands do not see a TTY on those streams. Colors and progress bars that require a TTY may be disabled or missing, and `docker run -it` will fail. See [Limitations](#limitations).

### What the notification says

| Part | Success | Failure |
|------|---------|---------|
| Title | `Command succeeded` | `Command failed` |
| Subtitle | `Finished in 1.4s` | `Failed in 3.8s (exit 101)` |
| Body | Command | Command plus the last non-empty error line |
| Image | Success icon | Failure icon |

Titles are not configurable from the CLI yet.

## Platform notes

### Windows

Notifications use Windows Toast through `tauri-winrt-notification`. Without a registered shortcut, Windows labels the toast with the PowerShell identity. To use the `devnotify` name and icon, create the Start Menu shortcut with the app ID `dev.devnotify.cli`:

```powershell
.\assets\install-shortcut.ps1 `
  -ShortcutPath "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\devnotify.lnk" `
  -TargetPath (Get-Command devnotify).Source `
  -IconPath "$PWD\assets\icon.ico" `
  -AppId dev.devnotify.cli
```

Run it from the repository root. There is no `--install-shortcut` flag yet; delete the shortcut to undo it.

### macOS and Linux

Notifications use the system notification API through `notify-rust`. On Linux this requires a running notification daemon; on headless or remote sessions notifications may not appear. Focus detection on Linux relies on X11 (`xprop`); Wayland and headless sessions fall back to “unknown”, which does not suppress alerts.

## Limitations

- **No notification config file yet.** Desktop/sound/suppression settings are per-invocation flags. The shell-wrapper rules file is separate and does not change notification behavior.
- **No TTY passthrough.** Piped stdout/stderr can break TTY-only tools and change color/progress output.
- **No cloud sync or login.** Runs stay local; there are no accounts, API keys, or remote posting.
- **No retention policy.** History grows until the database file is removed.
- **Progress estimates are not exposed.** The core library can compute baselines and slowdowns, but the CLI does not use them.
- **Shell wrappers cover bash, zsh, and PowerShell only.** Fish, nushell, and cmd.exe are not supported, and wrappers apply only to interactive shells that load the profile.

## Local development

Prerequisites: [Rust toolchain](https://rustup.rs/) (`rustc` and `cargo`).

```bash
git clone https://github.com/OumarouSandaSouley/Dev-Notify.git
cd Dev-Notify
cargo build --workspace
cargo test --workspace
cargo run -p devnotify-cli -- --help
cargo run -p devnotify-cli -- --version
```

Useful commands:

| Command | Description |
|---------|-------------|
| `cargo build --workspace` | Build both `devnotify-core` and `devnotify-cli` |
| `cargo test --workspace` | Run unit and integration tests across the workspace |
| `cargo clippy --workspace --all-targets -- -D warnings` | Run Clippy lints across all workspace targets |
| `cargo fmt --check` | Verify Rust formatting |
| `cargo run -p devnotify-cli -- init bash` | Print the generated bash wrapper block |
| `cargo run -p devnotify-core --example preview_alert -- success` | Preview the success toast and chime |
| `cargo run -p devnotify-core --example preview_alert -- failure` | Preview the failure toast and chime |

## Project layout

```text
dev-notify/
├── assets/                     # icons, sound files, Windows shortcut helper
├── crates/
│   ├── devnotify-core/         # reusable core library crate
│   │   ├── src/
│   │   │   ├── audio.rs        # synthesized chimes
│   │   │   ├── estimate.rs     # duration baselines and progress
│   │   │   ├── excerpt.rs      # failure line ring buffer
│   │   │   ├── focus.rs        # terminal focus detection
│   │   │   ├── notify.rs       # notification payload and delivery
│   │   │   ├── rules.rs        # alert suppression policy
│   │   │   ├── runner.rs       # child process execution
│   │   │   └── storage.rs      # SQLite history
│   │   └── tests/
│   └── devnotify-cli/          # `devnotify` binary crate
│       ├── src/
│       │   ├── main.rs         # argv parsing, actions, wiring
│       │   └── init/           # `devnotify init` wrappers
│       └── tests/
├── Cargo.toml                  # workspace manifest
└── README.md
```

## Telegram notifications

Run the interactive setup to save your bot token and chat ID and select the
shells that should send Telegram alerts for wrapped commands.
After entering the token, send `/start` to your bot and press Enter in the
setup. DevNotify fetches available chats for selection. Manual entry remains
available when no updates are available or a webhook is active.

```powershell
devnotify setup telegram
```

Available shells include cmd, PowerShell, pwsh, bash and zsh when detected.
Use space to select shells and Enter to confirm. Open a new terminal after
setup. The configured command prefixes are taken from the existing DevNotify
rules. Run setup again to change the shell selection. Running `devnotify init`
can replace the wrappers, so rerun Telegram setup after changing them.

Settings are stored locally in `telegram.toml` beside `config.toml`. The bot
token is stored in that file as plain text. Environment variables override saved
values when set. Use `devnotify telegram-test` to send a fixed test message.

Set `DEVNOTIFY_TELEGRAM_BOT_TOKEN` and `DEVNOTIFY_TELEGRAM_CHAT_ID` in your shell, then run

```powershell
cargo run -p devnotify-cli -- --telegram -- cargo test -p devnotify-core
```

The flag sends the command result and any failure excerpt to Telegram. Check command arguments and output for sensitive information before enabling it. Delivery errors are reported as warnings and preserve the command exit code.

Use `devnotify telegram-test` for a fixed test message.

## Contributing

Contributions are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow, coding conventions and how to open a good pull request.

Quick version:

1. Fork the repo and create a feature branch from `main`
2. Make your change (keep commits focused)
3. Run `cargo test --workspace` and smoke-test `cargo run -p devnotify-cli -- --version`
4. Open a pull request describing the *why*

## License

[MIT](LICENSE) © the devnotify contributors
