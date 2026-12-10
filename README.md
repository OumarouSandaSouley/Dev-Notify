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
- **Noise controls** — opt into suppressing quick successes or alerts while the terminal is focused
- **Exit code passthrough** — scripts and CI keep working as before

## Requirements

- A recent stable Rust toolchain (the workspace uses edition 2021)
- A desktop environment that can show notifications (Windows Toast, macOS Notification Center, or a Linux notification daemon)
- An audio output device for chimes (optional; failures are non-fatal)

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

## Usage

```text
devnotify [options] <command...>
devnotify [options] -- <command...>
devnotify history [--limit <n>]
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

- **No config file yet.** Alert settings are per-invocation flags. A persistent config file is planned.
- **No TTY passthrough.** Piped stdout/stderr can break TTY-only tools and change color/progress output.
- **No cloud sync or login.** Runs stay local; there are no accounts, API keys, or remote posting.
- **No retention policy.** History grows until the database file is removed.
- **Progress estimates are not exposed.** The core library can compute baselines and slowdowns, but the CLI does not use them.
- **No shell wrappers yet.** Every command must be prefixed with `devnotify`.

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
│       ├── src/main.rs
│       └── tests/
├── Cargo.toml                  # workspace manifest
└── README.md
```

## Contributing

Contributions are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow, coding conventions and how to open a good pull request.

Quick version:

1. Fork the repo and create a feature branch from `main`
2. Make your change (keep commits focused)
3. Run `cargo test --workspace` and smoke-test `cargo run -p devnotify-cli -- --version`
4. Open a pull request describing the *why*

## License

[MIT](LICENSE) © the devnotify contributors
