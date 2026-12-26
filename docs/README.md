---
title: devnotify documentation
status: implemented
source:
  - docs/
  - crates/
last_updated: 2026-12-25
---

# devnotify documentation

## Distribution

- [npm naming and migration plan](distribution/npm-migration.md)
- [npm package and manual publication](distribution/npm-package.md)
- [crates.io publication](distribution/crates-io.md)
- [WinGet publication](distribution/winget.md)
- [Homebrew distribution](distribution/homebrew.md)
- [Scoop package](distribution/scoop.md)
- [Windows release builds](distribution/windows-builds.md)
- [Manual multi-platform release builds](distribution/multiplatform-builds.md)
- [Manual GitHub Releases](distribution/github-releases.md)

Internal specifications for devnotify, kept alongside the code. This folder is the
reference for future user documentation and for agents working on the repository.

## Source of truth

The Rust code in `crates/` is the source of truth. If a document and the code
disagree, the code wins and the document is stale. The top-level `README.md` is
user-facing and was corrected on 2026-12-10 to match the Rust implementation.

## Status legend

| Status | Meaning |
|---|---|
| `implemented` | Shipped and reachable from the CLI, desktop app, or library API. |
| `library-only` | Implemented and tested in `devnotify-core`, but not surfaced in the CLI yet. |
| `partial` | Some behavior ships, but a documented part is missing. |
| `planned` | Designed, not built. Not used yet: this folder only covers existing code. |
| `deprecated` | Kept for compatibility; do not build on it. |

## Layout

```text
docs/
├── README.md                 # this index
├── features/                 # user-facing behavior
│   ├── cli.md
│   ├── terminal-inbox.md
│   ├── command-wrapping.md
│   ├── configuration.md
│   ├── shell-wrappers.md
│   ├── failure-excerpt.md
│   ├── desktop-notifications.md
│   ├── audio-alerts.md
│   ├── alert-policy.md
│   ├── execution-history.md
│   ├── desktop-companion.md
│   ├── progress-estimation.md
│   ├── event-protocol.md
│   └── control-commands.md
├── modules/                  # code units ("unit pieces")
│   ├── core/
│   │   ├── lib.md
│   │   ├── runner.md
│   │   ├── excerpt.md
│   │   ├── estimate.md
│   │   ├── events.md
│   │   ├── commands.md
│   │   ├── focus.md
│   │   ├── notify.md
│   │   ├── rules.md
│   │   ├── audio.md
│   │   └── storage.md
│   ├── cli/
│       ├── main.md
│       ├── inbox.md
│       └── init.md
│   └── desktop/
│       └── main.md
├── architecture/
│   ├── overview.md
│   ├── assets.md
│   ├── agent-capability-matrix.md
│   └── testing.md
└── templates/
    ├── feature-spec.md
    └── module-spec.md
```

Feature docs describe **observable behavior**. Module docs describe **public API,
invariants, and implementation notes**. They intentionally link to each other
instead of duplicating content.

## Inventory

| Feature | Status | Primary module | Linear |
|---|---|---|---|
| CLI surface | `implemented` | [cli/main](modules/cli/main.md) | OUM-5, OUM-8, OUM-11, OUM-17, OUM-19, OUM-20 |
| Terminal inbox | `implemented` | [cli/inbox](modules/cli/inbox.md) | OUM-8 |
| Command wrapping | `implemented` | [runner](modules/core/runner.md) | OUM-12, OUM-17 |
| Configuration | `partial` | [lib](modules/core/lib.md) | — |
| Shell wrappers | `implemented` | [cli/init](modules/cli/init.md) | OUM-22 |
| Failure excerpt | `implemented` | [excerpt](modules/core/excerpt.md) | OUM-13 |
| Desktop notifications | `implemented` | [notify](modules/core/notify.md) | OUM-14, OUM-21 |
| Audio alerts | `implemented` | [audio](modules/core/audio.md) | OUM-14, OUM-21 |
| Alert policy | `implemented` | [rules](modules/core/rules.md) | OUM-16 |
| Execution history | `implemented` | [storage](modules/core/storage.md) | OUM-15, OUM-19 |
| Desktop companion | `implemented` | [desktop/main](modules/desktop/main.md) | OUM-6 |
| Agent capability matrix | `implemented` | [agent-capability-matrix](architecture/agent-capability-matrix.md) | OUM-35 |
| Progress estimation | `library-only` | [estimate](modules/core/estimate.md) | OUM-18 |
| Event protocol | `library-only` | [events](modules/core/events.md) | OUM-36 |
| Control commands | `library-only` | [commands](modules/core/commands.md) | OUM-37 |

## Metadata

Every document starts with YAML front matter:

```yaml
---
title: Command wrapping
status: implemented
surface: cli
source:
  - crates/devnotify-core/src/runner.rs
  - crates/devnotify-cli/src/main.rs
tests:
  - crates/devnotify-core/tests/runner.rs
  - crates/devnotify-cli/tests/cli.rs
related:
  - OUM-12
  - OUM-17
last_updated: 2026-12-10
---
```

- `source` lists the files that define the behavior.
- `tests` lists the files that verify it.
- `related` lists Linear issue identifiers.
- `last_updated` changes whenever the spec changes.

## Update workflow

When starting or finishing a Linear issue:

1. Find the feature doc and the module doc(s) it touches.
2. Update the **behavior** in the feature doc and the **API/invariants** in the module doc.
3. Add new files only when a new feature or code unit appears.
4. Update the inventory table above.
5. Bump `last_updated` and add the issue identifier to `related`.
6. If the change alters user-facing behavior, update `README.md` too.
7. If the issue is not implemented yet, do not create a `planned` doc unless asked;
   keep the gap listed below.

## Known gaps and drift

These are real, as of 2026-12-10:

- No notification configuration file loader. `NotifyConfig` defaults exist in code
  and flags override them at runtime, but `.devnotifyrc` described by older docs
  does not exist. The shell-wrapper rule file is separate and does exist.
- `estimate` (rolling baselines, progress, slowdown) is not used by the CLI.
- The event protocol (`events`, schemas under `schemas/events/v1/`) is not wired
  into the runner, CLI, SQLite history, relay, or mobile app yet. `devnotify
  emit` still uses its older task-event format.
- The control-command contract (`commands`, schemas under
  `schemas/commands/v1/`) is not wired into the local service, relay, or mobile
  app yet; `CommandLedger` is an in-memory reference only.
- `history` only lists recent runs; it does not show the stored failure excerpt in full.
- History has no retention limit or pruning.
- The terminal inbox has no filtering, command palette, inline retry, or Markdown copy yet (tracked as follow-up work to OUM-8).
- Shell wrappers are generated per shell; there is no fish or nushell support,
  and no uninstall flag (delete the managed block instead). Command Prompt is
  supported on Windows via AutoRun.
- Windows branding shortcut is a standalone script; the CLI has no `--install-shortcut` flag.
- The runner pipes child `stdout`/`stderr`, so wrapped commands do not see a TTY
  on those streams; stdin is inherited.
