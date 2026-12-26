//! Bounded, local event collection for command executions.
//!
//! No network or disk access is performed here. Raw output requires explicit opt-in.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};

use base64::{engine::general_purpose::STANDARD, Engine};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use ulid::Ulid;

use crate::events::{
    EventBody, EventEnvelope, OutputChannel, OutputEncoding, RunCompletedPayload, RunFailedPayload,
    RunOutputPayload, RunStartedPayload, CURRENT_SCHEMA_VERSION,
};
use crate::runner::OutputStream;

/// An in-memory queue. When full, the oldest event is evicted.
#[derive(Debug)]
pub struct EventBuffer {
    capacity: usize,
    state: Mutex<BufferState>,
}

#[derive(Debug, Default)]
struct BufferState {
    events: VecDeque<EventEnvelope>,
    dropped: u64,
}

impl EventBuffer {
    /// Creates a queue with at least one slot.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            state: Mutex::new(BufferState::default()),
        }
    }

    fn push(&self, event: EventEnvelope) {
        let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        if state.events.len() == self.capacity {
            state.events.pop_front();
            state.dropped = state.dropped.saturating_add(1);
        }
        state.events.push_back(event);
    }

    /// Removes and returns the currently buffered events in insertion order.
    pub fn drain(&self) -> Vec<EventEnvelope> {
        let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        state.events.drain(..).collect()
    }

    /// Number of events evicted since this buffer was created.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .dropped
    }
}

/// Process-local default buffer used by `run_command`.
#[must_use]
pub fn local_event_buffer() -> &'static EventBuffer {
    static BUFFER: OnceLock<EventBuffer> = OnceLock::new();
    BUFFER.get_or_init(|| EventBuffer::new(1024))
}

/// Identity and shared sequence counter for one run within a session.
#[derive(Debug, Clone)]
pub struct RunEventContext {
    device_id: String,
    session_id: String,
    run_id: String,
    sequence: Arc<Mutex<u64>>,
}

impl RunEventContext {
    /// Creates a session with caller-supplied identifiers. IDs must satisfy the v1 contract.
    #[must_use]
    pub fn new(
        device_id: impl Into<String>,
        session_id: impl Into<String>,
        run_id: impl Into<String>,
    ) -> Self {
        Self {
            device_id: device_id.into(),
            session_id: session_id.into(),
            run_id: run_id.into(),
            sequence: Arc::new(Mutex::new(0)),
        }
    }

    /// Creates a new run in the same session, sharing its sequence counter.
    #[must_use]
    pub fn next_run(&self, run_id: impl Into<String>) -> Self {
        Self {
            run_id: run_id.into(),
            ..self.clone()
        }
    }
}

impl Default for RunEventContext {
    fn default() -> Self {
        static DEVICE_ID: OnceLock<String> = OnceLock::new();
        Self::new(
            DEVICE_ID
                .get_or_init(|| Ulid::generate().to_string())
                .clone(),
            Ulid::generate().to_string(),
            Ulid::generate().to_string(),
        )
    }
}

/// Options for an explicitly supplied local event buffer.
#[derive(Debug, Default, Clone)]
pub struct RunEventOptions {
    /// Session and run identity.
    pub context: RunEventContext,
    /// Include raw stdout and stderr in the local buffer. Defaults to false.
    pub include_output: bool,
}

pub(crate) struct RunEventEmitter<'a> {
    context: RunEventContext,
    buffer: &'a EventBuffer,
    include_output: bool,
}

impl<'a> RunEventEmitter<'a> {
    pub(crate) fn new(options: RunEventOptions, buffer: &'a EventBuffer) -> Self {
        Self {
            context: options.context,
            buffer,
            include_output: options.include_output,
        }
    }

    fn emit(&self, body: EventBody) {
        // Serialize sequence assignment and insertion across both stream readers.
        let mut sequence = self
            .context
            .sequence
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let Ok(occurred_at) = OffsetDateTime::now_utc().format(&Rfc3339) else {
            return;
        };
        let Some(next) = sequence.checked_add(1) else {
            return;
        };
        let event = EventEnvelope {
            schema_version: CURRENT_SCHEMA_VERSION,
            event_id: Ulid::generate().to_string(),
            device_id: self.context.device_id.clone(),
            session_id: self.context.session_id.clone(),
            run_id: self.context.run_id.clone(),
            source: "runner".to_owned(),
            occurred_at: occurred_at.replace("+00:00", "Z"),
            sequence: next,
            body,
        };
        if event.validate().is_ok() {
            *sequence = next;
            self.buffer.push(event);
        }
    }

    pub(crate) fn started(&self) {
        self.emit(EventBody::RunStarted(RunStartedPayload::default()));
    }

    pub(crate) fn output(&self, stream: OutputStream, bytes: &[u8]) {
        if !self.include_output || bytes.is_empty() {
            return;
        }
        let channel = match stream {
            OutputStream::Stdout => OutputChannel::Stdout,
            OutputStream::Stderr => OutputChannel::Stderr,
        };
        // 8 KiB reads fit comfortably within the encoded protocol limit.
        for chunk in bytes.chunks(8192) {
            let (encoding, data) = match std::str::from_utf8(chunk) {
                Ok(text) => (OutputEncoding::Utf8, text.to_owned()),
                Err(_) => (OutputEncoding::Base64, STANDARD.encode(chunk)),
            };
            self.emit(EventBody::RunOutput(RunOutputPayload {
                channel,
                encoding,
                data,
                truncated: false,
            }));
        }
    }

    pub(crate) fn finished(&self, exit_code: Option<i32>, duration_ms: u64) {
        if exit_code == Some(0) {
            self.emit(EventBody::RunCompleted(RunCompletedPayload {
                exit_code: 0,
                duration_ms,
            }));
        } else {
            self.emit(EventBody::RunFailed(RunFailedPayload {
                exit_code,
                duration_ms,
                error: None,
                failure_excerpt: None,
            }));
        }
    }
}
