//! Keyboard-navigable terminal inbox for recent task activity.

use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

use devnotify_core::{ExecutionRecord, ExecutionStatus, HistoryStore, TaskEventRecord};
use dialoguer::Select;

const INBOX_LIMIT: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskState {
    Running,
    Failed,
    Completed,
}

impl TaskState {
    fn label(self) -> &'static str {
        match self {
            Self::Running => "RUNNING",
            Self::Failed => "FAILED",
            Self::Completed => "COMPLETED",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InboxItem {
    state: TaskState,
    title: String,
    source: String,
    cwd: String,
    details: Option<String>,
    occurred_at_ms: i64,
}

impl InboxItem {
    fn from_event(event: TaskEventRecord) -> Self {
        let state = match event.event_type.as_str() {
            "task.started" => TaskState::Running,
            "task.failed" => TaskState::Failed,
            "task.completed" => TaskState::Completed,
            _ => TaskState::Failed,
        };
        Self {
            state,
            title: event.title,
            source: event.source,
            cwd: event.cwd,
            details: event.details,
            occurred_at_ms: event.occurred_at_ms,
        }
    }

    fn from_execution(execution: ExecutionRecord) -> Self {
        let (state, details) = match execution.status {
            ExecutionStatus::Succeeded => (
                TaskState::Completed,
                format!(
                    "Exit code {} · {}",
                    execution.exit_code,
                    format_duration(execution.duration_ms)
                ),
            ),
            ExecutionStatus::Failed => (
                TaskState::Failed,
                format!(
                    "Exit code {} · {}",
                    execution.exit_code,
                    format_duration(execution.duration_ms)
                ),
            ),
        };
        Self {
            state,
            title: execution.command,
            source: "command".to_owned(),
            cwd: execution.cwd,
            details: Some(details),
            occurred_at_ms: execution.finished_at_ms,
        }
    }

    fn menu_label(&self) -> String {
        format!(
            "{:<9} {}  ·  {}",
            self.state.label(),
            self.title,
            self.source
        )
    }
}

fn format_duration(duration_ms: u64) -> String {
    if duration_ms < 1000 {
        format!("{duration_ms}ms")
    } else {
        format!("{:.1}s", duration_ms as f64 / 1000.0)
    }
}

/// Opens the inbox and displays the selected item's details.
pub fn run<WErr: Write>(err: &mut WErr) -> ExitCode {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        let _ = writeln!(err, "devnotify: ui requires an interactive terminal");
        return ExitCode::from(2);
    }

    let store = match HistoryStore::open_default() {
        Ok(store) => store,
        Err(error) => {
            let _ = writeln!(err, "devnotify: failed to open inbox store: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut items = match load_items(&store) {
        Ok(items) => items,
        Err(error) => {
            let _ = writeln!(err, "devnotify: failed to load inbox: {error}");
            return ExitCode::FAILURE;
        }
    };

    if items.is_empty() {
        println!(
            "No tasks yet. Run a command with devnotify or submit an event with devnotify emit."
        );
        return ExitCode::SUCCESS;
    }

    let labels: Vec<String> = items.iter().map(InboxItem::menu_label).collect();
    let selection = Select::new()
        .with_prompt("DevNotify inbox  (↑/↓ navigate · Enter details · Esc quit)")
        .items(&labels)
        .default(0)
        .interact_opt();

    match selection {
        Ok(Some(index)) => {
            let item = &mut items[index];
            println!("\n{} — {}", item.state.label(), item.title);
            println!("Source: {}", item.source);
            println!("Directory: {}", item.cwd);
            if let Some(details) = &item.details {
                println!("Details: {details}");
            }
            ExitCode::SUCCESS
        }
        Ok(None) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(err, "devnotify: inbox interaction failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn load_items(store: &HistoryStore) -> Result<Vec<InboxItem>, devnotify_core::StorageError> {
    let events = store.list_latest_task_events(INBOX_LIMIT)?;
    let executions = store.list_recent(INBOX_LIMIT)?;
    let mut items: Vec<InboxItem> = events.into_iter().map(InboxItem::from_event).collect();
    items.extend(executions.into_iter().map(InboxItem::from_execution));
    items.sort_by(|left, right| right.occurred_at_ms.cmp(&left.occurred_at_ms));
    items.truncate(INBOX_LIMIT);
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use devnotify_core::{HistoryStore, NewExecution, NewTaskEvent};

    fn sample_event(event_type: &str) -> TaskEventRecord {
        HistoryStore::open(":memory:")
            .expect("open in-memory store")
            .record_task_event(&NewTaskEvent {
                event_type: event_type.to_owned(),
                task_id: "task-1".to_owned(),
                title: "Build application".to_owned(),
                source: "custom".to_owned(),
                cwd: "/workspace".to_owned(),
                details: None,
                occurred_at_ms: 100,
                received_at_ms: 100,
            })
            .expect("record sample event")
    }

    fn sample_execution(status: ExecutionStatus) -> ExecutionRecord {
        HistoryStore::open(":memory:")
            .expect("open in-memory store")
            .record_execution(&NewExecution {
                command: match status {
                    ExecutionStatus::Succeeded => "cargo build".to_owned(),
                    ExecutionStatus::Failed => "cargo test".to_owned(),
                },
                cwd: "/workspace".to_owned(),
                status,
                exit_code: if status.is_success() { 0 } else { 101 },
                duration_ms: 1200,
                failure_excerpt: None,
                started_at_ms: 10,
                finished_at_ms: 1210,
            })
            .expect("record sample execution")
    }

    #[test]
    fn maps_emitted_events_to_all_three_inbox_states() {
        let cases = [
            ("task.started", TaskState::Running),
            ("task.failed", TaskState::Failed),
            ("task.completed", TaskState::Completed),
        ];
        for (event_type, expected) in cases {
            let item = InboxItem::from_event(sample_event(event_type));
            assert_eq!(item.state, expected);
            assert!(item.menu_label().contains(expected.label()));
        }
    }

    #[test]
    fn maps_saved_command_executions_to_completed_and_failed_states() {
        let successful = InboxItem::from_execution(sample_execution(ExecutionStatus::Succeeded));
        let failed = InboxItem::from_execution(sample_execution(ExecutionStatus::Failed));

        assert_eq!(successful.state, TaskState::Completed);
        assert!(successful.menu_label().contains("COMPLETED"));
        assert_eq!(failed.state, TaskState::Failed);
        assert!(failed.menu_label().contains("FAILED"));
    }
}
