---
title: devnotify-cli::main
status: implemented
crate: devnotify-cli
module: main
source:
  - crates/devnotify-cli/src/main.rs
  - crates/devnotify-cli/src/inbox.rs
tests:
  - crates/devnotify-cli/src/main.rs
  - crates/devnotify-cli/src/inbox.rs
  - crates/devnotify-cli/tests/cli.rs
  - crates/devnotify-cli/tests/init.rs
related:
  - OUM-11
  - OUM-17
  - OUM-19
  - OUM-8
  - OUM-20
  - OUM-22
last_updated: 2026-12-14
---

# devnotify-cli::main

## Responsibility

The entire binary: parse argv, run help, version, history, task-event emit,
terminal inbox, shell init, or a wrapped command, wire core services, and map
results to exit codes. The CLI uses `serde`/`toml` for init configuration and
`serde_json` for task event input.

## Internal model

```rust
enum CliAction {
    Help,
    Version,
    InitHelp,
    EmitHelp,
    UiHelp,
    RetryHelp,
    MissingCommand,
    InvalidFlag(String),
    History { limit: usize },
    Init(init::InitOptions),
    Ui,
    Retry,
    Run { config: NotifyConfig, cmd: Vec<String> },
}
```

`parse_args` walks leading arguments:

- `-h` / `--help` / `-V` / `--version` return immediately.
- Boolean flags mutate a fresh `NotifyConfig`.
- `--min-duration` consumes the next argument as `u64` seconds.
- `--` ends option parsing; the remainder is the child command.
- `history` is recognized only at index `0` and delegated to
  `parse_history_args`.
- `emit` is recognized only at index `0`; it reads one JSON event from stdin
  and stores it separately from command execution history.
- `ui` is recognized only at index `0` and delegated to `inbox::run`.
- `retry` is recognized only at index `0` and reruns the most recent failed
  command using its saved working directory and argv when available.
- `init` is recognized only at index `0` and delegated to `parse_init_args`.
- Any other token starts the child command at that index.
- Unknown `-…` options return `InvalidFlag`.

`parse_history_args` accepts only `--limit <usize>` and help.

`parse_init_args` maps `init::parse_args` results:

- `InitRequest::Help` → `InitHelp`.
- `InitRequest::Run(opts)` → `Init(opts)`.
- `Err(message)` → `InvalidFlag(message)`.

Because `init` is only recognized at index `0`, `devnotify npm init` runs `npm
init` as a child command.

## Execution

| Action | Behavior |
|---|---|
| `Help` | Prints help to stdout, exit `0` |
| `Version` | Prints `devnotify <cli> (core <core>)`, exit `0` |
| `InitHelp` | Prints `devnotify init` help to stdout, exit `0` |
| `EmitHelp` | Prints `devnotify emit` help to stdout, exit `0` |
| `UiHelp` | Prints `devnotify ui` help to stdout, exit `0` |
| `RetryHelp` | Prints `devnotify retry` help to stdout, exit `0` |
| `Emit` | Validates a JSON event from stdin and persists it, exit `0` on success |
| `Ui` | Shows recent task states in a keyboard-navigable inbox |
| `Retry` | Reruns the last failed command and records the retry |
| `MissingCommand` | Prints help to stderr, exit `2` |
| `InvalidFlag` | Prints `devnotify: <msg>` to stderr, exit `2` |
| `History` | Opens the store and prints rows, exit `0` or `1` |
| `Init` | Runs `init::run` with `io::stdin().is_terminal()`, exit per `init` |
| `Run` | Executes the command, records history, delivers alerts |

`Run` sequence:

1. Join argv into a label with spaces.
2. `CommandSpec::from_argv`; empty → stderr + exit `2`.
3. Capture `started_at = SystemTime::now()`.
4. `run_command` with `StdStreamSink`; error → stderr + exit `1`.
5. Capture `finished_at = SystemTime::now()`.
6. Best-effort history insert with the current directory; warning on failure.
7. Build `CompletionEvent` and call `deliver_native_alert_with_policy`.
8. Print delivery warnings.
9. Return the child exit code through `to_exit_code`.

## Exit code mapping

`to_exit_code`:

- `0` → `ExitCode::SUCCESS`.
- Otherwise `u8::try_from(code).unwrap_or(1)`, so values above `255` and
  negatives become `1`.

History printing uses:

- Badge `OK  ` or `FAIL`.
- Duration right-aligned in 7 characters.
- `exit=<code>` left-aligned in 3.
- Command label.

## I/O abstraction

`run` takes generic `Write` sinks so unit tests can inject failing writers and
assert exit codes without touching the real terminal. `main` passes `io::stdout()`
and `io::stderr()`.

## Tests

Unit:

- Help, version, missing command, `--`, flag parsing, `--min-duration`.
- History default and custom limit.
- Init parsing: `--help`, shell selection, unknown shell/flag rejection.
- Help/version include the core version.
- Broken stdout returns failure.
- Exit-code clamping for `0`, `1`, `42`, `-1`, `256`.

Integration:

- `--version` and `--help` contain expected text.
- Empty history message.
- Wrapped success forwards stdout and stderr, exit `0`.
- Wrapped failure forwards stderr, exit `7`.
- History then shows `OK`, `FAIL`, and `exit=7`.
- Missing executable fails with a `devnotify:` message.
- `init` print/install/config/error paths are covered in `tests/init.rs`; see
  [init](init.md).

## Related docs

- [CLI surface](../../features/cli.md)
- [Command wrapping](../../features/command-wrapping.md)
- [Shell wrappers](../../features/shell-wrappers.md)
- [init module](init.md)
- [Execution history](../../features/execution-history.md)
- [Configuration](../../features/configuration.md)
