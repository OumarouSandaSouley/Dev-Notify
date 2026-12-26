//! Versioned control-command contract shared by the mobile app, relay, and local agent.
//!
//! The wire contract is a [`ControlCommand`] envelope carrying an owner, a device
//! and session target, a deadline, an idempotency key, and a typed payload.
//! [`ControlCommand::validate`] checks the invariants that cannot be expressed
//! by deserialization alone. [`CommandLedger`] is the reference in-memory state
//! tracker for lifecycle transitions, replay, expiry, and local decision
//! conflicts.

use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::events::{
    is_valid_id, is_valid_source, parse_utc_timestamp, ApprovalDecision, MAX_ID_CHARS,
};

/// Command protocol version emitted and accepted by this crate.
pub const COMMAND_SCHEMA_VERSION: u16 = 1;

/// Maximum length, in characters, of command prompts and messages.
pub const MAX_PROMPT_CHARS: usize = 16_384;

/// Maximum length, in characters, of a `message` command's text.
pub const MAX_MESSAGE_CHARS: usize = 16_384;

/// Maximum length, in characters, of a working directory on `start`.
pub const MAX_CWD_CHARS: usize = 1024;

/// Maximum length, in characters, of interrupt and decision reasons.
pub const MAX_REASON_CHARS: usize = 128;

/// Maximum length, in bytes, of an agent slug on `start`.
pub const MAX_AGENT_CHARS: usize = 64;

/// Versioned control command sent from the mobile app through the relay to a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlCommand {
    /// Protocol schema version; must equal [`COMMAND_SCHEMA_VERSION`].
    pub schema_version: u16,
    /// Globally unique opaque identifier for this command.
    pub command_id: String,
    /// Idempotency key scoped to the authenticated owner; replays return the stored record.
    pub idempotency_key: String,
    /// Authenticated user who issued the command.
    pub owner_id: String,
    /// Device the command is bound to.
    pub device_id: String,
    /// Session the command is bound to.
    pub session_id: String,
    /// Run inside the session, when the command targets a specific run.
    /// Required for `interrupt`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    /// RFC 3339 UTC timestamp ending in `Z` when the command was issued.
    pub issued_at: String,
    /// RFC 3339 UTC timestamp ending in `Z` after which the command must not execute.
    pub expires_at: String,
    /// Command type and type-specific payload.
    #[serde(flatten)]
    pub body: CommandBody,
}

impl ControlCommand {
    /// Validates the schema version, identifiers, timestamps, deadline, target
    /// binding, and payload invariants for v1.
    ///
    /// # Errors
    ///
    /// Returns a [`CommandValidationError`] describing the first violated rule.
    pub fn validate(&self) -> Result<(), CommandValidationError> {
        if self.schema_version != COMMAND_SCHEMA_VERSION {
            return Err(CommandValidationError::UnsupportedSchemaVersion {
                found: self.schema_version,
                supported: COMMAND_SCHEMA_VERSION,
            });
        }
        validate_id("command_id", &self.command_id)?;
        validate_id("idempotency_key", &self.idempotency_key)?;
        validate_id("owner_id", &self.owner_id)?;
        validate_id("device_id", &self.device_id)?;
        validate_id("session_id", &self.session_id)?;
        if let Some(run_id) = self.run_id.as_deref() {
            validate_id("run_id", run_id)?;
        }
        let issued_at = parse_timestamp("issued_at", &self.issued_at)?;
        let expires_at = parse_timestamp("expires_at", &self.expires_at)?;
        if expires_at <= issued_at {
            return Err(CommandValidationError::DeadlineNotAfterIssuedAt);
        }

        match &self.body {
            CommandBody::Start(payload) => {
                if !is_valid_source(&payload.agent) {
                    return Err(CommandValidationError::InvalidAgent);
                }
                validate_optional_text("prompt", payload.prompt.as_deref(), MAX_PROMPT_CHARS)?;
                validate_optional_text("cwd", payload.cwd.as_deref(), MAX_CWD_CHARS)?;
            }
            CommandBody::Resume(payload) => {
                validate_optional_text("prompt", payload.prompt.as_deref(), MAX_PROMPT_CHARS)?;
            }
            CommandBody::Message(payload) => {
                validate_text("text", &payload.text, MAX_MESSAGE_CHARS)?;
            }
            CommandBody::Interrupt(payload) => {
                if self.run_id.is_none() {
                    return Err(CommandValidationError::MissingRunIdForInterrupt);
                }
                validate_optional_text("reason", payload.reason.as_deref(), MAX_REASON_CHARS)?;
            }
            CommandBody::Decision(payload) => {
                validate_id("approval_id", &payload.approval_id)?;
                validate_optional_text("reason", payload.reason.as_deref(), MAX_REASON_CHARS)?;
            }
        }

        Ok(())
    }
}

