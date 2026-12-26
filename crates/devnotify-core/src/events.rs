//! Versioned event protocol shared by the local agent, the relay, and mobile clients.
//!
//! The wire contract is a JSON envelope with a [`CURRENT_SCHEMA_VERSION`]
//! version, opaque identifiers, a per-session sequence number, and a typed
//! payload. [`EventEnvelope::validate`] checks the invariants that cannot be
//! expressed by deserialization alone. [`SequenceTracker`] implements the
//! reference per-session de-duplication and ordering rules.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fmt;
use std::hash::{Hash, Hasher};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

/// Protocol version emitted and accepted by this crate.
pub const CURRENT_SCHEMA_VERSION: u16 = 1;

/// Maximum length, in characters, of opaque identifiers.
pub const MAX_ID_CHARS: usize = 128;

/// Maximum encoded length, in characters, of `run.output.data`.
pub const MAX_OUTPUT_CHARS: usize = 65_536;

const MAX_SOURCE_CHARS: usize = 64;
const MAX_TITLE_CHARS: usize = 512;
const MAX_COMMAND_CHARS: usize = 4096;
const MAX_CWD_CHARS: usize = 1024;
const MAX_STAGE_CHARS: usize = 256;
const MAX_ERROR_CHARS: usize = 2048;
const MAX_REASON_CHARS: usize = 128;
const MAX_ACTION_CHARS: usize = 512;
const MAX_DETAILS_CHARS: usize = 16_384;

/// Versioned event envelope exchanged between the agent, relay, and mobile app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventEnvelope {
    /// Protocol schema version; must equal [`CURRENT_SCHEMA_VERSION`].
    pub schema_version: u16,
    /// Globally unique opaque event identifier (ULID recommended).
    pub event_id: String,
    /// Opaque identifier of the device that produced the event.
    pub device_id: String,
    /// Opaque session identifier; may span several runs.
    pub session_id: String,
    /// Opaque identifier of one run (command execution or agent turn) within the session.
    pub run_id: String,
    /// Event origin, such as `runner`, `codex`, or `opencode`.
    pub source: String,
    /// RFC 3339 UTC timestamp ending in `Z`; informational for ordering.
    pub occurred_at: String,
    /// Strictly increasing per-session sequence number starting at 1.
    pub sequence: u64,
    /// Event type and type-specific payload.
    #[serde(flatten)]
    pub body: EventBody,
}

impl EventEnvelope {
    /// Validates the schema version, identifiers, source, timestamp, sequence,
    /// and payload invariants for v1.
    ///
    /// # Errors
    ///
    /// Returns an [`EventValidationError`] describing the first violated rule.
    pub fn validate(&self) -> Result<(), EventValidationError> {
        if self.schema_version != CURRENT_SCHEMA_VERSION {
            return Err(EventValidationError::UnsupportedSchemaVersion {
                found: self.schema_version,
                supported: CURRENT_SCHEMA_VERSION,
            });
        }
        validate_id("event_id", &self.event_id)?;
        validate_id("device_id", &self.device_id)?;
        validate_id("session_id", &self.session_id)?;
        validate_id("run_id", &self.run_id)?;
        if !is_valid_source(&self.source) {
            return Err(EventValidationError::InvalidSource);
        }
        validate_timestamp("occurred_at", &self.occurred_at)?;
        if self.sequence == 0 {
            return Err(EventValidationError::ZeroSequence);
        }

        match &self.body {
            EventBody::RunStarted(payload) => {
                validate_optional_text("title", payload.title.as_deref(), MAX_TITLE_CHARS)?;
                validate_optional_text("command", payload.command.as_deref(), MAX_COMMAND_CHARS)?;
                validate_optional_text("cwd", payload.cwd.as_deref(), MAX_CWD_CHARS)?;
            }
            EventBody::RunOutput(payload) => {
                validate_text("data", &payload.data, MAX_OUTPUT_CHARS)?;
                if matches!(payload.encoding, OutputEncoding::Base64)
                    && STANDARD.decode(&payload.data).is_err()
                {
                    return Err(EventValidationError::InvalidBase64);
                }
            }
            EventBody::RunProgress(payload) => {
                if payload.expected_ms == Some(0) {
                    return Err(EventValidationError::InvalidExpectedDuration);
                }
                if let Some(percent) = payload.percent {
                    if percent > 99 {
                        return Err(EventValidationError::InvalidPercent { value: percent });
                    }
                }
                validate_optional_text("stage", payload.stage.as_deref(), MAX_STAGE_CHARS)?;
            }
            EventBody::RunCompleted(payload) => {
                if payload.exit_code != 0 {
                    return Err(EventValidationError::InvalidExitCode {
                        event: "run.completed",
                        exit_code: payload.exit_code,
                    });
                }
            }
            EventBody::RunFailed(payload) => {
                if payload.exit_code == Some(0) {
                    return Err(EventValidationError::InvalidExitCode {
                        event: "run.failed",
                        exit_code: 0,
                    });
                }
                validate_optional_text("error", payload.error.as_deref(), MAX_ERROR_CHARS)?;
                validate_optional_text(
                    "failure_excerpt",
                    payload.failure_excerpt.as_deref(),
                    MAX_OUTPUT_CHARS,
                )?;
            }
            EventBody::RunInterrupted(payload) => {
                validate_optional_text("reason", payload.reason.as_deref(), MAX_REASON_CHARS)?;
            }
            EventBody::ApprovalRequested(payload) => {
                validate_id("approval_id", &payload.approval_id)?;
                validate_text("action", &payload.action, MAX_ACTION_CHARS)?;
                validate_optional_text("details", payload.details.as_deref(), MAX_DETAILS_CHARS)?;
                if let Some(expires_at) = payload.expires_at.as_deref() {
                    validate_timestamp("expires_at", expires_at)?;
                }
            }
            EventBody::ApprovalResolved(payload) => {
                validate_id("approval_id", &payload.approval_id)?;
            }
            EventBody::ApprovalExpired(payload) => {
                validate_id("approval_id", &payload.approval_id)?;
            }
        }

        Ok(())
    }
}

