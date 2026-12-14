---
title: CLI surface
status: implemented
surface: cli
source:
  - crates/devnotify-cli/src/main.rs
  - crates/devnotify-cli/src/inbox.rs
  - crates/devnotify-cli/src/init/mod.rs
tests:
  - crates/devnotify-cli/src/main.rs
  - crates/devnotify-cli/src/inbox.rs
  - crates/devnotify-cli/tests/cli.rs
  - crates/devnotify-cli/tests/init.rs
related:
  - OUM-8
  - OUM-20
  - OUM-11
  - OUM-17
  - OUM-19
  - OUM-22
last_updated: 2026-12-14
---

# CLI surface

## Purpose

A single binary, `devnotify`, that wraps a command, forwards its output, records
the run, and alerts when it finishes.

## Synopsis

```text
devnotify [options] <command...>
devnotify [options] -- <command...>
devnotify history [--limit <n>]
devnotify emit < event.json
devnotify ui
devnotify init [<shell>] [options]
```

`history`, `emit`, `ui`, `retry`, and `init` are recognized only as the first
argument.

## Argument parsing

Parsing is hand-written and order-sensitive:

1. Leading arguments are scanned as `devnotify` options until the first
   non-option token.
2. That token and everything after it become the child command, **including
   anything that looks like a `devnotify` flag**.
3. `--` forces the end of option parsing; the rest is the child command.
4. `history`, `emit`, `ui`, `retry`, and `init` are recognized only as the **first** argument.
5. Unknown options before the command exit with code `2`.
6. `-h`/`--help` anywhere before the command prints help and exits `0`.

Consequences:

```bash
devnotify --no-sound cargo build          # devnotify flag, then child
devnotify cargo build --release           # --release goes to cargo
devnotify -- cargo build --release        # explicit separator, same result
devnotify --no-sound history              # runs a program named "history", not the subcommand
devnotify -v                              # error: unknown option
devnotify -- -v                           # runs a program named "-v"
```

## Options

| Option | Effect |
|---|---|
| `--sound` / `--no-sound` | Enable/disable the audio chime. Default: on. |
| `--desktop` / `--no-desktop` | Enable/disable the desktop toast. Default: on. |
| `--suppress-quick-success` / `--no-suppress-quick-success` | Suppress alerts for successful runs shorter than `--min-duration`. Default: off. |
| `--suppress-when-focused` / `--no-suppress-when-focused` | Suppress alerts when the hosting terminal is focused. Default: off. |
| `--min-duration <secs>` | Threshold in whole seconds for quick-success suppression. Default: `3`. |
| `-h`, `--help` | Print help to stdout, exit `0`. |
| `-V`, `--version` | Print `devnotify <cli> (core <core>)`, exit `0`. |

`--min-duration` only matters when quick-success suppression is enabled. It does
**not** gate notifications generally.

## `history`

```text
devnotify history [--limit <n>]
```

- Default limit: `20`.
- Opens the default SQLite store (`DEVNOTIFY_HISTORY_DB` overrides the path).
- Prints rows newest first in this exact shape:

```text
[OK  ]    1.4s  exit=0    cargo build --workspace
[FAIL]    3.8s  exit=101  cargo test --workspace
```

- Duration formatting: `<1000ms` prints as `123ms`, otherwise `1.2s`.
- Empty store prints `No saved executions yet.` and exits `0`.
- Open or query failure prints `devnotify: failed to open history store: …` or
  `devnotify: failed to read history: …` to stderr and exits `1`.
- Unknown history options and missing/invalid `--limit` values exit `2`.
- The stored failure excerpt is not printed by `history`.

## `init`

```text
devnotify init [<shell>] [--install|--yes] [--profile <path>] [--wrap <rule>]...
```

- Bare `init` starts an interactive wizard: a welcome, checkboxes for the
  shells installed on this computer (all checked), tool checkboxes with a short
  description, then it installs or updates each selected startup file. It exits `2` when stdin is not a terminal, and
  when the wizard is cancelled.
- `init <shell>` prints the marker-delimited wrapper block to stdout, nothing
  else. It is safe to eval.
- `--install` (or `--yes`) edits the shell profile instead of printing.
- `--profile <path>` overrides the target profile (both modes).
- `--wrap <rule>` is repeatable and replaces the whole rule set. One value may
  contain a comma-separated list of rules.
