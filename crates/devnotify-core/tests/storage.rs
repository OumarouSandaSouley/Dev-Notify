use std::fs;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use devnotify_core::{
    system_time_to_unix_ms, ExecutionStatus, HistoryStore, NewExecution, NewTaskEvent, RunResult,
};
use ulid::Ulid;

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{prefix}-{}", Ulid::generate()));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn db_path(&self) -> PathBuf {
        self.0.join("nested").join("history.db")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn failure_excerpt_is_filtered_before_sqlite_write() {
    let dir = TempDir::new("devnotify-private-history");
    let store = HistoryStore::open(dir.db_path()).unwrap();
    let record = store
        .record_execution(&NewExecution {
            command: "test".into(),
            cwd: dir.0.to_string_lossy().into_owned(),
            status: ExecutionStatus::Failed,
            exit_code: 1,
            duration_ms: 10,
            failure_excerpt: Some("password=super-secret-value\nerror: failed".into()),
            started_at_ms: 1,
            finished_at_ms: 11,
        })
        .unwrap();
    assert!(!record
        .failure_excerpt
        .as_ref()
        .unwrap()
        .contains("super-secret-value"));
    let stored = store.list_recent(1).unwrap();
    assert_eq!(stored[0].failure_excerpt, record.failure_excerpt);
}

#[test]
fn opens_with_wal_mode_and_persists_records_across_restarts() {
    let dir = TempDir::new("devnotify-sqlite-restart");
    let db_path = dir.db_path();

    let (first_id, second_id) = {
        let store = HistoryStore::open(&db_path).expect("open store");
        let mode = store.journal_mode().expect("query journal_mode");
        assert!(mode.eq_ignore_ascii_case("wal"), "expected wal, got {mode}");

        let ok = store
            .record_execution(&NewExecution {
                command: "cargo build --workspace".to_owned(),
                cwd: "/workspace/dev-notify".to_owned(),
                status: ExecutionStatus::Succeeded,
                exit_code: 0,
                duration_ms: 1420,
                failure_excerpt: None,
                started_at_ms: 1_700_000_000_000,
                finished_at_ms: 1_700_000_001_420,
            })
            .expect("insert ok execution");
        assert_eq!(ok.id.to_string().len(), 26);

        let failed = store
            .record_execution(&NewExecution {
                command: "cargo test --workspace".to_owned(),
                cwd: "/workspace/dev-notify".to_owned(),
                status: ExecutionStatus::Failed,
                exit_code: 101,
                duration_ms: 3850,
                failure_excerpt: Some("line 1\nerror[E0425]: cannot find value".to_owned()),
                started_at_ms: 1_700_000_010_000,
                finished_at_ms: 1_700_000_013_850,
            })
            .expect("insert failed execution");
        assert_ne!(ok.id, failed.id);
        (ok.id, failed.id)
    };

    // Reopen the SQLite file in a brand-new HistoryStore (simulating restart).
    let reopened = HistoryStore::open(&db_path).expect("reopen store");
    assert!(reopened
        .journal_mode()
        .expect("query journal_mode after reopen")
        .eq_ignore_ascii_case("wal"));

    let recent = reopened.list_recent(10).expect("list recent");
    assert_eq!(recent.len(), 2);

    assert_eq!(recent[0].id, second_id);
    assert_eq!(recent[0].command, "cargo test --workspace");
    assert_eq!(recent[0].cwd, "/workspace/dev-notify");
    assert_eq!(recent[0].status, ExecutionStatus::Failed);
    assert_eq!(recent[0].exit_code, 101);
    assert_eq!(recent[0].duration_ms, 3850);
    assert_eq!(
        recent[0].failure_excerpt.as_deref(),
        Some("line 1\nerror[E0425]: cannot find value")
    );
    assert_eq!(recent[0].started_at_ms, 1_700_000_010_000);
    assert_eq!(recent[0].finished_at_ms, 1_700_000_013_850);

    assert_eq!(recent[1].id, first_id);
    assert_eq!(recent[1].status, ExecutionStatus::Succeeded);
    assert_eq!(recent[1].exit_code, 0);
    assert_eq!(recent[1].failure_excerpt, None);
}

