---
title: Desktop companion module
status: implemented
source:
  - crates/devnotify-desktop/src/main.rs
  - crates/devnotify-desktop/tauri.conf.json
  - crates/devnotify-core/src/storage.rs
related:
  - OUM-6
last_updated: 2026-12-14
---

# Desktop companion module

The `devnotify-desktop` Tauri application reads recent execution records through
`HistoryStore::open_read_only` and the `recent_executions` invoke command. It
returns at most 100 records and maps core status values to the frontend's stable
`succeeded` and `failed` strings. A missing database is an empty history; a
database read/query failure is returned to the frontend for its error state.

The UI is built from `crates/ui` with Vite and Tailwind. The history screen lists
recent executions for a chosen date range, with a readable title derived from
the command. The detail pane shows the full command, timing, exit code, and any
saved failure excerpt, and can open that run's working directory in a terminal.
The UI never writes to the history database.

The Settings page persists dark, light, or system appearance locally. It also
writes the notification switch, detected shells, and command groups into the
CLI config file, and installs or removes wrappers for the shells that change. The window opens at 1024x700 with native Windows controls and
a fixed size; resizing, maximizing, and fullscreen are disabled.

The Rust shell creates one main window, uses the single-instance plugin to
focus it on repeated launches, and keeps a tray icon with open and quit actions.
Closing the window hides it in the tray. The frontend follows the system color
scheme, supports keyboard selection, exposes named controls and live
updates, and respects reduced-motion preferences.

Development and packaging instructions are in the
[desktop companion feature guide](../../features/desktop-companion.md).
