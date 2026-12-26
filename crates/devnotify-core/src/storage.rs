//! Embedded SQLite execution history store (WAL mode) for `devnotify`.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use directories::ProjectDirs;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row};
use ulid::Ulid;

use crate::runner::RunResult;
use crate::ExecutionStatus;

const SCHEMA_VERSION: i64 = 3;

/// Errors returned by [`HistoryStore`] initialization, migration, or queries.
#[derive(Debug)]
pub enum StorageError {
    /// Could not resolve an OS-appropriate local data directory.
    DataDirUnavailable,
    /// Creating the parent directory for the SQLite database failed.
    CreateDir {
        /// Directory path that failed to create.
        path: PathBuf,
        /// Underlying I/O error.
        source: io::Error,
    },
    /// SQLite database or query error.
    Sqlite(rusqlite::Error),
    /// Failed to serialize the original command arguments for retry.
    SerializeCommandArgs(serde_json::Error),
    /// Stored column value could not be parsed into the expected domain type.
    InvalidRecord {
        /// Column/field name.
        field: &'static str,
        /// Raw stored value.
        value: String,
    },
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DataDirUnavailable => {
                f.write_str("could not determine local data directory for devnotify")
            }
            Self::CreateDir { path, source } => {
                write!(
                    f,
                    "failed to create history directory '{}': {source}",
                    path.display()
                )
            }
            Self::Sqlite(err) => write!(f, "sqlite error: {err}"),
            Self::SerializeCommandArgs(err) => {
                write!(f, "failed to serialize command arguments: {err}")
            }
            Self::InvalidRecord { field, value } => {
                write!(f, "invalid stored value for '{field}': '{value}'")
            }
        }
    }
}

impl std::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::DataDirUnavailable | Self::InvalidRecord { .. } => None,
            Self::CreateDir { source, .. } => Some(source),
            Self::Sqlite(err) => Some(err),
            Self::SerializeCommandArgs(err) => Some(err),
        }
    }
}

impl From<rusqlite::Error> for StorageError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Sqlite(err)
    }
}

/// Input payload for recording a completed command execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewExecution {
    /// Command string executed.
    pub command: String,
    /// Working directory where the command ran.
    pub cwd: String,
    /// Normalized outcome (`Succeeded` or `Failed`).
    pub status: ExecutionStatus,
    /// Exit status code reported by the child process.
    pub exit_code: i32,
    /// Elapsed runtime in milliseconds.
    pub duration_ms: u64,
    /// Optional ANSI-stripped trailing output lines when `status == Failed`.
    pub failure_excerpt: Option<String>,
    /// Start timestamp as Unix epoch milliseconds (UTC).
    pub started_at_ms: i64,
    /// Finish timestamp as Unix epoch milliseconds (UTC).
    pub finished_at_ms: i64,
}

impl NewExecution {
    /// Builds a [`NewExecution`] from a completed [`RunResult`] and timestamps.
    #[must_use]
    pub fn from_run_result(
        command: impl Into<String>,
        cwd: impl AsRef<Path>,
        result: &RunResult,
        started_at: SystemTime,
        finished_at: SystemTime,
    ) -> Self {
        Self {
            command: command.into(),
            cwd: cwd.as_ref().to_string_lossy().into_owned(),
            status: result.status,
            exit_code: result.exit_code,
            duration_ms: u64::try_from(result.duration.as_millis()).unwrap_or(u64::MAX),
            failure_excerpt: result.failure_excerpt.clone(),
            started_at_ms: system_time_to_unix_ms(started_at),
            finished_at_ms: system_time_to_unix_ms(finished_at),
        }
    }
}

/// Persisted execution record returned from [`HistoryStore`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionRecord {
    /// Unique sortable ULID primary key.
    pub id: Ulid,
    /// Command string executed.
    pub command: String,
    /// Working directory where the command ran.
    pub cwd: String,
    /// Normalized outcome (`Succeeded` or `Failed`).
    pub status: ExecutionStatus,
    /// Exit status code reported by the child process.
    pub exit_code: i32,
    /// Elapsed runtime in milliseconds.
    pub duration_ms: u64,
    /// Optional ANSI-stripped trailing output lines on failure.
    pub failure_excerpt: Option<String>,
    /// Start timestamp as Unix epoch milliseconds (UTC).
    pub started_at_ms: i64,
    /// Finish timestamp as Unix epoch milliseconds (UTC).
    pub finished_at_ms: i64,
}