#[test]
fn queries_last_failed_and_recent_for_command_newest_first() {
    let dir = TempDir::new("devnotify-sqlite-queries");
    let store = HistoryStore::open(dir.db_path()).expect("open store");

    assert!(store.list_recent(10).expect("empty list").is_empty());
    assert_eq!(store.last_failed().expect("empty last_failed"), None);

    let r1 = store
        .record_execution(&NewExecution {
            command: "cargo test".to_owned(),
            cwd: "/proj-a".to_owned(),
            status: ExecutionStatus::Failed,
            exit_code: 1,
            duration_ms: 500,
            failure_excerpt: Some("old failure".to_owned()),
            started_at_ms: 1000,
            finished_at_ms: 1500,
        })
        .expect("record r1");

    let r2 = store
        .record_execution(&NewExecution {
            command: "cargo clippy".to_owned(),
            cwd: "/proj-a".to_owned(),
            status: ExecutionStatus::Failed,
            exit_code: 2,
            duration_ms: 900,
            failure_excerpt: Some("clippy error".to_owned()),
            started_at_ms: 2000,
            finished_at_ms: 2900,
        })
        .expect("record r2");

    let r3 = store
        .record_execution(&NewExecution {
            command: "cargo test".to_owned(),
            cwd: "/proj-b".to_owned(),
            status: ExecutionStatus::Succeeded,
            exit_code: 0,
            duration_ms: 400,
            failure_excerpt: None,
            started_at_ms: 3000,
            finished_at_ms: 3400,
        })
        .expect("record r3");

    let latest_failed = store
        .last_failed()
        .expect("last_failed")
        .expect("failed record exists");
    assert_eq!(latest_failed.id, r2.id);

    let test_runs = store
        .recent_for_command("cargo test", 5)
        .expect("recent_for_command");
    assert_eq!(test_runs.len(), 2);
    assert_eq!(test_runs[0].id, r3.id);
    assert_eq!(test_runs[1].id, r1.id);

    let limited = store.list_recent(2).expect("limited recent");
    assert_eq!(limited.len(), 2);
    assert_eq!(limited[0].id, r3.id);
    assert_eq!(limited[1].id, r2.id);
}

#[test]
fn builds_new_execution_from_run_result_and_system_times() {
    let started = UNIX_EPOCH + Duration::from_millis(1_700_000_000_000);
    let finished = started + Duration::from_millis(250);
    let result = RunResult {
        exit_code: 0,
        status: ExecutionStatus::Succeeded,
        duration: Duration::from_millis(250),
        failure_excerpt: None,
    };

    let entry = NewExecution::from_run_result("git status", "/repo", &result, started, finished);
    assert_eq!(entry.command, "git status");
    assert_eq!(entry.cwd, "/repo");
    assert_eq!(entry.status, ExecutionStatus::Succeeded);
    assert_eq!(entry.exit_code, 0);
    assert_eq!(entry.duration_ms, 250);
    assert_eq!(entry.failure_excerpt, None);
    assert_eq!(entry.started_at_ms, system_time_to_unix_ms(started));
    assert_eq!(entry.finished_at_ms, system_time_to_unix_ms(finished));
}

#[test]
fn lists_only_latest_task_event_per_source_and_task_id() {
    let dir = TempDir::new("devnotify-inbox-events");
    let store = HistoryStore::open(dir.db_path()).expect("open store");
    let event = |event_type: &str, task_id: &str, source: &str, time: i64| NewTaskEvent {
        event_type: event_type.to_owned(),
        task_id: task_id.to_owned(),
        title: format!("{source} {task_id}"),
        source: source.to_owned(),
        cwd: "/workspace".to_owned(),
        details: None,
        occurred_at_ms: time,
        received_at_ms: time,
    };

    store
        .record_task_event(&event("task.started", "task-1", "claude-code", 100))
        .expect("record start");
    store
        .record_task_event(&event("task.completed", "task-1", "claude-code", 200))
        .expect("record completion");
    store
        .record_task_event(&event("task.started", "task-1", "cursor", 300))
        .expect("record other source");
    store
        .record_task_event(&event("task.failed", "task-2", "claude-code", 400))
        .expect("record failure");

    let latest = store
        .list_latest_task_events(10)
        .expect("list latest task events");
    assert_eq!(latest.len(), 3);
    assert_eq!(latest[0].task_id, "task-2");
    assert_eq!(latest[0].event_type, "task.failed");
    assert_eq!(latest[1].task_id, "task-1");
    assert_eq!(latest[1].source, "cursor");
    assert_eq!(latest[1].event_type, "task.started");
    assert_eq!(latest[2].task_id, "task-1");
    assert_eq!(latest[2].source, "claude-code");
    assert_eq!(latest[2].event_type, "task.completed");
    assert!(store
        .list_recent(10)
        .expect("execution list remains separate")
        .is_empty());
}

#[test]
fn resolves_default_db_path_ending_with_history_db() {
    let path = HistoryStore::default_db_path().expect("default db path");
    assert_eq!(
        path.file_name().and_then(|n| n.to_str()),
        Some("history.db")
    );
}