- `init --help` prints init-specific help and exits `0`.
- Unknown shells, unknown init options, invalid rules, and invalid config files
  exit `2`; profile I/O failures exit `1`.

Rules, the config file, bypass behavior, and the installer are specified in
[Shell wrappers](shell-wrappers.md).

## `emit`

```text
devnotify emit < event.json
```

- Reads one JSON object from stdin and stores it in the local `task_events`
  table. It does not run a command or send a notification.
- Required fields: `type` (`task.started`, `task.completed`, or `task.failed`),
  `task_id`, `title`, and `source`.
- Optional fields: `cwd` (defaults to the current directory), `timestamp_ms`
  (Unix epoch milliseconds; defaults to receipt time), and `details`.
- Unknown fields, malformed JSON, missing fields, empty required values, and
  unsupported event types produce a helpful error and exit `2`.
- Input is limited to 1 MiB. `details` is limited to 64 KiB and other text
  fields to 4096 bytes.
- Database open or write failures print an error and exit `1`.

Example:

```bash
printf '%s' '{"type":"task.completed","task_id":"abc123","title":"Tests","source":"claude-code"}' | devnotify emit
```

## `ui`

```text
devnotify ui
```

- Opens a keyboard-navigable list of up to 50 recent task items. Use the arrow
  keys to move, Enter to show the selected item's details, or Esc to quit.
- Shows the latest event for each `(source, task_id)` pair: `task.started` is
  **Running**, `task.failed` is **Failed**, and `task.completed` is **Completed**.
- Also includes saved command executions, mapping successful runs to
  **Completed** and nonzero exits to **Failed**.
- A non-interactive terminal exits `2`. Store open/read errors exit `1`.
- An empty inbox prints a short message and exits `0`.
- `ui --help` prints the command-specific help.

## `retry`

```text
devnotify retry
```

- Finds the most recent failed command execution and reruns it in its saved
  working directory.
- New command executions preserve the original argument vector, so retries do
  not pass through a shell and keep argument boundaries intact.
- Older history rows predate argv preservation. They are retried by splitting
  the stored command label on whitespace, with a warning that arguments with
  spaces may not be reconstructed exactly.
- The retry is streamed to the terminal, recorded as a new execution, and
  triggers the normal completion alert. Its exit code is returned to the
  caller.
- If there is no failed execution, prints `devnotify: no failed command to
  retry` and exits `1`. Store errors and spawn errors also exit `1`.
- `retry --help` prints retry-specific help. `retry` accepts no other options.

## Exit codes

| Situation | Code |
|---|---|
| Child exited `0` | `0` |
| Child exited non-zero `n` | `n` when `n <= 255`, otherwise `1` |
| `--help`, `--version`, successful `history`/`init`/`emit`/`ui`/`retry` | `0` |
| Missing command, unknown option, invalid flag value | `2` |
| Invalid init rule/config/shell, bare `init` without a terminal | `2` |
| Invalid `emit` payload or `emit` arguments | `2` |
| `ui` without an interactive terminal or with invalid arguments | `2` |
| `retry` with invalid arguments | `2` |
| Spawn failure, stream failure, history store failure, profile I/O failure | `1` |
| `emit` event store failure | `1` |
| `ui` store open/read failure | `1` |
| `retry` when no failed command exists, or on store/spawn failure | `1` |

On Unix, a child killed by a signal is reported as `128 + signal` by the runner;
the CLI then clamps it to a `u8` if necessary.

## Output and errors

- Help and version go to stdout.
- A missing command prints help to stderr and exits `2`.
- Runtime warnings are prefixed with `devnotify: warning: …` on stderr and never
  change the exit code.
- The command label stored in history and shown in notifications is the argv
  joined with single spaces. Arguments containing spaces are not re-quoted.

## Limitations

- No shell-style command string parsing: arguments are passed as a vector.
- No `--config` flag for `NotifyConfig`; alert settings are flags only. The
  shell-wrapper rules have their own file (see [Shell wrappers](shell-wrappers.md)).
- No signal handlers; Ctrl+C behavior is whatever the OS delivers to the process
  group.
- `history` has no filtering, paging, or excerpt display.

## Related docs

- [Command wrapping](command-wrapping.md)
- [Shell wrappers](shell-wrappers.md)
- [Execution history](execution-history.md)
- [CLI module](../modules/cli/main.md)
