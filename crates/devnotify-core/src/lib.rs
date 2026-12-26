//! Core library for `devnotify`.
//!
//! Houses shared domain types, configuration defaults, command execution,
//! notification rules, and persistence primitives independent of any CLI or UI
//! frontend.

use std::time::Duration;

pub mod audio;
pub mod commands;
pub mod estimate;
pub mod events;
pub mod excerpt;
pub mod focus;
pub mod notifier_plugin;
pub mod notify;
pub mod privacy;
pub mod rules;
pub mod runner;
pub mod runner_events;
pub mod storage;
pub mod telegram;

pub use audio::{chime_sample_rate, synthesize_chime, AudioBackend, ChimeKind, RodioAudioBackend};
pub use commands::{
    ApprovalResolution, CommandBody, CommandLedger, CommandLedgerError, CommandOutcome,
    CommandReceipt, CommandRecord, CommandRejection, CommandState, CommandValidationError,
    ControlCommand, DecisionCommand, DecisionSource, InterruptCommand, MessageCommand,
    ResumeCommand, StartCommand, COMMAND_SCHEMA_VERSION, MAX_AGENT_CHARS, MAX_CWD_CHARS,
    MAX_MESSAGE_CHARS, MAX_PROMPT_CHARS, MAX_REASON_CHARS,
};
pub use estimate::{compute_baseline, estimate_progress, DurationBaseline, ProgressEstimate};
pub use events::{
    sort_events_by_sequence, ApprovalDecision, ApprovalExpiredPayload, ApprovalRequestedPayload,
    ApprovalResolvedPayload, EventBody, EventEnvelope, EventValidationError, OutputChannel,
    OutputEncoding, RunCompletedPayload, RunFailedPayload, RunInterruptedPayload, RunOutputPayload,
    RunProgressPayload, RunStartedPayload, SequenceError, SequenceStatus, SequenceTracker,
    CURRENT_SCHEMA_VERSION, MAX_ID_CHARS, MAX_OUTPUT_CHARS,
};
pub use excerpt::{FailureExcerptBuffer, FAILURE_EXCERPT_MAX_LINES};
pub use focus::{FocusDetector, OsFocusDetector, TerminalFocus};
pub use notifier_plugin::{AlertPayload, DeliveryResult, NotifierPlugin};
pub use notify::{
    build_desktop_notification, deliver_alert_with, deliver_native_alert, CompletionEvent,
    DeliveryReport, DesktopNotification, NativeNotificationBackend, NotificationBackend,
};
pub use rules::{
    deliver_alert_with_policy, deliver_native_alert_with_policy, evaluate_alert_policy,
    AlertDecision, SuppressionReason,
};
pub use runner::{
    run_command, run_command_with_events, CommandSpec, OutputSink, OutputStream, RunError,
    RunResult, StdStreamSink,
};
pub use runner_events::{local_event_buffer, EventBuffer, RunEventContext, RunEventOptions};
pub use storage::{
    system_time_to_unix_ms, ExecutionRecord, HistoryStore, NewExecution, NewTaskEvent,
    StorageError, TaskEventRecord,
};
pub use telegram::TelegramNotifier;

/// Crate version exposed for frontends and diagnostics.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Default minimum runtime before triggering a completion notification.
pub const DEFAULT_MIN_DURATION: Duration = Duration::from_secs(3);

/// Outcome classification derived from a child process exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionStatus {
    /// Process exited with status code `0`.
    Succeeded,
    /// Process exited with a non-zero status code.
    Failed,
}

impl ExecutionStatus {
    /// Classifies a process exit code into [`ExecutionStatus`].
    #[must_use]
    pub const fn from_exit_code(exit_code: i32) -> Self {
        if exit_code == 0 {
            Self::Succeeded
        } else {
            Self::Failed
        }
    }

    /// Returns `true` when the execution succeeded.
    #[must_use]
    pub const fn is_success(self) -> bool {
        matches!(self, Self::Succeeded)
    }
}

/// Core notification configuration shared across frontends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotifyConfig {
    /// Whether desktop notifications are enabled.
    pub desktop: bool,
    /// Whether audio alerts are enabled.
    pub sound: bool,
    /// Minimum command duration before alerting on success when
    /// [`Self::suppress_quick_success`] is enabled.
    pub min_duration: Duration,
    /// Suppress desktop and audio alerts for successful runs faster than
    /// [`Self::min_duration`] (disabled by default).
    pub suppress_quick_success: bool,
    /// Suppress desktop and audio alerts when the hosting terminal is focused
    /// (disabled by default).
    pub suppress_when_focused: bool,
    /// Desktop notification title for successful runs.
    pub success_title: String,
    /// Desktop notification title for failed runs.
    pub failure_title: String,
}

impl Default for NotifyConfig {
    fn default() -> Self {
        Self {
            desktop: true,
            sound: true,
            min_duration: DEFAULT_MIN_DURATION,
            suppress_quick_success: false,
            suppress_when_focused: false,
            success_title: "Command succeeded".to_owned(),
            failure_title: "Command failed".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_zero_and_nonzero_exit_codes() {
        assert_eq!(
            ExecutionStatus::from_exit_code(0),
            ExecutionStatus::Succeeded
        );
        assert!(ExecutionStatus::from_exit_code(0).is_success());

        assert_eq!(ExecutionStatus::from_exit_code(1), ExecutionStatus::Failed);
        assert!(!ExecutionStatus::from_exit_code(1).is_success());
        assert_eq!(ExecutionStatus::from_exit_code(-1), ExecutionStatus::Failed);
    }

    #[test]
    fn default_config_matches_expected_defaults() {
        let cfg = NotifyConfig::default();
        assert!(cfg.desktop);
        assert!(cfg.sound);
        assert_eq!(cfg.min_duration, DEFAULT_MIN_DURATION);
        assert!(!cfg.suppress_quick_success);
        assert!(!cfg.suppress_when_focused);
        assert_eq!(cfg.success_title, "Command succeeded");
        assert_eq!(cfg.failure_title, "Command failed");
    }

    #[test]
    fn core_version_is_non_empty() {
        assert!(!CORE_VERSION.is_empty());
    }
}