/// Input payload for recording an event emitted by an external task runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTaskEvent {
    /// Event type, such as `task.started`, `task.completed`, or `task.failed`.
    pub event_type: String,
    /// Stable task identifier supplied by the emitting tool.
    pub task_id: String,
    /// Human-readable task title.
    pub title: String,
    /// Name of the emitting integration or script.
    pub source: String,
    /// Working directory associated with the task.
    pub cwd: String,
    /// Optional additional context, such as a failure explanation.
    pub details: Option<String>,
    /// Event time as Unix epoch milliseconds; defaults to receipt time.
    pub occurred_at_ms: i64,
    /// Time DevNotify received the event as Unix epoch milliseconds.
    pub received_at_ms: i64,
}

/// Persisted task event returned by [`HistoryStore`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEventRecord {
    /// Unique sortable ULID primary key.
    pub id: Ulid,
    /// Event type.
    pub event_type: String,
    /// Stable task identifier supplied by the emitting tool.
    pub task_id: String,
    /// Human-readable task title.
    pub title: String,
    /// Name of the emitting integration or script.
    pub source: String,
    /// Working directory associated with the task.
    pub cwd: String,
    /// Optional additional context.
    pub details: Option<String>,
    /// Event time as Unix epoch milliseconds.
    pub occurred_at_ms: i64,
    /// Receipt time as Unix epoch milliseconds.
    pub received_at_ms: i64,
}

/// Latest failed execution together with its saved argv, when available.
type FailedExecutionWithArgs = (ExecutionRecord, Option<Vec<String>>);

/// Embedded SQLite store for local command execution history.
#[derive(Debug)]
pub struct HistoryStore {
    conn: Connection,
    path: PathBuf,
}

