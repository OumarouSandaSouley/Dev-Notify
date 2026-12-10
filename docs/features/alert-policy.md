---
title: Alert policy
status: implemented
surface: cli+library
source:
  - crates/devnotify-core/src/rules.rs
  - crates/devnotify-core/src/focus.rs
  - crates/devnotify-core/src/lib.rs
tests:
  - crates/devnotify-core/src/rules.rs
  - crates/devnotify-core/src/focus.rs
related:
  - OUM-16
last_updated: 2026-12-10
---

# Alert policy

## Purpose

Avoid noisy alerts for commands that just finished successfully while you were
already looking at the terminal, or that finished too quickly to matter.

## Decisions

`evaluate_alert_policy` returns one of:

| Decision | Meaning |
|---|---|
| `Notify` | Deliver desktop and audio alerts as configured |
| `Suppress(QuickSuccess { duration, threshold })` | Successful run shorter than the threshold |
| `Suppress(TerminalFocused)` | Terminal currently has OS focus |

Evaluation order is fixed:

1. Quick-success check.
2. Focus check.
3. Otherwise `Notify`.

## Quick-success rule

Suppression happens only when **all** are true:

- `config.suppress_quick_success` is `true`.
- The run succeeded (`exit_code == 0`).
- `duration < config.min_duration` (strict; equality notifies).

Consequences:

- Failures are never suppressed by duration, even if they finish in 1 ms.
- The default `min_duration` is `3s`, but the rule is off by default.
- `--min-duration` alone does nothing; it needs `--suppress-quick-success`.

## Focus rule

Suppression happens when:

- `config.suppress_when_focused` is `true`, and
- the detector returns `TerminalFocus::Focused`.

`Unfocused` and `Unknown` deliver normally. Unknown is treated as “do not
suppress” so headless and unsupported sessions still alert.

If both rules apply, quick-success wins because it is checked first; the returned
reason is `QuickSuccess`, not `TerminalFocused`. The observable behavior is the
same: both channels are skipped.

## Delivery

`deliver_native_alert_with_policy` uses the real OS focus detector, native
notification backend, and `rodio` audio backend. When suppressed it returns a
default (error-free) `DeliveryReport` without calling either backend.

`deliver_alert_with_policy` is the injectable variant used by tests.

## Focus detection summary

| OS | Mechanism | Unknown when |
|---|---|---|
| Windows | `GetForegroundWindow`, console window check, process ancestry via Toolhelp snapshot | No foreground window, zero PID, snapshot unavailable |
| macOS | `osascript` frontmost process PID, `ps -o ppid=` ancestry walk | `osascript` missing or failing, unparsable PID |
| Linux | `xprop -root _NET_ACTIVE_WINDOW`, then `_NET_WM_PID`, `/proc/<pid>/stat` ancestry | No `DISPLAY`, `xprop` missing/failing, no active window, unparsable data |

Ancestry walking matches terminal hosts (Windows Terminal, IDE terminals) where
the foreground window belongs to a parent process. The walk is capped at 64 hops
and guards against cycles.

## CLI mapping

| Flag | Effect |
|---|---|
| `--suppress-quick-success` | Enables the duration rule |
| `--min-duration <secs>` | Sets the duration threshold |
| `--suppress-when-focused` | Enables the focus rule |
| `--no-…` variants | Disable each rule |

## Limitations

- No “only failures” mode.
- No per-command or per-project policy.
- Focus detection is heuristic and can be wrong inside multiplexers or remote
  sessions.
- No notification for suppressed runs beyond the SQLite record.

## Related docs

- [Rules module](../modules/core/rules.md)
- [Focus module](../modules/core/focus.md)
- [Configuration](configuration.md)
- [Desktop notifications](desktop-notifications.md)
