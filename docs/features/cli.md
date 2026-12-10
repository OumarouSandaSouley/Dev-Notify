---
title: CLI surface
status: implemented
surface: cli
source:
  - crates/devnotify-cli/src/main.rs
tests:
  - crates/devnotify-cli/src/main.rs
  - crates/devnotify-cli/tests/cli.rs
related:
  - OUM-11
  - OUM-17
  - OUM-19
last_updated: 2026-12-10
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
```

There are no other subcommands today. `init`, `emit`, and `retry` do not exist.

## Argument parsing

Parsing is hand-written and order-sensitive:

1. Leading arguments are scanned as `devnotify` options until the first
   non-option token.
2. That token and everything after it become the child command, **including
   anything that looks like a `devnotify` flag**.
3. `--` forces the end of option parsing; the rest is the child command.
4. `history` is recognized only as the **first** argument.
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

## Exit codes

| Situation | Code |
|---|---|
| Child exited `0` | `0` |
| Child exited non-zero `n` | `n` when `n <= 255`, otherwise `1` |
| `--help`, `--version`, successful `history` | `0` |
| Missing command, unknown option, invalid flag value | `2` |
| Spawn failure, stream failure, history store failure | `1` |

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
- No `--config` flag and no config file.
- No signal handlers; Ctrl+C behavior is whatever the OS delivers to the process
  group.
- `history` has no filtering, paging, or excerpt display.

## Related docs

- [Command wrapping](command-wrapping.md)
- [Execution history](execution-history.md)
- [CLI module](../modules/cli/main.md)
