//! Shared contract for delivering alerts through external notification plugins.

use std::time::Duration;

use crate::notify::CompletionEvent;
use crate::ExecutionStatus;

/// Channel-independent information available to a notification plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertPayload {
    /// Human-readable command label.
    pub command: String,
    /// Process exit code.
    pub exit_code: i32,
    /// Outcome of the command.
    pub status: ExecutionStatus,
    /// Elapsed command runtime.
    pub duration: Duration,
    /// Optional failure output excerpt.
    pub failure_excerpt: Option<String>,
}

impl From<&CompletionEvent> for AlertPayload {
    fn from(event: &CompletionEvent) -> Self {
        Self {
            command: event.command.clone(),
            exit_code: event.exit_code,
            status: event.status,
            duration: event.duration,
            failure_excerpt: event.failure_excerpt.clone(),
        }
    }
}

/// Outcome of a single delivery attempt. Errors contain a human-readable message.
pub type DeliveryResult = Result<(), String>;

/// Common interface for alert delivery channels such as Telegram, Discord, Slack and ntfy.
pub trait NotifierPlugin: Send + Sync {
    /// Deliver an alert, returning an error if the channel could not accept it.
    fn deliver(&self, alert: &AlertPayload) -> DeliveryResult;
}
