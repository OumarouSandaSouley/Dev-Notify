---
title: Configuration
status: partial
surface: cli+library
source:
  - crates/devnotify-core/src/lib.rs
  - crates/devnotify-cli/src/main.rs
  - crates/devnotify-cli/src/init/config.rs
tests:
  - crates/devnotify-core/src/lib.rs
  - crates/devnotify-cli/src/main.rs
  - crates/devnotify-cli/tests/init.rs
related:
  - OUM-16
  - OUM-22
last_updated: 2026-12-10
---

# Configuration

## Purpose

Control whether alerts fire, how they look, and when they are suppressed.

## Current state

Notification configuration is mostly in memory, with one saved switch:

- `NotifyConfig` in `devnotify-core` defines the defaults.
- The CLI starts from `NotifyConfig::default()`, then applies `enabled` from
  `%APPDATA%\devnotify\config.toml` when that key is present, then applies flags.
- `enabled = false` turns desktop and audio alerts off unless `--desktop` or
  `--sound` is passed explicitly.
- The same file's `groups` and `wrap` lists are the shell-wrapper rules.

Status is `partial` because only the master `enabled` switch is stored. The
other `NotifyConfig` fields still come from defaults and flags.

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
NotifyConfig::default()  <  config enabled = false  <  explicit CLI flags
```

`enabled = false` clears desktop and sound before flags are applied. An
explicit `--desktop` or `--sound` still wins. Other notify fields have no file
layer yet.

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
| `DEVNOTIFY_CONFIG` | Overrides the shell-wrapper config path; does not affect `NotifyConfig` |
| `DEVNOTIFY_DISABLED` | `1`/`true`/`yes` bypasses installed shell wrappers for one invocation |

No environment variable changes notification behavior.

## Shell-wrapper config (separate file)

`devnotify init` reads a different file that only describes which commands to
wrap. It never changes `NotifyConfig`.

| Platform | Path |
|---|---|
| Windows | `%APPDATA%\devnotify\config.toml` |
| Linux/macOS | `$XDG_CONFIG_HOME/devnotify/config.toml`, else `~/.config/devnotify/config.toml` |
| Override | `DEVNOTIFY_CONFIG` |

```toml
version = 1
wrap = ["npm install", "cargo build", "make *"]
```

- Missing file → built-in defaults.
- `wrap` replaces the defaults; `wrap = []` wraps nothing.
- Precedence: `--wrap` (at init time) > file > defaults.
- Rules are baked into the generated block; edit the file and re-run
  `devnotify init <shell> --install` to apply.

Full details: [Shell wrappers](shell-wrappers.md).

## Gaps

- `NotifyConfig` has no persistent file and no `-c/--config`.
- No per-command notification profiles.
- No environment overrides for titles or suppression.

## Related docs

- [Alert policy](alert-policy.md)
- [Shell wrappers](shell-wrappers.md)
- [lib module](../modules/core/lib.md)
- [CLI surface](cli.md)