/// Command type and payload, serialized as adjacent `type` and `payload` fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum CommandBody {
    /// Start a new session turn or run for an agent.
    #[serde(rename = "start")]
    Start(StartCommand),
    /// Resume a session or run.
    #[serde(rename = "resume")]
    Resume(ResumeCommand),
    /// Send a message to a session.
    #[serde(rename = "message")]
    Message(MessageCommand),
    /// Interrupt a specific run.
    #[serde(rename = "interrupt")]
    Interrupt(InterruptCommand),
    /// Resolve a pending approval request.
    #[serde(rename = "decision")]
    Decision(DecisionCommand),
}

impl CommandBody {
    /// Returns the wire name of the command type.
    #[must_use]
    pub const fn command_type(&self) -> &'static str {
        match self {
            Self::Start(_) => "start",
            Self::Resume(_) => "resume",
            Self::Message(_) => "message",
            Self::Interrupt(_) => "interrupt",
            Self::Decision(_) => "decision",
        }
    }
}

/// Payload for `start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartCommand {
    /// Agent slug, such as `codex`, `antigravity`, `cursor`, `github-copilot`, or `opencode`.
    pub agent: String,
    /// Optional initial prompt or instructions for the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// Optional working directory on the workstation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

/// Payload for `resume`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ResumeCommand {
    /// Optional prompt supplied while resuming.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
}

/// Payload for `message`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageCommand {
    /// Message text delivered to the session.
    pub text: String,
}

/// Payload for `interrupt`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct InterruptCommand {
    /// Why the run is being interrupted, such as `user_cancelled`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Payload for `decision`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionCommand {
    /// Identifier of the approval request being resolved.
    pub approval_id: String,
    /// Final decision for the approval request.
    pub decision: ApprovalDecision,
    /// Optional reason recorded with the decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Validation errors returned by [`ControlCommand::validate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandValidationError {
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
    /// The start payload agent is not a lowercase slug within the allowed length.
    InvalidAgent,
    /// A timestamp is not a valid RFC 3339 UTC timestamp ending in `Z`.
    InvalidTimestamp {
        /// Name of the offending field.
        field: &'static str,
    },
    /// The deadline must be strictly later than the issue time.
    DeadlineNotAfterIssuedAt,
    /// An interrupt command must identify the run it targets.
    MissingRunIdForInterrupt,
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
}

