---
title: Desktop companion
status: implemented
surface: desktop
source:
  - crates/devnotify-desktop/src/main.rs
  - crates/ui/src/main.js
  - crates/ui/src/style.css
tests: []
related:
  - OUM-6
last_updated: 2026-12-14
---

# DevNotify Desktop Companion

See [desktop app module](../modules/desktop/main.md) for implementation details.

The desktop companion is a read-only view of the local execution history. It
uses the same database path as the CLI, including `DEVNOTIFY_HISTORY_DB`, and
does not create or migrate the database. If no history database exists yet, the
app displays its first-run empty state.

## Development

Requirements: Rust, Node.js 20 or newer, npm, Tauri CLI 2, and the platform
prerequisites for [Tauri 2](https://v2.tauri.app/start/prerequisites/). Install
the CLI with `cargo install tauri-cli --version "^2"` if `cargo tauri` is not
available.

From the repository root:

```powershell
npm install --prefix crates/ui
cargo tauri dev --manifest-path crates/devnotify-desktop/Cargo.toml
```

To build an installable application:

```powershell
npm install --prefix crates/ui
cargo tauri build --manifest-path crates/devnotify-desktop/Cargo.toml
```

The app keeps a single window instance. Opening it again or choosing the tray
icon's **Ouvrir DevNotify** item brings that window to the foreground. Closing
the window hides it in the system tray; use **Quitter** in the tray menu to exit.

## Accessibility

The interface offers dark, light, and system themes, uses semantic navigation,
named controls, visible keyboard focus, keyboard list navigation, live
announcements, reduced-motion preferences, and text that can grow with the
window. Color is paired with labels and symbols for outcomes. The window uses
native Windows controls at 1024x700; resizing, maximize, and fullscreen are
disabled. The history screen opens the newest run in the detail pane. That pane
can be closed, and it can open the run's working directory in a terminal.

The Settings page saves appearance on this device. The DevNotify switch, the
shells found on this computer, and the command groups are written to the CLI
config file. Turning a shell on installs its wrappers; turning it off removes
them. View Documentation opens the project README.