impl HistoryStore {
    /// Returns the default per-user SQLite database path (`history.db`).
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::DataDirUnavailable`] if the OS data directory
    /// cannot be resolved.
    pub fn default_db_path() -> Result<PathBuf, StorageError> {
        if let Some(override_path) = std::env::var_os("DEVNOTIFY_HISTORY_DB") {
            if !override_path.is_empty() {
                return Ok(PathBuf::from(override_path));
            }
        }
        let dirs = ProjectDirs::from("dev", "devnotify", "devnotify")
            .ok_or(StorageError::DataDirUnavailable)?;
        Ok(dirs.data_local_dir().join("history.db"))
    }

    /// Opens (or initializes) the history store at the default OS data path.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the directory cannot be created or SQLite
    /// initialization/migration fails.
    pub fn open_default() -> Result<Self, StorageError> {
        let path = Self::default_db_path()?;
        Self::open(path)
    }

    /// Opens the default history database for read-only access without creating
    /// directories, initializing a database, or applying migrations.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the database cannot be opened read-only.
    pub fn open_default_read_only() -> Result<Self, StorageError> {
        Self::open_read_only(Self::default_db_path()?)
    }

    /// Opens an existing SQLite history database without modifying it.
    pub fn open_read_only(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path = path.as_ref().to_path_buf();
        let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(Self { conn, path })
    }

    /// Opens (or initializes) a SQLite history store at `path` in WAL mode.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if parent directory creation, pragma setup, or
    /// schema migration fails.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|source| StorageError::CreateDir {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let mut conn = Connection::open(&path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        conn.pragma_update(None, "foreign_keys", "ON")?;

        migrate(&mut conn)?;

        Ok(Self { conn, path })
    }

    /// Returns the filesystem path of the opened SQLite database.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Queries the active SQLite `journal_mode` pragma.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] if the pragma query fails.
    pub fn journal_mode(&self) -> Result<String, StorageError> {
        let mode: String = self
            .conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))?;
        Ok(mode)
    }

    /// Generates a new ULID and persists `entry` in the `executions` table.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError::Sqlite`] if inserting the row fails.
    pub fn record_execution(&self, entry: &NewExecution) -> Result<ExecutionRecord, StorageError> {
        self.record_execution_with_args(entry, None)
    }

    /// Records an execution and its original argv for lossless retries.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if argument serialization or the insert fails.
    pub fn record_execution_with_args(
        &self,
        entry: &NewExecution,
        command_argv: Option<&[String]>,
    ) -> Result<ExecutionRecord, StorageError> {
        let id = Ulid::generate();
        let id_str = id.to_string();
        let status_str = status_to_str(entry.status);
        let duration_i64 = i64::try_from(entry.duration_ms).unwrap_or(i64::MAX);
        let command_argv_json = command_argv
            .map(serde_json::to_string)
            .transpose()
            .map_err(StorageError::SerializeCommandArgs)?;
        let policy = crate::privacy::policy_for_directory(Path::new(&entry.cwd));
        let failure_excerpt = entry
            .failure_excerpt
            .as_deref()
            .map(|text| crate::privacy::redact_text(text, &policy));

        self.conn.execute(
            "INSERT INTO executions (
                id, command, cwd, status, exit_code, duration_ms,
                failure_excerpt, started_at_ms, finished_at_ms, command_argv_json
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id_str,
                entry.command,
                entry.cwd,
                status_str,
                entry.exit_code,
                duration_i64,
                failure_excerpt,
                entry.started_at_ms,
                entry.finished_at_ms,
                command_argv_json,
            ],
        )?;

        Ok(ExecutionRecord {
            id,
            command: entry.command.clone(),
            cwd: entry.cwd.clone(),
            status: entry.status,
            exit_code: entry.exit_code,
            duration_ms: entry.duration_ms,
            failure_excerpt,
            started_at_ms: entry.started_at_ms,
            finished_at_ms: entry.finished_at_ms,
        })
    }

    /// Generates a new ULID and persists `event` in the `task_events` table.
    pub fn record_task_event(&self, event: &NewTaskEvent) -> Result<TaskEventRecord, StorageError> {
        let id = Ulid::generate();
        let id_str = id.to_string();
        self.conn.execute(
            "INSERT INTO task_events (
                id, event_type, task_id, title, source, cwd, details,
                occurred_at_ms, received_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id_str,
                event.event_type,
                event.task_id,
                event.title,
                event.source,
                event.cwd,
                event.details,
                event.occurred_at_ms,
                event.received_at_ms,
            ],
        )?;
        Ok(TaskEventRecord {
            id,
            event_type: event.event_type.clone(),
            task_id: event.task_id.clone(),
            title: event.title.clone(),
            source: event.source.clone(),
            cwd: event.cwd.clone(),
            details: event.details.clone(),
            occurred_at_ms: event.occurred_at_ms,
            received_at_ms: event.received_at_ms,
        })
    }

    /// Lists up to `limit` saved executions ordered newest first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query or row decoding fails.
    pub fn list_recent(&self, limit: usize) -> Result<Vec<ExecutionRecord>, StorageError> {
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = self.conn.prepare(
            "SELECT id, command, cwd, status, exit_code, duration_ms,
                    failure_excerpt, started_at_ms, finished_at_ms
             FROM executions
             ORDER BY started_at_ms DESC, id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit_i64], |row| Ok(map_row(row)))?;
        collect_decoded_rows(rows)
    }

    /// Lists the latest event for each `(source, task_id)` pair, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query or row decoding fails.
    pub fn list_latest_task_events(
        &self,
        limit: usize,
    ) -> Result<Vec<TaskEventRecord>, StorageError> {
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = self.conn.prepare(
            "SELECT id, event_type, task_id, title, source, cwd, details,
                    occurred_at_ms, received_at_ms
             FROM (
                SELECT id, event_type, task_id, title, source, cwd, details,
                       occurred_at_ms, received_at_ms,
                       ROW_NUMBER() OVER (
                           PARTITION BY source, task_id
                           ORDER BY received_at_ms DESC, id DESC
                       ) AS event_rank
                FROM task_events
             )
             WHERE event_rank = 1
             ORDER BY received_at_ms DESC, id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit_i64], |row| Ok(map_task_event(row)))?;
        collect_decoded_rows(rows)
    }

    /// Returns the most recent failed execution, if any exists.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query or row decoding fails.
    pub fn last_failed(&self) -> Result<Option<ExecutionRecord>, StorageError> {
        Ok(self
            .last_failed_with_args()?
            .map(|(record, _command_argv)| record))
    }

    /// Returns the latest failure and its saved argv, if one is available.
    /// Older rows may not have saved argv and return `None` for that value.
    pub fn last_failed_with_args(&self) -> Result<Option<FailedExecutionWithArgs>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, command, cwd, status, exit_code, duration_ms,
                    failure_excerpt, started_at_ms, finished_at_ms, command_argv_json
             FROM executions
             WHERE status = 'failed'
             ORDER BY started_at_ms DESC, id DESC
             LIMIT 1",
        )?;
        let row = stmt
            .query_row([], |row| Ok((map_row(row), map_command_argv(row, 9))))
            .optional()?;
        match row {
            Some((record, command_argv)) => Ok(Some((record?, command_argv?))),
            None => Ok(None),
        }
    }

    /// Returns up to `limit` recent executions for an exact `command`, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if the query or row decoding fails.
    pub fn recent_for_command(
        &self,
        command: &str,
        limit: usize,
    ) -> Result<Vec<ExecutionRecord>, StorageError> {
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = self.conn.prepare(
            "SELECT id, command, cwd, status, exit_code, duration_ms,
                    failure_excerpt, started_at_ms, finished_at_ms
             FROM executions
             WHERE command = ?1
             ORDER BY started_at_ms DESC, id DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![command, limit_i64], |row| Ok(map_row(row)))?;
        collect_decoded_rows(rows)
    }
}