impl fmt::Display for CommandValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchemaVersion { found, supported } => {
                write!(f, "unsupported schema_version {found}; supported version is {supported}")
            }
            Self::InvalidId { field } => write!(
                f,
                "invalid identifier for '{field}': expected 1-{MAX_ID_CHARS} characters in [A-Za-z0-9_-]"
            ),
            Self::InvalidAgent => write!(
                f,
                "invalid agent: expected 1-{MAX_AGENT_CHARS} lowercase characters in [a-z0-9._-] starting with [a-z0-9]"
            ),
            Self::InvalidTimestamp { field } => {
                write!(f, "invalid timestamp for '{field}': expected RFC 3339 UTC ending in 'Z'")
            }
            Self::DeadlineNotAfterIssuedAt => {
                f.write_str("expires_at must be strictly later than issued_at")
            }
            Self::MissingRunIdForInterrupt => {
                f.write_str("interrupt commands must include run_id")
            }
            Self::EmptyField { field } => write!(f, "field '{field}' must not be empty"),
            Self::FieldTooLong {
                field,
                max_chars,
                actual_chars,
            } => write!(
                f,
                "field '{field}' is too long: {actual_chars} characters (maximum {max_chars})"
            ),
        }
    }
}

impl std::error::Error for CommandValidationError {}

/// Lifecycle state of a command in the local [`CommandLedger`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandState {
    /// Accepted and awaiting execution.
    Received,
    /// Executed on the workstation.
    Executed,
    /// Refused before execution; see [`CommandRecord::rejection`].
    Rejected,
    /// The deadline passed before the command was executed.
    Expired,
}

/// Reason a received command was refused before execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandRejection {
    /// A decision conflicted with a decision already made locally.
    ConflictWithLocalDecision,
    /// The approval was already resolved or another decision is already pending.
    ApprovalAlreadyResolved,
    /// The target adapter does not declare this capability.
    UnsupportedCapability,
    /// The target device, session, or run does not match the command.
    TargetMismatch,
    /// The authenticated owner or device is not authorized for the target.
    Unauthorized,
}

impl fmt::Display for CommandRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ConflictWithLocalDecision => "conflict_with_local_decision",
            Self::ApprovalAlreadyResolved => "approval_already_resolved",
            Self::UnsupportedCapability => "unsupported_capability",
            Self::TargetMismatch => "target_mismatch",
            Self::Unauthorized => "unauthorized",
        })
    }
}

/// Origin of an approval resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionSource {
    /// Resolved on the workstation.
    Local,
    /// Resolved by an executed remote decision command.
    Remote,
}

/// Stored state for one control command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRecord {
    /// The accepted or refused command as received.
    pub command: ControlCommand,
    /// Current lifecycle state.
    pub state: CommandState,
    /// Rejection code when `state` is [`CommandState::Rejected`].
    pub rejection: Option<CommandRejection>,
}

/// Outcome of presenting a command to [`CommandLedger::receive`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandReceipt {
    /// Newly accepted command awaiting execution.
    Received(CommandRecord),
    /// Exact replay of an earlier command; carries its current stored record.
    Duplicate(CommandRecord),
    /// Newly stored command refused before execution (e.g. a conflicting decision).
    Rejected(CommandRecord),
    /// Newly stored command whose deadline had already passed.
    Expired(CommandRecord),
}

impl CommandReceipt {
    /// Returns the stored record carried by this receipt.
    #[must_use]
    pub const fn record(&self) -> &CommandRecord {
        match self {
            Self::Received(record)
            | Self::Duplicate(record)
            | Self::Rejected(record)
            | Self::Expired(record) => record,
        }
    }
}

/// Outcome of executing or rejecting a received command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandOutcome {
    /// The command executed.
    Executed(CommandRecord),
    /// The command was refused at execution time.
    Rejected(CommandRecord),
    /// The deadline passed before the command could execute.
    Expired(CommandRecord),
}

impl CommandOutcome {
    /// Returns the stored record carried by this outcome.
    #[must_use]
    pub const fn record(&self) -> &CommandRecord {
        match self {
            Self::Executed(record) | Self::Rejected(record) | Self::Expired(record) => record,
        }
    }
}

/// Current resolution of an approval request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalResolution {
    /// Approval request identifier.
    pub approval_id: String,
    /// Final decision.
    pub decision: ApprovalDecision,
    /// Whether the workstation or a remote command decided.
    pub source: DecisionSource,
    /// Command identifier when resolved remotely.
    pub command_id: Option<String>,
}

