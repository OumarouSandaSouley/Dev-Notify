---
title: Command wrapping
status: implemented
surface: cli
source:
  - crates/devnotify-cli/src/main.rs
  - crates/devnotify-core/src/runner.rs
  - crates/devnotify-core/src/excerpt.rs
tests:
  - crates/devnotify-core/tests/runner.rs
  - crates/devnotify-cli/tests/cli.rs
related:
  - OUM-12
  - OUM-13
  - OUM-17
last_updated: 2026-12-10
---

# Command wrapping

## Purpose

Run a command normally while devnotify watches it: forward output live, measure
duration, keep a failure excerpt, record history, and alert on completion.

## Behavior

1. The child is spawned with:
   - `stdin` inherited from the parent terminal.
   - `stdout` and `stderr` piped to devnotify.
2. Two reader threads forward 8 KiB chunks to the terminal as they arrive and
   simultaneously tee them into the failure excerpt buffer.
3. The child is waited on concurrently with the readers, so a full pipe cannot
   deadlock either stream.
4. Duration is measured with a monotonic clock from immediately before spawn to
   after wait.
5. The exit code is taken from the OS status. If the process was terminated by a
   signal on Unix, the code is `128 + signal`.
6. The run is recorded in SQLite (best effort) and the alert policy runs.

## I/O contract

| Stream | Behavior |
|---|---|
| stdin | Inherited. Interactive prompts keep working. |
| stdout | Piped, forwarded chunk by chunk, flushed per chunk. |
| stderr | Piped, forwarded chunk by chunk, flushed per chunk. |

Because stdout/stderr are pipes, the child does not see a TTY:

- Color auto-detection may disable colors.
- Progress bars that require a TTY may not render.
- `docker run -it` fails because it requires a TTY on stdin/stdout.
- Interactive TUI programs may misbehave.

`stdin` being inherited is not enough for tools that check `isatty` on stdout.

## Success and failure

- Exit code `0` → `Succeeded`.
- Any other exit code → `Failed`.
- A failed run produces a failure excerpt (see [Failure excerpt](failure-excerpt.md)).
- A successful run never produces an excerpt.

## Errors

| Condition | Result |
|---|---|
| Empty or whitespace-only command | `devnotify: no command provided`, exit `2` |
| Program cannot be spawned | `devnotify: failed to start '<program>': <io error>`, exit `1` |
| Reading or forwarding a stream fails | `devnotify: failed streaming child stdout/stderr: <io error>`, exit `1` |
| Waiting on the child fails | `devnotify: failed while waiting for command: <io error>`, exit `1` |
| History write fails | Warning only; the command result is unchanged |
| Alert delivery fails | Warning only; the command result is unchanged |

## Cancellation

There is no custom signal handling. Ctrl+C is delivered by the OS/console to the
process group, which normally includes the child. devnotify does not intercept,
delay, or translate signals, and it does not write history for a run that never
completes normally.

## Examples

```bash
devnotify cargo build
devnotify npm test
devnotify --no-sound docker compose up --build
devnotify --suppress-quick-success --min-duration 10 -- cargo test
```

## Limitations

- No shell expansion; args are passed as a vector.
- No `cwd` or env overrides exposed on the CLI, even though `CommandSpec` supports
  them for library callers.
- No TTY passthrough mode.
- The command label is unquoted argv joined by spaces.

## Related docs

- [Runner module](../modules/core/runner.md)
- [Excerpt module](../modules/core/excerpt.md)
- [Alert policy](alert-policy.md)
- [Execution history](execution-history.md)
