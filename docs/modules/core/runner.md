---
title: devnotify-core::runner
status: implemented
crate: devnotify-core
module: runner
source:
  - crates/devnotify-core/src/runner.rs
  - crates/devnotify-core/src/excerpt.rs
tests:
  - crates/devnotify-core/src/runner.rs
  - crates/devnotify-core/tests/runner.rs
related:
  - OUM-12
  - OUM-13
  - OUM-17
last_updated: 2026-12-10
---

# devnotify-core::runner

## Responsibility

Local lifecycle events are collected by default. See [runner events](../../features/runner-events.md)
for configuration, privacy, and buffer behavior.

Executes one child process with real-time output forwarding, monotonic timing,
and failure-excerpt capture. It does not decide whether to notify, does not write
history, and does not parse CLI arguments.

## Public API

| Item | Kind | Contract |
|---|---|---|
| `OutputStream` | enum | `Stdout` / `Stderr`; `Display` gives lowercase names |
| `OutputSink` | trait | Receives `write_chunk(stream, bytes)`; must be `Send + Sync` |
| `StdStreamSink` | struct | Writes to the process stdout/stderr and flushes each chunk |
| `CommandSpec` | struct | `program`, `args`, `cwd`, `envs` |
| `CommandSpec::new` | fn | Program only |
| `CommandSpec::from_argv` | fn | Splits first item as program; rejects empty/blank |
| `CommandSpec::args` | builder | Appends args |
| `CommandSpec::cwd` | builder | Sets child working directory |
| `CommandSpec::env` | builder | Adds one environment variable |
| `RunResult` | struct | `exit_code`, `status`, `duration`, `failure_excerpt` |
| `RunError` | enum | `EmptyCommand`, `SpawnFailed`, `WaitFailed`, `StreamIo` |
| `run_command` | fn | Runs the spec against a sink |

## Behavior

- stdin is inherited; stdout and stderr are piped.
- One scoped thread per available stream reads 8 KiB chunks and forwards them.
- A tee sink pushes the same bytes into `FailureExcerptBuffer` before forwarding.
- The child is waited on **inside the same scope** as the readers, so a full pipe
  cannot deadlock either side.
- Duration is `Instant::now()` immediately before spawn to after `wait` returns.
- Exit code: `status.code()` when available; on Unix, `128 + signal` for signal
  termination; otherwise `1`.
- `failure_excerpt` is `Some` only for a non-zero exit with at least one line.
- `EmptyCommand` is returned before spawning when the program is blank.

## Error handling

| Error | Trigger |
|---|---|
| `EmptyCommand` | Empty argv or whitespace-only program |
| `SpawnFailed { program, source }` | `Command::spawn` failed |
| `WaitFailed(io::Error)` | `wait` failed |
| `StreamIo { stream, source }` | Read or sink write failed |

Stream and wait errors are surfaced; partial output already forwarded stays on
the terminal. Reader-thread panics become `StreamIo` with `io::Error::other`.

## Threading

- `std::thread::scope` owns the reader threads.
- Sink implementations must be thread-safe because stdout and stderr readers can
  call concurrently.
- `FailureExcerptBuffer` serializes access with a `Mutex`.

## Not exposed

- No timeout or kill API.
- No stdout/stderr merging; they remain separate streams.
- `cwd` and envs are available to library callers but not to the CLI.
- No TTY passthrough.

## Tests

Unit:

- Rejects empty/blank argv.
- Parses program and args.
- Returns `SpawnFailed` for a nonexistent binary.

Integration (`tests/runner.rs`):

- Output arrives before the child exits on both streams.
- Elapsed time is at least the child sleep.
- 256 KiB per stream drains without deadlock.
- Exit `42` is reported with a failure excerpt containing stderr.
- Failure excerpt is absent on success and capped at 30 lines on failure.
- ANSI is stripped; both streams contribute.
- `cwd` override is honored.

## Related docs

- [Command wrapping](../../features/command-wrapping.md)
- [Excerpt module](excerpt.md)
- [Failure excerpt](../../features/failure-excerpt.md)