/// Event type and payload, serialized as adjacent `type` and `payload` fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum EventBody {
    /// A run (command execution or agent turn) started.
    #[serde(rename = "run.started")]
    RunStarted(RunStartedPayload),
    /// A bounded chunk of run output.
    #[serde(rename = "run.output")]
    RunOutput(RunOutputPayload),
    /// Progress or activity for an in-flight run.
    #[serde(rename = "run.progress")]
    RunProgress(RunProgressPayload),
    /// A run finished successfully.
    #[serde(rename = "run.completed")]
    RunCompleted(RunCompletedPayload),
    /// A run failed.
    #[serde(rename = "run.failed")]
    RunFailed(RunFailedPayload),
    /// A run was interrupted before normal completion.
    #[serde(rename = "run.interrupted")]
    RunInterrupted(RunInterruptedPayload),
    /// A permission or approval request was raised.
    #[serde(rename = "approval.requested")]
    ApprovalRequested(ApprovalRequestedPayload),
    /// An approval request was resolved locally or remotely.
    #[serde(rename = "approval.resolved")]
    ApprovalResolved(ApprovalResolvedPayload),
    /// An approval request expired without a decision.
    #[serde(rename = "approval.expired")]
    ApprovalExpired(ApprovalExpiredPayload),
}

impl EventBody {
    /// Returns the wire name of the event type.
    #[must_use]
    pub const fn event_type(&self) -> &'static str {
        match self {
            Self::RunStarted(_) => "run.started",
            Self::RunOutput(_) => "run.output",
            Self::RunProgress(_) => "run.progress",
            Self::RunCompleted(_) => "run.completed",
            Self::RunFailed(_) => "run.failed",
            Self::RunInterrupted(_) => "run.interrupted",
            Self::ApprovalRequested(_) => "approval.requested",
            Self::ApprovalResolved(_) => "approval.resolved",
            Self::ApprovalExpired(_) => "approval.expired",
        }
    }

    /// Returns `true` for events that close a run or an approval lifecycle.
    ///
    /// A terminal run event never closes the session: another run with a new
    /// `run_id` can follow in the same session.
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::RunCompleted(_)
                | Self::RunFailed(_)
                | Self::RunInterrupted(_)
                | Self::ApprovalResolved(_)
                | Self::ApprovalExpired(_)
        )
    }
}

/// Payload for `run.started`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RunStartedPayload {
    /// Human-readable label for the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Command line or agent prompt summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Working directory associated with the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

/// Output stream carrying a `run.output` chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputChannel {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

/// Encoding of `run.output.data`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputEncoding {
    /// Plain Unicode text (default).
    #[default]
    #[serde(rename = "utf8")]
    Utf8,
    /// Standard padded base64 (RFC 4648) for arbitrary bytes.
    #[serde(rename = "base64")]
    Base64,
}

