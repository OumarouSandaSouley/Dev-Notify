---
title: devnotify-core::focus
status: implemented
crate: devnotify-core
module: focus
source:
  - crates/devnotify-core/src/focus.rs
tests:
  - crates/devnotify-core/src/focus.rs
related:
  - OUM-16
last_updated: 2026-12-10
---

# devnotify-core::focus

## Responsibility

Answers one question: is the terminal that hosts this process currently focused?
Used only by the focus-suppression rule. It does not decide policy and does not
notify.

## Public API

| Item | Kind | Contract |
|---|---|---|
| `TerminalFocus` | enum | `Focused`, `Unfocused`, `Unknown` |
| `FocusDetector` | trait | `terminal_focus(&self) -> TerminalFocus` |
| `OsFocusDetector` | struct | Default OS-backed implementation |

## Platform implementations

### Windows

1. `GetForegroundWindow`; null → `Unknown`.
2. If the foreground window equals `GetConsoleWindow` → `Focused`.
3. Get the foreground PID; zero → `Unknown`; equal to self → `Focused`.
4. Snapshot all processes with `CreateToolhelp32Snapshot`, build a PID → parent
   map, then walk this process's ancestry up to 64 hops.
5. If the foreground PID is an ancestor → `Focused`; otherwise `Unfocused`.

This matches Windows Terminal and IDE terminals, where the window belongs to a
parent process rather than the shell.

### macOS

1. Run `osascript` to get the PID of the frontmost application process.
2. Failure or unparsable output → `Unknown`.
3. Self PID match → `Focused`.
4. Walk ancestry with `ps -o ppid= -p <pid>` up to 64 hops.
5. Ancestor match → `Focused`; otherwise `Unfocused`.

This spawns two or more short-lived processes per check.

### Linux

1. No `DISPLAY` → `Unknown` (headless).
2. `xprop -root _NET_ACTIVE_WINDOW`; no `0x…` token or `0x0` → `Unknown`.
3. `xprop -id <win> _NET_WM_PID`; parse PID.
4. Self match → `Focused`.
5. Walk ancestry from `/proc/<pid>/stat` (the second token after the command name).
6. Ancestor match → `Focused`; otherwise `Unfocused`.

Wayland is not supported explicitly; without `xprop`/`DISPLAY` the result is
`Unknown`.

## Invariants

- Never panics; all external command failures degrade to `Unknown`.
- Ancestry walks guard against cycles with a visited set and a 64-hop cap.
- `Unknown` is not treated as focused by the policy layer.
- No caching: every call re-queries the OS.

## Cost

- Windows: one snapshot of all processes per call.
- macOS: one `osascript` plus one `ps` per ancestry hop.
- Linux: two `xprop` calls plus file reads.

The policy layer only calls it when focus suppression is enabled, and only once
per completed run.

## Tests

Only a smoke test: the detector returns one of the three variants without
panicking. Real foreground-window behavior is not tested.

## Related docs

- [Alert policy feature](../../features/alert-policy.md)
- [Rules module](rules.md)
- [Testing](../../architecture/testing.md)