/// Errors returned by [`CommandLedger`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandLedgerError {
    /// The command failed [`ControlCommand::validate`].
    Invalid(CommandValidationError),
    /// The idempotency key was already used for a different command, target, or payload.
    IdempotencyConflict {
        /// Reused idempotency key.
        idempotency_key: String,
        /// Identifier of the command already stored for this key.
        existing_command_id: String,
        /// Identifier of the conflicting incoming command.
        incoming_command_id: String,
    },
    /// The command identifier is already used by a command with another idempotency key.
    CommandIdConflict {
        /// Reused command identifier.
        command_id: String,
        /// Idempotency key of the command already stored for this identifier.
        existing_idempotency_key: String,
    },
    /// No command is stored under this identifier.
    UnknownCommand {
        /// Identifier that was not found.
        command_id: String,
    },
    /// A transition was requested from a state that cannot transition.
    InvalidTransition {
        /// Command identifier.
        command_id: String,
        /// State that blocked the transition.
        state: CommandState,
    },
    /// An approval already has a final resolution.
    ApprovalAlreadyResolved {
        /// Approval request identifier.
        approval_id: String,
        /// Decision already recorded.
        decision: ApprovalDecision,
        /// Whether the existing decision was local or remote.
        source: DecisionSource,
    },
    /// The approval identifier is not valid.
    InvalidApprovalId {
        /// Offending identifier.
        approval_id: String,
    },
}

impl From<CommandValidationError> for CommandLedgerError {
    fn from(error: CommandValidationError) -> Self {
        Self::Invalid(error)
    }
}

impl fmt::Display for CommandLedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(error) => write!(f, "invalid command: {error}"),
            Self::IdempotencyConflict {
                idempotency_key,
                existing_command_id,
                incoming_command_id,
            } => write!(
                f,
                "idempotency_key '{idempotency_key}' already belongs to command '{existing_command_id}', rejected '{incoming_command_id}'"
            ),
            Self::CommandIdConflict {
                command_id,
                existing_idempotency_key,
            } => write!(
                f,
                "command_id '{command_id}' is already associated with idempotency_key '{existing_idempotency_key}'"
            ),
            Self::UnknownCommand { command_id } => {
                write!(f, "no command is stored with command_id '{command_id}'")
            }
            Self::InvalidTransition { command_id, state } => {
                write!(f, "command '{command_id}' cannot transition from state {state:?}")
            }
            Self::ApprovalAlreadyResolved {
                approval_id,
                decision,
                source,
            } => write!(
                f,
                "approval '{approval_id}' is already resolved as {decision:?} by {source:?}"
            ),
            Self::InvalidApprovalId { approval_id } => write!(
                f,
                "invalid approval identifier '{approval_id}': expected 1-{MAX_ID_CHARS} characters in [A-Za-z0-9_-]"
            ),
        }
    }
}

impl std::error::Error for CommandLedgerError {}

#[derive(Debug)]
struct IdempotencyEntry {
    command_id: String,
    canonical: String,
}

/// Reference in-memory tracker for command lifecycle, replay, and decisions.
///
/// Timestamps for deadline checks are always supplied by the caller via `now`,
/// so the ledger is deterministic and does not read the system clock.
#[derive(Debug, Default)]
pub struct CommandLedger {
    commands: HashMap<String, CommandRecord>,
    idempotency: HashMap<(String, String), IdempotencyEntry>,
    approvals: HashMap<String, ApprovalResolution>,
    pending_decisions: HashMap<String, String>,
}