/// Payload for `run.output`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunOutputPayload {
    /// Stream that produced the chunk.
    pub channel: OutputChannel,
    /// Encoding of [`Self::data`]; defaults to UTF-8 when omitted.
    #[serde(default)]
    pub encoding: OutputEncoding,
    /// Output chunk, bounded to [`MAX_OUTPUT_CHARS`] characters.
    pub data: String,
    /// Whether the sender truncated the original output.
    #[serde(default, skip_serializing_if = "is_false")]
    pub truncated: bool,
}

/// Payload for `run.progress`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RunProgressPayload {
    /// Elapsed run time in milliseconds.
    pub elapsed_ms: u64,
    /// Expected total duration in milliseconds, when a baseline exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_ms: Option<u64>,
    /// Estimated completion percentage (`0..=99`); never 100 while running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    /// Whether elapsed time exceeds the expected slowdown threshold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_slowdown: Option<bool>,
    /// Label of the currently observed step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
}

/// Payload for `run.completed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCompletedPayload {
    /// Process exit code; always `0` for a completed run.
    pub exit_code: i32,
    /// Total run time in milliseconds.
    pub duration_ms: u64,
}

/// Payload for `run.failed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunFailedPayload {
    /// Process exit code when the run produced one; must be non-zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// Total run time in milliseconds.
    pub duration_ms: u64,
    /// Short error description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Bounded excerpt of the trailing output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_excerpt: Option<String>,
}

/// Payload for `run.interrupted`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RunInterruptedPayload {
    /// Why the run was interrupted, such as `user_cancelled` or `timeout`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Total run time before interruption, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

/// Payload for `approval.requested`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalRequestedPayload {
    /// Opaque identifier shared by the requested/resolved/expired lifecycle.
    pub approval_id: String,
    /// Short description of the action awaiting approval.
    pub action: String,
    /// Optional longer explanation of the request scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    /// Optional RFC 3339 UTC expiration time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
}

/// Decision applied to an approval request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApprovalDecision {
    /// The action was allowed.
    Approved,
    /// The action was refused.
    Denied,
}

/// Payload for `approval.resolved`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalResolvedPayload {
    /// Identifier of the approval request being resolved.
    pub approval_id: String,
    /// Final decision.
    pub decision: ApprovalDecision,
}

/// Payload for `approval.expired`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalExpiredPayload {
    /// Identifier of the approval request that expired.
    pub approval_id: String,
}

/// Validation errors returned by [`EventEnvelope::validate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventValidationError {
    /// The envelope uses a schema version this crate does not support.
    UnsupportedSchemaVersion {
        /// Version found in the envelope.
        found: u16,
        /// Version supported by this crate.
        supported: u16,
    },
    /// An opaque identifier is empty, too long, or contains forbidden characters.
    InvalidId {
        /// Name of the offending field.
        field: &'static str,
    },
    /// The source is not a lowercase slug within the allowed length.
    InvalidSource,
    /// A timestamp is not a valid RFC 3339 UTC timestamp ending in `Z`.
    InvalidTimestamp {
        /// Name of the offending field.
        field: &'static str,
    },
    /// Sequence numbers start at 1.
    ZeroSequence,
    /// A required text field is empty.
    EmptyField {
        /// Name of the offending field.
        field: &'static str,
    },
    /// A text field exceeds its character limit.
    FieldTooLong {
        /// Name of the offending field.
        field: &'static str,
        /// Maximum allowed characters.
        max_chars: usize,
        /// Actual character count.
        actual_chars: usize,
    },
    /// A run terminal event carries an exit code inconsistent with its type.
    InvalidExitCode {
        /// Event type name.
        event: &'static str,
        /// Offending exit code.
        exit_code: i32,
    },
    /// A progress percentage is above 99.
    InvalidPercent {
        /// Offending percentage.
        value: u8,
    },
    /// An expected duration is zero.
    InvalidExpectedDuration,
    /// Base64 output data could not be decoded with the standard alphabet.
    InvalidBase64,
}

