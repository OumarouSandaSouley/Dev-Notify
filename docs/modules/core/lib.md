---
title: devnotify-core::lib
status: implemented
crate: devnotify-core
module: lib
source:
  - crates/devnotify-core/src/lib.rs
tests:
  - crates/devnotify-core/src/lib.rs
related:
  - OUM-11
  - OUM-16
  - OUM-36
  - OUM-37
last_updated: 2026-12-26
---

# devnotify-core::lib

## Responsibility

Defines the domain types shared by every frontend and re-exports the public
surface of the core crate. It owns:

- `ExecutionStatus` (success/failure derived from an exit code).
- `NotifyConfig` (alert defaults).
- `CORE_VERSION`.
- `DEFAULT_MIN_DURATION = 3s`.
- The module tree documented in this folder.

It does not own CLI parsing, OS integration, or persistence logic; those live in
the submodules.

## Public API

| Item | Kind | Contract |
|---|---|---|
| `ExecutionStatus` | enum | `Succeeded` for `0`, `Failed` otherwise |
| `ExecutionStatus::from_exit_code` | const fn | Pure classification |
| `ExecutionStatus::is_success` | const fn | `true` only for `Succeeded` |
| `NotifyConfig` | struct | Alert switches, threshold, titles |
| `NotifyConfig::default` | trait impl | See defaults below |
| `CORE_VERSION` | const | `CARGO_PKG_VERSION` at compile time |
| `DEFAULT_MIN_DURATION` | const | `Duration::from_secs(3)` |

### NotifyConfig defaults

| Field | Type | Default |
|---|---|---|
| `desktop` | `bool` | `true` |
| `sound` | `bool` | `true` |
| `min_duration` | `Duration` | `3s` |
| `suppress_quick_success` | `bool` | `false` |
| `suppress_when_focused` | `bool` | `false` |
| `success_title` | `String` | `"Command succeeded"` |
| `failure_title` | `String` | `"Command failed"` |

## Module map

| Module | Role |
|---|---|
| [`runner`](runner.md) | Spawn, stream, time, and classify a child process |
| [`excerpt`](excerpt.md) | Bounded ANSI-stripped failure lines |
| [`notify`](notify.md) | Notification payload and delivery |
| [`audio`](audio.md) | Synthesized chimes and playback |
| [`rules`](rules.md) | Suppression policy and policy-aware delivery |
| [`focus`](focus.md) | OS terminal focus detection |
| [`storage`](storage.md) | SQLite execution history |
| [`estimate`](estimate.md) | Duration baselines and progress estimates |
| [`events`](events.md) | Versioned agent-control event protocol and sequencing |
| [`commands`](commands.md) | Versioned control commands, lifecycle ledger, and decisions |

## Invariants

- `from_exit_code` is total and const; no panics.
- `NotifyConfig::default` is the single source of defaults. The CLI must not
  duplicate literal defaults.
- Suppression flags default to `false`; `min_duration` is inert unless
  `suppress_quick_success` is enabled.
- `CORE_VERSION` must stay non-empty; a test asserts this.

## Tests

- Exit-code classification for `0`, `1`, and `-1`.
- Default config field-by-field.
- Non-empty core version.

## Related docs

- [Configuration feature](../../features/configuration.md)
- [Architecture overview](../../architecture/overview.md)
