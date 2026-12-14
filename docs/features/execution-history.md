---
title: Execution history
status: implemented
surface: cli+library
source:
  - crates/devnotify-core/src/storage.rs
  - crates/devnotify-cli/src/main.rs
tests:
  - crates/devnotify-core/tests/storage.rs
  - crates/devnotify-cli/tests/cli.rs
related:
  - OUM-15
  - OUM-19
  - OUM-20
last_updated: 2026-12-14
---

# Execution history

## Purpose

Keep a durable local record of wrapped runs so you can review what ran, how long
it took, and whether it failed.

## Storage

- Embedded SQLite via `rusqlite` with the `bundled` feature.
- Command executions use the `executions` table; externally emitted task events
  use a separate `task_events` table. The current schema version is `3` in
  `PRAGMA user_version`.
- WAL journal mode, `synchronous = NORMAL`, `busy_timeout = 5000 ms`,
  `foreign_keys = ON`.
- Primary key is a 26-character ULID generated at insert time.
- Timestamps are Unix epoch milliseconds in UTC.

`task_events` stores a ULID, event type, task ID, title, source, working
directory, optional details, event timestamp, and receipt timestamp. Its event
types are constrained to `task.started`, `task.completed`, and `task.failed`.
Task events are not command execution records and do not appear in `history`.
Command rows also store the original argv as JSON in nullable
`command_argv_json`, allowing `devnotify retry` to preserve argument boundaries.
Rows created before schema version 3 have no saved argv.

### Schema

```sql
CREATE TABLE executions (
    id              TEXT PRIMARY KEY NOT NULL,   -- ULID
    command         TEXT NOT NULL,               -- argv joined by spaces
    cwd             TEXT NOT NULL,
    status          TEXT NOT NULL CHECK (status IN ('succeeded', 'failed')),
    exit_code       INTEGER NOT NULL,
    duration_ms     INTEGER NOT NULL,
    failure_excerpt TEXT,                        -- only for failures
    started_at_ms   INTEGER NOT NULL,
    finished_at_ms  INTEGER NOT NULL,
    command_argv_json TEXT                    -- nullable original argv as JSON
);

CREATE INDEX idx_executions_started_at
    ON executions (started_at_ms DESC, id DESC);

CREATE INDEX idx_executions_command_started_at
    ON executions (command, started_at_ms DESC, id DESC);
```

## Location

`HistoryStore::default_db_path()` resolves:

1. `DEVNOTIFY_HISTORY_DB` when set and non-empty (exact file path).
2. Otherwise the OS local data dir from `directories::ProjectDirs` plus
   `history.db`.

The parent directory is created automatically.

## Write path

The CLI records a run only after `run_command` returns `Ok`:

- Command label (argv joined by spaces).
- Current working directory.
- Status and exit code.
- Monotonic duration in milliseconds.
- Failure excerpt, if any.
- Wall-clock start and finish times.
- Original argv, saved as JSON for accurate retries.

Write failures print `devnotify: warning: failed to save history: …` and do not
change the command exit code. A run that fails to spawn is not recorded.

## Read path

| Method | Result |
|---|---|
| `list_recent(limit)` | Newest first by `started_at_ms DESC, id DESC` |
| `last_failed()` | Most recent row with `status = 'failed'` |
| `recent_for_command(command, limit)` | Exact command match, newest first |

`list_recent` is used by `devnotify history` and the terminal inbox. The inbox
also calls `list_latest_task_events`, which returns the latest state for every
`(source, task_id)` pair.

## Queries and paging

- `history` defaults to 20 rows; `--limit` changes the count.
- There is no offset, cursor, date filter, status filter, or text search.
- There is no delete, prune, export, or retention policy. The database grows
  until the user removes it.
- The full failure excerpt is stored but not displayed by `history`.

## Concurrency

- Each process opens its own connection.
- WAL allows concurrent readers with one writer.
- A 5-second busy timeout absorbs short write contention.
- Inserts are single statements; there is no batch or transaction API.

## Migration

`migrate` runs inside a transaction and sets `user_version` to the current
schema version. Versions `>= 3` are left untouched; older versions gain the
task event table and then the nullable argv column. Future schema changes need
a new version branch and a migration check against an existing database.

## Limitations

- No encryption or redaction. The command string and failure excerpt are stored
  verbatim.
- No maximum database size.
- `cwd` is captured with `to_string_lossy`, so non-UTF-8 paths are lossy.
- No query for success/failure counts or aggregate durations, even though the
  data supports it.

## Related docs

- [Storage module](../modules/core/storage.md)
- [CLI surface](cli.md)
- [Failure excerpt](failure-excerpt.md)