impl fmt::Display for EventValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchemaVersion { found, supported } => {
                write!(f, "unsupported schema_version {found}; supported version is {supported}")
            }
            Self::InvalidId { field } => write!(
                f,
                "invalid identifier for '{field}': expected 1-{MAX_ID_CHARS} characters in [A-Za-z0-9_-]"
            ),
            Self::InvalidSource => f.write_str(
                "invalid source: expected 1-64 lowercase characters in [a-z0-9._-] starting with [a-z0-9]",
            ),
            Self::InvalidTimestamp { field } => {
                write!(f, "invalid timestamp for '{field}': expected RFC 3339 UTC ending in 'Z'")
            }
            Self::ZeroSequence => f.write_str("sequence must be at least 1"),
            Self::EmptyField { field } => write!(f, "field '{field}' must not be empty"),
            Self::FieldTooLong {
                field,
                max_chars,
                actual_chars,
            } => write!(
                f,
                "field '{field}' is too long: {actual_chars} characters (maximum {max_chars})"
            ),
            Self::InvalidExitCode { event, exit_code } => {
                write!(f, "event '{event}' cannot carry exit_code {exit_code}")
            }
            Self::InvalidPercent { value } => {
                write!(f, "percent must be between 0 and 99 while running, got {value}")
            }
            Self::InvalidExpectedDuration => f.write_str("expected_ms must be at least 1"),
            Self::InvalidBase64 => f.write_str("run.output data is not valid standard base64"),
        }
    }
}

impl std::error::Error for EventValidationError {}

/// Outcome of presenting one event to a [`SequenceTracker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SequenceStatus {
    /// The event filled the next expected sequence slot.
    InOrder,
    /// The same event identifier and content were already recorded.
    Duplicate,
    /// The event arrived with a sequence ahead of the next expected slot.
    Gap {
        /// Next sequence number that has not been received.
        expected: u64,
        /// Sequence number carried by the event.
        received: u64,
    },
}

/// Integrity errors detected while tracking per-session sequences.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SequenceError {
    /// The event belongs to a different session than this tracker.
    WrongSession {
        /// Session tracked by this tracker.
        expected: String,
        /// Session carried by the event.
        actual: String,
    },
    /// Sequence numbers start at 1.
    ZeroSequence,
    /// An event identifier was reused with different content or sequence.
    EventIdConflict {
        /// Reused event identifier.
        event_id: String,
    },
    /// Two distinct events claim the same sequence number in the session.
    SequenceConflict {
        /// Sequence number claimed twice.
        sequence: u64,
        /// Identifier of the event already recorded for this sequence.
        existing_event_id: String,
        /// Identifier of the rejected incoming event.
        incoming_event_id: String,
    },
}

impl fmt::Display for SequenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongSession { expected, actual } => {
                write!(f, "event belongs to session '{actual}', expected '{expected}'")
            }
            Self::ZeroSequence => f.write_str("sequence must be at least 1"),
            Self::EventIdConflict { event_id } => {
                write!(f, "event_id '{event_id}' was reused with different content")
            }
            Self::SequenceConflict {
                sequence,
                existing_event_id,
                incoming_event_id,
            } => write!(
                f,
                "sequence {sequence} already belongs to event '{existing_event_id}', rejected '{incoming_event_id}'"
            ),
        }
    }
}

impl std::error::Error for SequenceError {}

#[derive(Debug)]
struct SeenEvent {
    sequence: u64,
    fingerprint: u64,
}

/// Reference per-session de-duplication and ordering state.
///
/// Sequence numbers start at 1 and increase by one per accepted event within a
/// session, including across consecutive runs. Duplicates are identified by
/// `event_id`; gaps are reported when an event arrives ahead of the next
/// expected sequence and are resolved when the missing events arrive.
#[derive(Debug)]
pub struct SequenceTracker {
    session_id: String,
    next_expected: u64,
    seen: HashMap<String, SeenEvent>,
    sequences: HashMap<u64, String>,
}

