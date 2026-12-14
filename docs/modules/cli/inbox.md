---
title: devnotify-cli::inbox
status: implemented
crate: devnotify-cli
module: inbox
source:
  - crates/devnotify-cli/src/inbox.rs
  - crates/devnotify-core/src/storage.rs
tests:
  - crates/devnotify-cli/src/inbox.rs
  - crates/devnotify-core/tests/storage.rs
related:
  - OUM-8
last_updated: 2026-12-14
---

# devnotify-cli::inbox

## Responsibility

Loads recent task event states and command execution records, maps them to
display items, and renders the interactive terminal inbox.

## State mapping

| Input | Display state |
|---|---|
| Latest `task.started` event | `RUNNING` |
| Latest `task.failed` event | `FAILED` |
| Latest `task.completed` event | `COMPLETED` |
| Successful command execution | `COMPLETED` |
| Failed command execution | `FAILED` |

The event query returns one latest event per `(source, task_id)` pair. The UI
merges at most 50 events and 50 executions, sorts the combined rows newest
first, then displays the first 50.

## Interaction

- Up/Down changes the highlighted row.
- Enter shows that row's source, working directory, and details.
- Esc closes the inbox.
- stdin and stdout must both be terminals; otherwise the command exits `2`.

Filtering, command palette, retry, and Markdown copy are deferred.

## Errors

Store open/query and terminal interaction failures are reported to stderr and
exit `1`.

## Related docs

- [Terminal inbox feature](../../features/terminal-inbox.md)
- [CLI entrypoint](main.md)
- [Storage module](../core/storage.md)
