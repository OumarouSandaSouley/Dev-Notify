---
title: Terminal inbox
status: implemented
surface: cli
source:
  - crates/devnotify-cli/src/inbox.rs
  - crates/devnotify-core/src/storage.rs
tests:
  - crates/devnotify-cli/src/inbox.rs
  - crates/devnotify-core/tests/storage.rs
related:
  - OUM-5
  - OUM-8
last_updated: 2026-12-14
---

# Terminal inbox

## Purpose

Show recent task activity in a keyboard-navigable terminal list.

## Command

```text
devnotify ui
```

The inbox requires an interactive stdin and stdout. Use Up/Down to move through
items, Enter to show the selected item's details, and Esc to exit. It shows up
to 50 items. An empty store prints a short message and exits successfully.

## Items and state

- For task events, the inbox shows only the latest event for each
  `(source, task_id)` pair. The latest `task.started` event is **Running**,
  `task.failed` is **Failed**, and `task.completed` is **Completed**.
- Saved command executions are included as well. A zero exit code is
  **Completed**; a nonzero exit code is **Failed**.
- Items are ordered newest first by event time or command finish time.
- Each menu row shows the state, title/command, and source. Enter displays the
  source, working directory, and any event details or command exit/duration.

Filtering, a command palette, retry, and Markdown copy are out of scope for this
first inbox version.

## Errors

- Non-interactive use prints an error and exits `2`.
- Store open or query errors print an error and exit `1`.

## Related docs

- [CLI surface](cli.md)
- [Execution history](execution-history.md)
- [Inbox module](../modules/cli/inbox.md)