impl SequenceTracker {
    /// Creates a tracker expecting sequence 1 in `session_id`.
    pub fn new(session_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            next_expected: 1,
            seen: HashMap::new(),
            sequences: HashMap::new(),
        }
    }

    /// Returns the session identifier tracked by this instance.
    #[must_use]
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Returns the next sequence number that has not been received yet.
    #[must_use]
    pub const fn next_expected_sequence(&self) -> u64 {
        self.next_expected
    }

    /// Records `event` and reports whether it is in order, a duplicate, or
    /// leaves a gap.
    ///
    /// # Errors
    ///
    /// Returns [`SequenceError::WrongSession`] for an event from another
    /// session, [`SequenceError::ZeroSequence`] for sequence 0,
    /// [`SequenceError::EventIdConflict`] when an `event_id` is reused with a
    /// different sequence or content, and [`SequenceError::SequenceConflict`]
    /// when a different event claims an already assigned sequence.
    pub fn accept(&mut self, event: &EventEnvelope) -> Result<SequenceStatus, SequenceError> {
        if event.session_id != self.session_id {
            return Err(SequenceError::WrongSession {
                expected: self.session_id.clone(),
                actual: event.session_id.clone(),
            });
        }
        if event.sequence == 0 {
            return Err(SequenceError::ZeroSequence);
        }

        let fingerprint = fingerprint(event);
        if let Some(seen) = self.seen.get(&event.event_id) {
            if seen.sequence == event.sequence && seen.fingerprint == fingerprint {
                return Ok(SequenceStatus::Duplicate);
            }
            return Err(SequenceError::EventIdConflict {
                event_id: event.event_id.clone(),
            });
        }
        if let Some(existing_event_id) = self.sequences.get(&event.sequence) {
            return Err(SequenceError::SequenceConflict {
                sequence: event.sequence,
                existing_event_id: existing_event_id.clone(),
                incoming_event_id: event.event_id.clone(),
            });
        }

        self.seen.insert(
            event.event_id.clone(),
            SeenEvent {
                sequence: event.sequence,
                fingerprint,
            },
        );
        self.sequences
            .insert(event.sequence, event.event_id.clone());

        if event.sequence > self.next_expected {
            return Ok(SequenceStatus::Gap {
                expected: self.next_expected,
                received: event.sequence,
            });
        }

        debug_assert_eq!(event.sequence, self.next_expected);
        while self.sequences.contains_key(&self.next_expected) {
            match self.next_expected.checked_add(1) {
                Some(next) => self.next_expected = next,
                None => break,
            }
        }
        Ok(SequenceStatus::InOrder)
    }
}

/// Orders events by session, then by sequence, with `event_id` as a stable
/// tie-breaker for conflicting inputs.
pub fn sort_events_by_sequence(events: &mut [EventEnvelope]) {
    events.sort_by(|left, right| {
        left.session_id
            .cmp(&right.session_id)
            .then_with(|| left.sequence.cmp(&right.sequence))
            .then_with(|| left.event_id.cmp(&right.event_id))
    });
}

fn fingerprint(event: &EventEnvelope) -> u64 {
    let canonical = serde_json::to_string(event).unwrap_or_default();
    let mut hasher = DefaultHasher::new();
    canonical.hash(&mut hasher);
    hasher.finish()
}

const fn is_false(value: &bool) -> bool {
    !*value
}

pub(crate) fn is_valid_id(value: &str) -> bool {
    let valid_length = !value.is_empty() && value.chars().count() <= MAX_ID_CHARS;
    let valid_chars = value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    valid_length && valid_chars
}

fn validate_id(field: &'static str, value: &str) -> Result<(), EventValidationError> {
    if is_valid_id(value) {
        Ok(())
    } else {
        Err(EventValidationError::InvalidId { field })
    }
}

pub(crate) fn is_valid_source(value: &str) -> bool {
    let mut bytes = value.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    value.len() <= MAX_SOURCE_CHARS
        && (first.is_ascii_lowercase() || first.is_ascii_digit())
        && bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-')
        })
}

pub(crate) fn parse_utc_timestamp(value: &str) -> Option<OffsetDateTime> {
    let is_utc_designator = value.ends_with('Z') && value.as_bytes().get(10) == Some(&b'T');
    if !is_utc_designator {
        return None;
    }
    OffsetDateTime::parse(value, &Rfc3339).ok()
}

fn validate_timestamp(field: &'static str, value: &str) -> Result<(), EventValidationError> {
    if parse_utc_timestamp(value).is_some() {
        Ok(())
    } else {
        Err(EventValidationError::InvalidTimestamp { field })
    }
}

fn validate_text(
    field: &'static str,
    value: &str,
    max_chars: usize,
) -> Result<(), EventValidationError> {
    if value.is_empty() {
        return Err(EventValidationError::EmptyField { field });
    }
    let actual_chars = value.chars().count();
    if actual_chars > max_chars {
        return Err(EventValidationError::FieldTooLong {
            field,
            max_chars,
            actual_chars,
        });
    }
    Ok(())
}

fn validate_optional_text(
    field: &'static str,
    value: Option<&str>,
    max_chars: usize,
) -> Result<(), EventValidationError> {
    value.map_or(Ok(()), |text| validate_text(field, text, max_chars))
}