impl CommandLedger {
    /// Creates an empty ledger.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Presents `command` at `now`.
    ///
    /// New commands are stored as [`CommandState::Received`]. Replaying an
    /// identical command with the same owner and idempotency key returns
    /// [`CommandReceipt::Duplicate`] with the stored record instead of storing
    /// it again. Reusing the key for a changed target or payload returns
    /// [`CommandLedgerError::IdempotencyConflict`]. Commands past their
    /// deadline are stored as [`CommandState::Expired`]. Decision commands that
    /// conflict with a local or earlier decision are stored as
    /// [`CommandState::Rejected`].
    ///
    /// # Errors
    ///
    /// Returns [`CommandLedgerError::Invalid`] when validation fails,
    /// [`CommandLedgerError::IdempotencyConflict`] or
    /// [`CommandLedgerError::CommandIdConflict`] when identifiers collide.
    pub fn receive(
        &mut self,
        command: ControlCommand,
        now: OffsetDateTime,
    ) -> Result<CommandReceipt, CommandLedgerError> {
        command.validate()?;
        let canonical = serde_json::to_string(&command).unwrap_or_default();
        let owner_key = (command.owner_id.clone(), command.idempotency_key.clone());

        if let Some(entry) = self.idempotency.get(&owner_key) {
            if entry.canonical == canonical {
                let existing = self
                    .commands
                    .get(&entry.command_id)
                    .cloned()
                    .expect("idempotency entry must reference a stored command");
                return Ok(CommandReceipt::Duplicate(existing));
            }
            return Err(CommandLedgerError::IdempotencyConflict {
                idempotency_key: command.idempotency_key.clone(),
                existing_command_id: entry.command_id.clone(),
                incoming_command_id: command.command_id.clone(),
            });
        }
        if let Some(existing) = self.commands.get(&command.command_id) {
            return Err(CommandLedgerError::CommandIdConflict {
                command_id: command.command_id.clone(),
                existing_idempotency_key: existing.command.idempotency_key.clone(),
            });
        }

        if now >= command_expiry(&command) {
            let record = self.insert_record(command, canonical, CommandState::Expired, None);
            return Ok(CommandReceipt::Expired(record));
        }

        if let Some((approval_id, _)) = decision_details(&command) {
            if let Some(resolution) = self.approvals.get(approval_id) {
                let code = match resolution.source {
                    DecisionSource::Local => CommandRejection::ConflictWithLocalDecision,
                    DecisionSource::Remote => CommandRejection::ApprovalAlreadyResolved,
                };
                let record =
                    self.insert_record(command, canonical, CommandState::Rejected, Some(code));
                return Ok(CommandReceipt::Rejected(record));
            }
            if self.pending_decisions.contains_key(approval_id) {
                let record = self.insert_record(
                    command,
                    canonical,
                    CommandState::Rejected,
                    Some(CommandRejection::ApprovalAlreadyResolved),
                );
                return Ok(CommandReceipt::Rejected(record));
            }
            self.pending_decisions
                .insert(approval_id.to_owned(), command.command_id.clone());
        }

        let record = self.insert_record(command, canonical, CommandState::Received, None);
        Ok(CommandReceipt::Received(record))
    }

    /// Executes a received command at `now`.
    ///
    /// A command whose deadline has passed is moved to [`CommandState::Expired`]
    /// and returned as [`CommandOutcome::Expired`]. A decision command whose
    /// approval was resolved after it was received is moved to
    /// [`CommandState::Rejected`] with the corresponding rejection code.
    ///
    /// # Errors
    ///
    /// Returns [`CommandLedgerError::UnknownCommand`] for unknown identifiers
    /// and [`CommandLedgerError::InvalidTransition`] unless the command is
    /// currently [`CommandState::Received`].
    pub fn execute(
        &mut self,
        command_id: &str,
        now: OffsetDateTime,
    ) -> Result<CommandOutcome, CommandLedgerError> {
        let command = self.received_command(command_id)?.clone();

        if now >= command_expiry(&command) {
            if let Some((approval_id, _)) = decision_details(&command) {
                self.release_pending(approval_id, command_id);
            }
            let record = self.set_state(command_id, CommandState::Expired, None);
            return Ok(CommandOutcome::Expired(record));
        }

        if let Some((approval_id, decision)) = decision_details(&command) {
            if let Some(resolution) = self.approvals.get(approval_id) {
                let code = match resolution.source {
                    DecisionSource::Local => CommandRejection::ConflictWithLocalDecision,
                    DecisionSource::Remote => CommandRejection::ApprovalAlreadyResolved,
                };
                self.release_pending(approval_id, command_id);
                let record = self.set_state(command_id, CommandState::Rejected, Some(code));
                return Ok(CommandOutcome::Rejected(record));
            }
            self.pending_decisions.remove(approval_id);
            self.approvals.insert(
                approval_id.to_owned(),
                ApprovalResolution {
                    approval_id: approval_id.to_owned(),
                    decision,
                    source: DecisionSource::Remote,
                    command_id: Some(command_id.to_owned()),
                },
            );
        }

        let record = self.set_state(command_id, CommandState::Executed, None);
        Ok(CommandOutcome::Executed(record))
    }

