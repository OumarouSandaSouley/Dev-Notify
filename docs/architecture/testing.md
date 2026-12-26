---
title: Testing
status: implemented
source:
  - crates/devnotify-core/tests/
  - crates/devnotify-cli/tests/
  - crates/devnotify-core/src/
  - crates/devnotify-cli/src/
tests:
  - crates/devnotify-core/tests/runner.rs
  - crates/devnotify-core/tests/storage.rs
  - crates/devnotify-core/tests/events.rs
  - crates/devnotify-cli/tests/cli.rs
  - crates/devnotify-cli/tests/init.rs
related:
  - OUM-11
  - OUM-22
  - OUM-36
  - OUM-37
last_updated: 2026-12-26
---

# Testing

## Commands

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
python -m unittest discover -s scripts/tests
python scripts/capability-matrix/check_matrix.py
```

The repository has no CI configuration committed; these are the expected local
gates.

## Test map

| Area | Unit tests | Integration tests |
|---|---|---|
| Exit status / config defaults | `crates/devnotify-core/src/lib.rs` | — |
| Runner | `crates/devnotify-core/src/runner.rs` | `crates/devnotify-core/tests/runner.rs` |
| Failure excerpt | `crates/devnotify-core/src/excerpt.rs` | `crates/devnotify-core/tests/runner.rs` |
| Notifications | `crates/devnotify-core/src/notify.rs` | — |
| Audio | `crates/devnotify-core/src/audio.rs` | — |
| Alert policy | `crates/devnotify-core/src/rules.rs` | — |
| Focus detection | `crates/devnotify-core/src/focus.rs` | — |
| Estimation | `crates/devnotify-core/src/estimate.rs` | — |
| Event protocol | — | `crates/devnotify-core/tests/events.rs` (also validates `schemas/events/v1/`) |
| Control commands | — | `crates/devnotify-core/tests/commands.rs` (also validates `schemas/commands/v1/`) |
| History | — | `crates/devnotify-core/tests/storage.rs` |
| CLI parsing and wiring | `crates/devnotify-cli/src/main.rs` | `crates/devnotify-cli/tests/cli.rs` |
| Shell wrappers (`init`) | `crates/devnotify-cli/src/init/` (rules, scripts, installer, mod, config) | `crates/devnotify-cli/tests/init.rs` |

## Integration-test hooks

Tests spawn helper processes instead of mocking the OS:

| Variable | Used by | Purpose |
|---|---|---|
| `DEVNOTIFY_CORE_RUNNER_TEST_MODE` | `tests/runner.rs` | Selects child behavior: stream before exit, flood streams, exit 42, cwd check, ANSI failure, dual-stream failure. |
| `DEVNOTIFY_CLI_TEST_MODE` | `crates/devnotify-cli/tests/cli.rs` | Selects success or exit-7 child behavior. |
| `DEVNOTIFY_HISTORY_DB` | CLI and storage | Redirects the SQLite file to a temp path. Always set this in tests. |
| `DEVNOTIFY_CONFIG` | `init` and `tests/init.rs` | Points the wrapper config loader at a temp file (or a missing one) so tests never read the real user config. |

Each integration test re-executes its own test binary with `env!("CARGO_BIN_EXE_devnotify")`
or `current_exe()` and a mode variable. This keeps tests hermetic and avoids
shell-specific quoting.

## What is covered

- Output is forwarded before the child exits, not buffered until exit.
- Large output on both streams does not deadlock (256 KiB per stream).
- Exit codes propagate, including `42` and failure status.
- Failure excerpts keep the last 30 clean lines across both streams, strip ANSI,
  and handle carriage-return progress overwrites.
- WAL mode persists records across reopen; queries are newest first.
- Event protocol: all ten examples (nine event types plus base64 output) validate
  against the v1 JSON Schema and `EventEnvelope::validate` and round-trip through
  serde; unknown fields are tolerated; unsupported versions, unknown types and
  enum values, missing fields, invalid IDs/sources/timestamps, and invalid
  payload values are rejected; sequencing, gap reporting, deduplication,
  `event_id` and sequence conflicts, multi-run sessions, and ordering are covered.
- Control commands: all five examples validate against the v1 JSON Schema and
  `ControlCommand::validate` and round-trip through serde; unknown fields are
  tolerated; optional fields are omitted when absent; invalid versions, ids,
  timestamps, deadlines, agents, text bounds, interrupt without `run_id`, and
  decision values are rejected; ledger tests cover lifecycle transitions,
  terminal immutability, replay without duplicate execution, changed
  target/payload/idempotency conflicts, owner-scoped keys, deadline expiry, and
  local-versus-remote decision conflicts.
- Desktop and audio delivery are isolated: one failing channel does not block the
  other, and neither fails the command.
- Alert policy boundaries: suppression is strict (`2999ms` suppressed, `3000ms`
  notified), failures are never quick-success-suppressed, unknown focus allows
  delivery.
- CLI: help/version, empty history, populated history, exit-code passthrough,
  missing executable, invalid flags.
- `init`: rendered blocks for bash/zsh and PowerShell, rule parsing/normalization,
  marker-block install/replace/idempotency/backups, CRLF preservation, config and
  `--wrap` precedence, invalid config/rule/shell/flag exit codes, wizard family
  selection, and the non-interactive wizard guard. Arrow-key menus are not
  driven in CI.

## What is not covered

- Real OS notifications (toasts, D-Bus, macOS Notification Center) and real audio
  output. Backends are exercised through mock traits only.
- Focus detection on a real foreground window; only “does not panic” is asserted.
- Windows shortcut install and branding.
- `estimate` is unit-tested but not integrated with any CLI surface.
- The event protocol is tested as a library contract only; it is not wired into
  the runner, CLI, SQLite history, relay, or mobile app. Tracker state is
  in-memory and has no persistence tests, and there are no property-based or
  fuzz tests for the schema or validator.
- The control-command contract is tested as a library contract only; it is not
  wired into the local service, relay, or mobile app. `CommandLedger` state is
  in-memory with no persistence, authentication, or target-verification tests,
  and there are no property-based or fuzz tests for the schema or validator.
- Generated wrapper scripts are not executed by `cargo test`; they are validated
  manually by sourcing them against stub binaries in bash and PowerShell.
- PowerShell 7 (`pwsh`), zsh, Linux, and macOS profile installation paths; CI has
  no runners for them.
- No benchmarks or stress tests beyond the 256 KiB deadlock test.

## Manual smoke checks

```bash
cargo run -p devnotify-cli -- --version
cargo run -p devnotify-cli -- --help
cargo run -p devnotify-cli -- --no-desktop --no-sound -- echo hello
cargo run -p devnotify-cli -- history
cargo run -p devnotify-cli -- init bash
cargo run -p devnotify-cli -- init powershell
cargo run -p devnotify-core --example preview_alert -- success
cargo run -p devnotify-core --example preview_alert -- failure
```

`preview_alert` bypasses the policy and uses the native backends directly, which
makes it the fastest way to verify notifications and chimes after a change.

`init` print mode can be validated without touching a profile: on bash/zsh,
`eval "$(cargo run -q -p devnotify-cli -- init bash)"` then call a wrapped
command; on PowerShell,
`Invoke-Expression ((& devnotify init powershell) -join "`n")`. Use stub
executables earlier on `PATH` to see whether a call was wrapped. Test `--install`
only with `--profile <temp path>`.

## Adding tests

- Pure logic belongs in the module's `#[cfg(test)]` block.
- Process, SQLite, and binary behavior belongs in `tests/`.
- Anything platform-specific must degrade to a skip, not a failure, when the OS
  capability is unavailable.
- Never write to the real history database or a real profile in tests.

## Capability matrix checks

The Python tests validate the five-agent matrix, evidence and fallback fields,
redaction rules, scenario references, and synchronization of the generated
architecture tables. They do not exercise signed-in model turns, GUI sessions,
real approval requests, or install hooks. Run the Windows probes separately
using the commands in [Agent capability matrix](agent-capability-matrix.md).
