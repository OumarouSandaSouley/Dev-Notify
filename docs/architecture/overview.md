---
title: Architecture overview
status: implemented
source:
  - Cargo.toml
  - crates/devnotify-core/src/lib.rs
  - crates/devnotify-cli/src/main.rs
  - crates/devnotify-cli/src/init/mod.rs
tests:
  - crates/devnotify-core/tests/runner.rs
  - crates/devnotify-core/tests/storage.rs
  - crates/devnotify-cli/tests/cli.rs
  - crates/devnotify-cli/tests/init.rs
related:
  - OUM-11
  - OUM-22
last_updated: 2026-12-10
---

# Architecture overview

## Workspace

```text
dev-notify/
├── Cargo.toml                 # workspace manifest and shared dependency versions
├── crates/
│   ├── devnotify-core/        # library: execution, alerts, persistence
│   └── devnotify-cli/         # binary: argument parsing and wiring
├── assets/                    # icons, sound files, Windows shortcut helper
├── docs/                      # these specs
└── README.md                  # user-facing documentation
```

`devnotify-core` has no dependency on the CLI. The CLI depends on
`devnotify-core` plus `serde` and `toml` (used only by `devnotify init` to read
the wrapper config file). Dependencies flow one way:

```text
devnotify-cli  ──►  devnotify-core
                      ├── runner  ──► excerpt
                      ├── rules   ──► notify, focus, audio
                      ├── notify  ──► audio, runner types
                      ├── storage ──► runner types
                      └── estimate ──► storage types
```

## Run flow

1. `main.rs` parses argv into `CliAction`.
2. `init` is dispatched to `devnotify-cli::init` before any command runs; it
   prints or installs a shell wrapper block and exits.
3. For a wrapped command, it builds a `CommandSpec` from argv.
4. `run_command` spawns the child with inherited stdin and piped stdout/stderr.
   Two threads pump output chunks to a sink; a tee sink feeds the failure excerpt
   ring buffer at the same time.
5. The child is waited on concurrently with the pumps, so neither stream can
   deadlock. Duration is measured with a monotonic `Instant`.
6. The CLI writes the execution to the SQLite history store (best effort).
7. `CompletionEvent` is built and passed to the alert policy, which may suppress
   the alert or deliver desktop and audio alerts in parallel.
8. The CLI exits with the child's exit code (clamped to a `u8`).

```text
argv ─► parse ─► run_command ─► stdout/stderr sink ─► terminal
                      │                    └────────► excerpt buffer
                      ▼
                 RunResult ─► HistoryStore (SQLite)
                      │
                      ▼
              CompletionEvent ─► alert policy ─► desktop + audio
                      │
                      └──────────────► exit code

argv == "init …" ─► init::run ─► render / install wrapper block ─► exit
```

## Key contracts

- **Exit code:** the CLI exits `0` on success and the child's non-zero code
  otherwise, clamped to `1` if it does not fit in `u8`.
- **stdin:** inherited, so interactive prompts still receive input.
- **stdout/stderr:** piped and re-streamed chunk by chunk. They are not TTYs,
  so child color and progress detection may differ from a direct run.
- **Alert failures never fail the command.** Delivery errors are reported as
  warnings on stderr and do not change the exit code.
- **History failures never fail the command.** They also print a warning.
- **Platform code is behind `cfg`:** Windows uses `tauri-winrt-notification` and
  Win32 focus detection; other targets use `notify-rust` and platform probes.

## Data locations

| Data | Location | Override |
|---|---|---|
| Execution history | OS local data dir for `devnotify` + `history.db` | `DEVNOTIFY_HISTORY_DB` |
| Shell-wrapper rules | `%APPDATA%\devnotify\config.toml` (Windows) or `$XDG_CONFIG_HOME/devnotify/config.toml` / `~/.config/devnotify/config.toml` | `DEVNOTIFY_CONFIG` |
| Notification icons | OS temp dir + `devnotify/success.png` or `failure.png` | — |

The history path comes from `directories::ProjectDirs` with qualifier `dev`,
organization `devnotify`, application `devnotify`. The exact path is platform
specific; do not hard-code it in docs or tests.

The wrapper config file is separate from notification settings. A missing file
means built-in wrapper defaults; installed wrappers bake the rules in, so editing
the file requires re-running `devnotify init <shell> --install`.

## Versioning

- Workspace version lives in `Cargo.toml` under `[workspace.package]`.
- `devnotify-core` exposes `CORE_VERSION`; the CLI prints it alongside its own
  `CLI_VERSION` in `--version`.
- Both crates share the workspace version today.

## Constraints

- One binary: everything must fit in `devnotify`.
- `devnotify-core` stays frontend-agnostic and free of CLI concerns.
- No async runtime; concurrency is scoped OS threads.
- Notification and audio delivery are best effort.
- No network calls exist in the current Rust code.

## Related docs

- [Assets](assets.md)
- [Testing](testing.md)
- [Command wrapping](../features/command-wrapping.md)
- [Shell wrappers](../features/shell-wrappers.md)
- [Execution history](../features/execution-history.md)