    /// Refuses a received command before execution with `reason`.
    ///
    /// # Errors
    ///
    /// Returns [`CommandLedgerError::UnknownCommand`] for unknown identifiers
    /// and [`CommandLedgerError::InvalidTransition`] unless the command is
    /// currently [`CommandState::Received`].
    pub fn reject(
        &mut self,
        command_id: &str,
        reason: CommandRejection,
    ) -> Result<CommandOutcome, CommandLedgerError> {
        let command = self.received_command(command_id)?.clone();
        if let Some((approval_id, _)) = decision_details(&command) {
            self.release_pending(approval_id, command_id);
        }
        let record = self.set_state(command_id, CommandState::Rejected, Some(reason));
        Ok(CommandOutcome::Rejected(record))
    }

    /// Moves every received command whose deadline has passed at `now` to
    /// [`CommandState::Expired`], returning the newly expired records sorted by
    /// command identifier.
    pub fn expire_due(&mut self, now: OffsetDateTime) -> Vec<CommandRecord> {
        let mut due: Vec<String> = self
            .commands
            .values()
            .filter(|record| {
                record.state == CommandState::Received && now >= command_expiry(&record.command)
            })
            .map(|record| record.command.command_id.clone())
            .collect();
        due.sort();

        let mut expired = Vec::with_capacity(due.len());
        for command_id in due {
            let approval_id = self
                .commands
                .get(&command_id)
                .and_then(|record| decision_details(&record.command))
                .map(|(approval_id, _)| approval_id.to_owned());
            if let Some(approval_id) = approval_id {
                self.release_pending(&approval_id, &command_id);
            }
            expired.push(self.set_state(&command_id, CommandState::Expired, None));
        }
        expired
    }

    /// Records a decision made on the workstation for `approval_id`.
    ///
    /// Any pending remote decision command for the same approval is moved to
    /// [`CommandState::Rejected`] with
    /// [`CommandRejection::ConflictWithLocalDecision`].
    ///
    /// # Errors
    ///
    /// Returns [`CommandLedgerError::InvalidApprovalId`] for an invalid id and
    /// [`CommandLedgerError::ApprovalAlreadyResolved`] when the approval already
    /// has a final decision.
    pub fn record_local_decision(
        &mut self,
        approval_id: &str,
        decision: ApprovalDecision,
    ) -> Result<Vec<String>, CommandLedgerError> {
        if !is_valid_id(approval_id) {
            return Err(CommandLedgerError::InvalidApprovalId {
                approval_id: approval_id.to_owned(),
            });
        }
        if let Some(resolution) = self.approvals.get(approval_id) {
            return Err(CommandLedgerError::ApprovalAlreadyResolved {
                approval_id: approval_id.to_owned(),
                decision: resolution.decision,
                source: resolution.source,
            });
        }

        let mut rejected = Vec::new();
        if let Some(command_id) = self.pending_decisions.remove(approval_id) {
            if let Some(record) = self.commands.get_mut(&command_id) {
                if record.state == CommandState::Received {
                    record.state = CommandState::Rejected;
                    record.rejection = Some(CommandRejection::ConflictWithLocalDecision);
                    rejected.push(command_id);
                }
            }
        }
        self.approvals.insert(
            approval_id.to_owned(),
            ApprovalResolution {
                approval_id: approval_id.to_owned(),
                decision,
                source: DecisionSource::Local,
                command_id: None,
            },
        );
        Ok(rejected)
    }

