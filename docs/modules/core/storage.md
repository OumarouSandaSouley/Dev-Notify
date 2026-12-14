---
title: devnotify-core::storage
status: implemented
crate: devnotify-core
module: storage
source:
  - crates/devnotify-core/src/storage.rs
tests:
  - crates/devnotify-core/tests/storage.rs
related:
  - OUM-15
  - OUM-19
  - OUM-8
  - OUM-20
last_updated: 2026-12-14
---

# devnotify-core::storage

## Responsibility

Owns the embedded SQLite history: schema, pragmas, migrations, inserts, and
queries. It does not format output for the CLI and does not decide what to store;
the caller supplies `NewExecution`.

## Public API

| Item | Kind | Contract |
|---|---|---|
| `StorageError` | enum | `DataDirUnavailable`, `CreateDir`, `Sqlite`, `SerializeCommandArgs`, `InvalidRecord` |
| `NewExecution` | struct | Insert payload |
| `NewTaskEvent` | struct | Insert payload for externally emitted task events |
| `TaskEventRecord` | struct | Persisted task event row |
| `NewExecution::from_run_result` | fn | Builds payload from `RunResult` + wall-clock times |
| `ExecutionRecord` | struct | Decoded row |
| `HistoryStore` | struct | Owns one `rusqlite::Connection` |
| `HistoryStore::default_db_path` | fn | `DEVNOTIFY_HISTORY_DB` or OS data dir + `history.db` |
| `HistoryStore::open_default` | fn | Opens the default path |
| `HistoryStore::open` | fn | Opens/creates a store at a path |
| `HistoryStore::path` | fn | Returns the opened file path |
| `HistoryStore::journal_mode` | fn | Queries the active journal mode |
| `record_execution` | fn | Inserts and returns the decoded record |
| `record_execution_with_args` | fn | Inserts an execution with original argv for retry |
| `record_task_event` | fn | Inserts and returns a task event record |
| `list_recent` | fn | Newest first, limited |
| `list_latest_task_events` | fn | Latest event per `(source, task_id)`, newest first |
| `last_failed` | fn | Most recent failed row |
| `last_failed_with_args` | fn | Latest failure with optional saved argv |
| `recent_for_command` | fn | Exact command match, newest first |
| `system_time_to_unix_ms` | fn | UTC epoch milliseconds; pre-epoch is negative |

## Pragmas

Applied on every open:

```text
journal_mode = WAL
synchronous  = NORMAL
busy_timeout = 5000
foreign_keys = ON
```

`journal_mode` is verified by integration tests.

## Schema and migration

- Version constant: `SCHEMA_VERSION = 3`.
- `migrate` reads `PRAGMA user_version`; `>= 3` is a no-op.
- Version `< 1` creates the execution table and indexes.
- Version `< 2` creates the task event table and indexes.
- Version `< 3` adds nullable `command_argv_json` to `executions`.
- Migrations run in a transaction and set `user_version = 3`.

Schema details are in [Execution history](../../features/execution-history.md).

## Behavior

- IDs are ULIDs generated per insert; lexicographic order matches time order.
- `duration_ms` is converted to `i64` with saturation.
- `status` is stored as `succeeded` / `failed` and validated by a `CHECK`.
- Decoding rejects unknown status strings and unparsable ULIDs with
  `InvalidRecord`.
- `list_recent` orders by `started_at_ms DESC, id DESC`.
- New executions preserve argv as JSON; older rows return no saved argv.
- `open` creates the parent directory when it is non-empty.
- Each store holds one connection; the struct is not `Clone`.

## Errors

| Variant | Meaning |
|---|---|
| `DataDirUnavailable` | `ProjectDirs` returned `None` |
| `CreateDir { path, source }` | Parent directory creation failed |
| `Sqlite(rusqlite::Error)` | Any SQLite failure |
| `SerializeCommandArgs(serde_json::Error)` | Original argv serialization failed |
| `InvalidRecord { field, value }` | Stored value failed domain parsing |

`StorageError` implements `Display` and `std::error::Error` with sources where
available.

## Tests

Integration only (`tests/storage.rs`):

- WAL mode and persistence across reopen.
- Two records survive with correct fields and ordering.
- `last_failed` picks the newest failure.
- `recent_for_command` filters exactly and orders newest first.
- `list_recent` honors the limit.
- `NewExecution::from_run_result` maps fields and timestamps.
- Default path ends with `history.db`.

## Limitations

- Current schema version is `3`; future schema changes need another migration.
- No retention, pruning, or vacuum helper.
- No transaction/batch insert API.
- No encryption or redaction.
- No pagination beyond `limit`.
- `cwd` is stored lossily.

## Related docs

- [Execution history feature](../../features/execution-history.md)
- [Estimate module](estimate.md)
- [Runner module](runner.md)
