---
title: Configuration
status: partial
surface: cli+library
source:
  - crates/devnotify-core/src/lib.rs
  - crates/devnotify-cli/src/main.rs
tests:
  - crates/devnotify-core/src/lib.rs
  - crates/devnotify-cli/src/main.rs
related:
  - OUM-16
last_updated: 2026-12-10
---

# Configuration

## Purpose

Control whether alerts fire, how they look, and when they are suppressed.

## Current state

Configuration is **in-memory only**:

- `NotifyConfig` in `devnotify-core` defines the defaults.
- The CLI starts from `NotifyConfig::default()` and applies flags.
- There is **no configuration file loader**. The `.devnotifyrc` files described by
  older documentation are not read by the Rust code.

Status is `partial` because a persistent config file is expected but missing.

## Defaults

`NotifyConfig::default()`:

| Field | Default | Meaning |
|---|---|---|
| `desktop` | `true` | Show a desktop toast |
| `sound` | `true` | Play an audio chime |
| `min_duration` | `3s` | Quick-success threshold (only used when suppression is on) |
| `suppress_quick_success` | `false` | Skip alerts for fast successful runs |
| `suppress_when_focused` | `false` | Skip alerts when the terminal is focused |
| `success_title` | `"Command succeeded"` | Toast title on success |
| `failure_title` | `"Command failed"` | Toast title on failure |

Titles are not configurable from the CLI; they are library fields only.

## Precedence

```text
NotifyConfig::default()  <  CLI flags
```

There is no file layer. When a config file is added, the intended order is
defaults < file < flags; that is not implemented.

## Flag mapping

| Flag | Field |
|---|---|
| `--desktop` / `--no-desktop` | `desktop` |
| `--sound` / `--no-sound` | `sound` |
| `--suppress-quick-success` / `--no-suppress-quick-success` | `suppress_quick_success` |
| `--suppress-when-focused` / `--no-suppress-when-focused` | `suppress_when_focused` |
| `--min-duration <secs>` | `min_duration` (seconds → `Duration`) |

There are no flags for the notification titles.

## Important semantics

`min_duration` is **not** a general “do not notify for short commands” setting.
It is only consulted when `suppress_quick_success` is true, and only for
successful runs. Failures always alert (unless focus suppression applies).

## Environment

| Variable | Effect |
|---|---|
| `DEVNOTIFY_HISTORY_DB` | Overrides the SQLite history path (test hook, usable in scripts) |

No environment variable changes notification behavior.

## Gaps

- No persistent config file, no `-c/--config`.
- No per-command profiles.
- No environment overrides for titles or suppression.
- Shell-wrapper rules planned in OUM-22 will need their own config file; do not
  conflate that with `NotifyConfig`.

## Related docs

- [Alert policy](alert-policy.md)
- [lib module](../modules/core/lib.md)
- [CLI surface](cli.md)
