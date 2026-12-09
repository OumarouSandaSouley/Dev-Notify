//! Core library for `devnotify`.
//!
//! Houses shared domain types, configuration defaults, command execution,
//! notification rules, and persistence primitives independent of any CLI or UI
//! frontend.

use std::time::Duration;

pub mod audio;
pub mod excerpt;
pub mod notify;
pub mod runner;
pub mod storage;

pub use audio::{chime_sample_rate, synthesize_chime, AudioBackend, ChimeKind, RodioAudioBackend};
pub use excerpt::{FailureExcerptBuffer, FAILURE_EXCERPT_MAX_LINES};
pub use notify::{
    build_desktop_notification, deliver_alert_with, deliver_native_alert, CompletionEvent,
    DeliveryReport, DesktopNotification, NativeNotificationBackend, NotificationBackend,
};
pub use runner::{
    run_command, CommandSpec, OutputSink, OutputStream, RunError, RunResult, StdStreamSink,
};
pub use storage::{
    system_time_to_unix_ms, ExecutionRecord, HistoryStore, NewExecution, StorageError,
};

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
    /// Minimum command duration before alerting on success.
    pub min_duration: Duration,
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
        assert_eq!(cfg.success_title, "Command succeeded");
        assert_eq!(cfg.failure_title, "Command failed");
    }

    #[test]
    fn core_version_is_non_empty() {
        assert!(!CORE_VERSION.is_empty());
    }
}