    /// Returns the stored record for `command_id`, if any.
    #[must_use]
    pub fn get(&self, command_id: &str) -> Option<&CommandRecord> {
        self.commands.get(command_id)
    }

    /// Returns the current resolution for `approval_id`, if any.
    #[must_use]
    pub fn approval_resolution(&self, approval_id: &str) -> Option<&ApprovalResolution> {
        self.approvals.get(approval_id)
    }

    fn insert_record(
        &mut self,
        command: ControlCommand,
        canonical: String,
        state: CommandState,
        rejection: Option<CommandRejection>,
    ) -> CommandRecord {
        let command_id = command.command_id.clone();
        self.idempotency.insert(
            (command.owner_id.clone(), command.idempotency_key.clone()),
            IdempotencyEntry {
                command_id: command_id.clone(),
                canonical,
            },
        );
        let record = CommandRecord {
            command,
            state,
            rejection,
        };
        self.commands.insert(command_id, record.clone());
        record
    }

    fn received_command(&self, command_id: &str) -> Result<&ControlCommand, CommandLedgerError> {
        let Some(record) = self.commands.get(command_id) else {
            return Err(CommandLedgerError::UnknownCommand {
                command_id: command_id.to_owned(),
            });
        };
        if record.state != CommandState::Received {
            return Err(CommandLedgerError::InvalidTransition {
                command_id: command_id.to_owned(),
                state: record.state,
            });
        }
        Ok(&record.command)
    }

    fn set_state(
        &mut self,
        command_id: &str,
        state: CommandState,
        rejection: Option<CommandRejection>,
    ) -> CommandRecord {
        let record = self
            .commands
            .get_mut(command_id)
            .expect("caller checked the command exists");
        record.state = state;
        record.rejection = rejection;
        record.clone()
    }

    fn release_pending(&mut self, approval_id: &str, command_id: &str) {
        if self.pending_decisions.get(approval_id).map(String::as_str) == Some(command_id) {
            self.pending_decisions.remove(approval_id);
        }
    }
}

fn decision_details(command: &ControlCommand) -> Option<(&str, ApprovalDecision)> {
    match &command.body {
        CommandBody::Decision(payload) => Some((&payload.approval_id, payload.decision)),
        _ => None,
    }
}

fn command_expiry(command: &ControlCommand) -> OffsetDateTime {
    parse_utc_timestamp(&command.expires_at).expect("validated command expiry timestamp")
}

fn parse_timestamp(
    field: &'static str,
    value: &str,
) -> Result<OffsetDateTime, CommandValidationError> {
    parse_utc_timestamp(value).ok_or(CommandValidationError::InvalidTimestamp { field })
}

fn validate_id(field: &'static str, value: &str) -> Result<(), CommandValidationError> {
    if is_valid_id(value) {
        Ok(())
    } else {
        Err(CommandValidationError::InvalidId { field })
    }
}

fn validate_text(
    field: &'static str,
    value: &str,
    max_chars: usize,
) -> Result<(), CommandValidationError> {
    if value.is_empty() {
        return Err(CommandValidationError::EmptyField { field });
    }
    let actual_chars = value.chars().count();
    if actual_chars > max_chars {
        return Err(CommandValidationError::FieldTooLong {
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
) -> Result<(), CommandValidationError> {
    value.map_or(Ok(()), |text| validate_text(field, text, max_chars))
}