/// Converts a [`SystemTime`] to UTC Unix epoch milliseconds.
#[must_use]
pub fn system_time_to_unix_ms(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
        Err(err) => {
            let ms = i64::try_from(err.duration().as_millis()).unwrap_or(i64::MAX);
            -ms
        }
    }
}

fn migrate(conn: &mut Connection) -> Result<(), StorageError> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version >= SCHEMA_VERSION {
        return Ok(());
    }

    let tx = conn.transaction()?;
    if version < 1 {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS executions (
                id              TEXT PRIMARY KEY NOT NULL,
                command         TEXT NOT NULL,
                cwd             TEXT NOT NULL,
                status          TEXT NOT NULL CHECK (status IN ('succeeded', 'failed')),
                exit_code       INTEGER NOT NULL,
                duration_ms     INTEGER NOT NULL,
                failure_excerpt TEXT,
                started_at_ms   INTEGER NOT NULL,
                finished_at_ms  INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_executions_started_at
                ON executions (started_at_ms DESC, id DESC);
            CREATE INDEX IF NOT EXISTS idx_executions_command_started_at
                ON executions (command, started_at_ms DESC, id DESC);",
        )?;
    }
    if version < 2 {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS task_events (
                id              TEXT PRIMARY KEY NOT NULL,
                event_type      TEXT NOT NULL CHECK (event_type IN ('task.started', 'task.completed', 'task.failed')),
                task_id         TEXT NOT NULL,
                title           TEXT NOT NULL,
                source          TEXT NOT NULL,
                cwd             TEXT NOT NULL,
                details         TEXT,
                occurred_at_ms  INTEGER NOT NULL,
                received_at_ms  INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_task_events_received_at
                ON task_events (received_at_ms DESC, id DESC);
            CREATE INDEX IF NOT EXISTS idx_task_events_task_id
                ON task_events (task_id, occurred_at_ms DESC, id DESC);",
        )?;
    }
    if version < 3 {
        tx.execute_batch("ALTER TABLE executions ADD COLUMN command_argv_json TEXT;")?;
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}

fn status_to_str(status: ExecutionStatus) -> &'static str {
    match status {
        ExecutionStatus::Succeeded => "succeeded",
        ExecutionStatus::Failed => "failed",
    }
}

fn status_from_str(value: &str) -> Result<ExecutionStatus, StorageError> {
    match value {
        "succeeded" => Ok(ExecutionStatus::Succeeded),
        "failed" => Ok(ExecutionStatus::Failed),
        _ => Err(StorageError::InvalidRecord {
            field: "status",
            value: value.to_owned(),
        }),
    }
}

fn map_row(row: &Row<'_>) -> Result<ExecutionRecord, StorageError> {
    let id_str: String = row.get(0)?;
    let id = Ulid::from_string(&id_str).map_err(|_| StorageError::InvalidRecord {
        field: "id",
        value: id_str,
    })?;

    let status_str: String = row.get(3)?;
    let status = status_from_str(&status_str)?;
    let duration_i64: i64 = row.get(5)?;
    let duration_ms = u64::try_from(duration_i64).map_err(|_| StorageError::InvalidRecord {
        field: "duration_ms",
        value: duration_i64.to_string(),
    })?;

    Ok(ExecutionRecord {
        id,
        command: row.get(1)?,
        cwd: row.get(2)?,
        status,
        exit_code: row.get(4)?,
        duration_ms,
        failure_excerpt: row.get(6)?,
        started_at_ms: row.get(7)?,
        finished_at_ms: row.get(8)?,
    })
}

fn map_command_argv(row: &Row<'_>, index: usize) -> Result<Option<Vec<String>>, StorageError> {
    let Some(raw) = row.get::<_, Option<String>>(index)? else {
        return Ok(None);
    };
    serde_json::from_str(&raw)
        .map(Some)
        .map_err(|_| StorageError::InvalidRecord {
            field: "command_argv_json",
            value: raw,
        })
}

fn map_task_event(row: &Row<'_>) -> Result<TaskEventRecord, StorageError> {
    let id_str: String = row.get(0)?;
    let id = Ulid::from_string(&id_str).map_err(|_| StorageError::InvalidRecord {
        field: "id",
        value: id_str,
    })?;
    Ok(TaskEventRecord {
        id,
        event_type: row.get(1)?,
        task_id: row.get(2)?,
        title: row.get(3)?,
        source: row.get(4)?,
        cwd: row.get(5)?,
        details: row.get(6)?,
        occurred_at_ms: row.get(7)?,
        received_at_ms: row.get(8)?,
    })
}

fn collect_decoded_rows<T, I>(rows: I) -> Result<Vec<T>, StorageError>
where
    I: Iterator<Item = rusqlite::Result<Result<T, StorageError>>>,
{
    let mut records = Vec::new();
    for item in rows {
        records.push(item??);
    }
    Ok(records)
}
