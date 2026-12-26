//! Filtering and retention settings for output destined for the event buffer.
//!
//! Filtering is best effort. Unknown secrets cannot be detected reliably.

use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::events::{EventBody, EventEnvelope, OutputEncoding};
use regex::Regex;
use serde::{Deserialize, Serialize};

const MAX_LINE_BYTES: usize = 64 * 1024;
const MAX_OUTPUT_BYTES: usize = 16 * 1024 * 1024;
const REDACTED: &str = "[REDACTED]";

/// Settings for one project. Output capture still requires explicit opt-in.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OutputPolicy {
    /// Opt in to collecting filtered output in the default runner.
    pub capture_output: bool,
    /// When false, the runner emits no events for this project.
    pub cloud_sync_enabled: bool,
    /// Maximum filtered output bytes per run, shared by stdout and stderr.
    pub max_output_bytes: usize,
    /// Maximum buffered bytes per line. Oversized lines are discarded.
    pub max_line_bytes: usize,
    /// Maximum age of events in the local event buffer.
    pub retention_seconds: u64,
    /// Additional regular expressions applied to complete lines.
    pub redact_patterns: Vec<String>,
}

impl Default for OutputPolicy {
    fn default() -> Self {
        Self {
            capture_output: false,
            cloud_sync_enabled: true,
            max_output_bytes: 64 * 1024,
            max_line_bytes: 16 * 1024,
            retention_seconds: 86_400,
            redact_patterns: Vec::new(),
        }
    }
}

/// Optional per-project overrides of the default policy.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectPolicy {
    pub capture_output: Option<bool>,
    pub cloud_sync_enabled: Option<bool>,
    pub max_output_bytes: Option<usize>,
    pub max_line_bytes: Option<usize>,
    pub retention_seconds: Option<u64>,
    pub redact_patterns: Option<Vec<String>>,
}

/// TOML configuration keyed by a caller-supplied stable project identifier.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PrivacyConfig {
    pub default: OutputPolicy,
    pub projects: BTreeMap<String, ProjectPolicy>,
}

impl PrivacyConfig {
    /// Loads the privacy configuration. A missing default file uses safe defaults.
    /// An explicitly configured file must exist and be valid.
    pub fn load() -> Result<Self, String> {
        let explicit = std::env::var_os("DEVNOTIFY_PRIVACY_CONFIG").filter(|v| !v.is_empty());
        let path = explicit.clone().map(PathBuf::from).or_else(|| {
            directories::BaseDirs::new()
                .map(|dirs| dirs.config_dir().join("devnotify").join("privacy.toml"))
        });
        let Some(path) = path else {
            return Ok(Self::default());
        };
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_toml(&text).map_err(|_| "Invalid privacy configuration".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && explicit.is_none() => {
                Ok(Self::default())
            }
            Err(_) => Err("Could not read privacy configuration".into()),
        }
    }

    /// Resolves a directory using its absolute canonical path as the project key.
    #[must_use]
    pub fn for_directory(&self, directory: &Path) -> OutputPolicy {
        let path = directory
            .canonicalize()
            .unwrap_or_else(|_| directory.to_path_buf());
        let key = path.to_string_lossy();
        let key = key.strip_prefix(r"\\?\").unwrap_or(&key);
        self.for_project(key)
    }

    /// Parses and validates all policies, including custom regular expressions.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let config: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        config.default.validate()?;
        for project in config.projects.keys() {
            config.for_project(project).validate()?;
        }
        Ok(config)
    }

    /// Resolves a project override, inheriting unset fields from the default.
    #[must_use]
    pub fn for_project(&self, project: &str) -> OutputPolicy {
        let mut policy = self.default.clone();
        if let Some(p) = self.projects.get(project) {
            if let Some(v) = p.capture_output {
                policy.capture_output = v;
            }
            if let Some(v) = p.cloud_sync_enabled {
                policy.cloud_sync_enabled = v;
            }
            if let Some(v) = p.max_output_bytes {
                policy.max_output_bytes = v;
            }
            if let Some(v) = p.max_line_bytes {
                policy.max_line_bytes = v;
            }
            if let Some(v) = p.retention_seconds {
                policy.retention_seconds = v;
            }
            if let Some(v) = &p.redact_patterns {
                policy.redact_patterns.extend(v.iter().cloned());
            }
        }
        policy
    }
}

/// Resolves a directory policy. Invalid configuration disables event export.
pub fn policy_for_directory(directory: &Path) -> OutputPolicy {
    PrivacyConfig::load()
        .map(|config| config.for_directory(directory))
        .unwrap_or_else(|_| OutputPolicy {
            cloud_sync_enabled: false,
            max_output_bytes: 0,
            ..OutputPolicy::default()
        })
}

/// Filters a complete text value before storing a local failure excerpt.
/// Invalid policy or unbounded input is replaced with a redaction marker.
#[must_use]
pub fn redact_text(text: &str, policy: &OutputPolicy) -> String {
    let Ok(mut filter) = StreamFilter::new(policy) else {
        return REDACTED.into();
    };
    if text.len() > MAX_OUTPUT_BYTES {
        return REDACTED.into();
    }
    let mut result = filter.push(text.as_bytes()).concat();
    if let Some(tail) = filter.finish() {
        result.push_str(&tail);
    }
    if result.len() > policy.max_output_bytes {
        let mut end = policy.max_output_bytes;
        while !result.is_char_boundary(end) {
            end -= 1;
        }
        result.truncate(end);
    }
    result
}

/// Counts filtered UTF-8 output once per event ID. Bounded to avoid unbounded
/// memory growth; callers must persist deduplication alongside durable uploads.
pub struct FilteredOutputMeter {
    seen: HashMap<String, u64>,
    capacity: usize,
    bytes: u64,
}

impl FilteredOutputMeter {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            seen: HashMap::new(),
            capacity,
            bytes: 0,
        }
    }

    /// Records an already filtered event. Replays return zero bytes.
    /// Rejects binary output, conflicting IDs and a full deduplication window.
    pub fn record(&mut self, event: &EventEnvelope) -> Result<usize, &'static str> {
        let EventBody::RunOutput(output) = &event.body else {
            return Ok(0);
        };
        if output.encoding != OutputEncoding::Utf8 {
            return Err("Binary output is not metered");
        }
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        output.data.hash(&mut hash);
        let fingerprint = hash.finish();
        if let Some(previous) = self.seen.get(&event.event_id) {
            return if *previous == fingerprint {
                Ok(0)
            } else {
                Err("Conflicting event ID")
            };
        }
        if self.seen.len() >= self.capacity {
            return Err("Deduplication window is full");
        }
        self.seen.insert(event.event_id.clone(), fingerprint);
        self.bytes = self.bytes.saturating_add(output.data.len() as u64);
        Ok(output.data.len())
    }

    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

impl OutputPolicy {
    /// Checks resource bounds and compiles custom patterns.
    pub fn validate(&self) -> Result<(), String> {
        if self.max_line_bytes == 0
            || self.max_line_bytes > MAX_LINE_BYTES
            || self.max_output_bytes > MAX_OUTPUT_BYTES
            || self.retention_seconds == 0
            || self.retention_seconds > 31_536_000
            || self.redact_patterns.len() > 64
        {
            return Err("Invalid output privacy limits".into());
        }
        for pattern in &self.redact_patterns {
            if pattern.len() > 4096 {
                return Err("Redaction pattern is too long".into());
            }
            let regex = Regex::new(pattern).map_err(|_| "Invalid redaction pattern".to_owned())?;
            if regex.is_match("") {
                return Err("Empty redaction patterns are not allowed".into());
            }
        }
        Ok(())
    }
}

fn builtins() -> &'static [Regex] {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            r#"(?i)(\b(?:[a-z0-9]+[_-])*(?:password|passwd|pwd|secret|token|api[_-]?key|access[_-]?key|client[_-]?secret)\b["']?\s*[:=]\s*)(?:"[^"\r\n]*"|'[^'\r\n]*'|[^\s,;]+)"#,
            r"(?i)(\b(?:authorization\s*:\s*(?:bearer|basic)\s+))[^\s,;]+",
            r"\b(?:gh[pousr]_[A-Za-z0-9_]{12,}|github_pat_[A-Za-z0-9_]{12,}|sk-[A-Za-z0-9_-]{12,}|AKIA[0-9A-Z]{16}|ASIA[0-9A-Z]{16})\b",
        ].iter().map(|p| Regex::new(p).expect("valid built-in redaction pattern")).collect()
    })
}

/// Line-oriented filter. Keep one instance per output stream.
pub(crate) struct StreamFilter {
    line: Vec<u8>,
    dropping_line: bool,
    private_key: bool,
    quoted: Option<char>,
    max_line: usize,
    patterns: Vec<Regex>,
}

impl StreamFilter {
    pub(crate) fn new(policy: &OutputPolicy) -> Result<Self, String> {
        policy.validate()?;
        let patterns = policy
            .redact_patterns
            .iter()
            .map(|p| Regex::new(p))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "Invalid redaction pattern".to_owned())?;
        Ok(Self {
            line: Vec::new(),
            dropping_line: false,
            private_key: false,
            quoted: None,
            max_line: policy.max_line_bytes,
            patterns,
        })
    }

    /// Returns only complete, filtered lines. An incomplete tail stays in memory.
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut output = Vec::new();
        for &byte in bytes {
            if byte == b'\n' {
                if let Some(line) = self.finish_line(true) {
                    output.push(line);
                }
            } else if !self.dropping_line {
                if self.line.len() >= self.max_line {
                    self.line.clear();
                    self.dropping_line = true;
                } else {
                    self.line.push(byte);
                }
            }
        }
        output
    }

    pub(crate) fn finish(&mut self) -> Option<String> {
        if self.line.is_empty() && !self.dropping_line {
            return None;
        }
        self.finish_line(false)
    }

    fn finish_line(&mut self, newline: bool) -> Option<String> {
        let bytes = std::mem::take(&mut self.line);
        let dropped = std::mem::take(&mut self.dropping_line);
        let suffix = if newline { "\n" } else { "" };
        if dropped {
            // An oversized line may contain the start of a multiline secret.
            // Suppress the rest of this stream until it ends.
            self.private_key = true;
            return Some(format!("{REDACTED}{suffix}"));
        }
        let Ok(line) = std::str::from_utf8(&bytes) else {
            self.private_key = true;
            return Some(format!("{REDACTED}{suffix}"));
        };
        if self.private_key {
            if line.contains("-----END ") && line.contains("PRIVATE KEY-----") {
                self.private_key = false;
            }
            return None;
        }
        if line.contains("-----BEGIN ") && line.contains("PRIVATE KEY-----") {
            self.private_key =
                !(line.contains("-----END ") && line.matches("PRIVATE KEY-----").count() > 1);
            return Some(format!("{REDACTED}{suffix}"));
        }
        if let Some(quote) = self.quoted {
            if closing_quote(line, quote) {
                self.quoted = None;
            }
            return None;
        }
        // A quoted credential can span lines. Suppress its continuation.
        static OPEN_QUOTE: OnceLock<Regex> = OnceLock::new();
        let open_quote = OPEN_QUOTE.get_or_init(|| Regex::new(
            r#"(?i)\b(?:[a-z0-9]+[_-])*(?:password|passwd|pwd|secret|token|api[_-]?key|access[_-]?key|client[_-]?secret)\b["']?\s*[:=]\s*(["'])"#
        ).expect("valid quote pattern"));
        for capture in open_quote.captures_iter(line) {
            let quote = capture[1].chars().next().unwrap();
            let end = capture.get(1).unwrap().end();
            if !closing_quote(&line[end..], quote) {
                self.quoted = Some(quote);
                return Some(format!("{REDACTED}{suffix}"));
            }
        }
        let mut filtered = line.to_owned();
        for (index, pattern) in builtins().iter().enumerate() {
            filtered = if index < 2 {
                pattern
                    .replace_all(&filtered, "${1}[REDACTED]")
                    .into_owned()
            } else {
                pattern.replace_all(&filtered, REDACTED).into_owned()
            };
        }
        for pattern in &self.patterns {
            let Some(next) = replace_bounded(pattern, &filtered) else {
                return Some(format!("{REDACTED}{suffix}"));
            };
            filtered = next;
        }
        filtered.push_str(suffix);
        Some(filtered)
    }
}

fn closing_quote(text: &str, quote: char) -> bool {
    let mut escaped = false;
    for ch in text.chars() {
        if !escaped && ch == quote {
            return true;
        }
        if ch == '\\' {
            escaped = !escaped;
        } else {
            escaped = false;
        }
    }
    false
}

fn replace_bounded(pattern: &Regex, text: &str) -> Option<String> {
    let mut result = String::new();
    let mut end = 0;
    for found in pattern.find_iter(text) {
        if found.is_empty() {
            return None;
        }
        result.push_str(&text[end..found.start()]);
        result.push_str(REDACTED);
        if result.len() > MAX_LINE_BYTES {
            return None;
        }
        end = found.end();
    }
    result.push_str(&text[end..]);
    (result.len() <= MAX_LINE_BYTES).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{OutputChannel, RunOutputPayload, CURRENT_SCHEMA_VERSION};

    #[test]
    fn secrets_are_filtered_at_every_chunk_boundary() {
        let input = "OPENAI_API_KEY=abc123secret\nAuthorization: Bearer bearer-secret\npassword=\"two words\"\n";
        for split in 0..=input.len() {
            let mut filter = StreamFilter::new(&OutputPolicy::default()).unwrap();
            let mut result = filter.push(&input.as_bytes()[..split]);
            result.extend(filter.push(&input.as_bytes()[split..]));
            result.extend(filter.finish());
            let result = result.concat();
            assert!(!result.contains("abc123secret"), "{split}");
            assert!(!result.contains("bearer-secret"), "{split}");
            assert!(!result.contains("two words"), "{split}");
            assert!(result.contains(REDACTED));
        }
    }

    #[test]
    fn multiline_unicode_binary_and_overflow_are_safe() {
        let input = "-----BEGIN RSA PRIVATE KEY-----\nprivate material\n-----END RSA PRIVATE KEY-----\npassword=\"first\nsecond\"\nhello 🦀\n";
        let mut filter = StreamFilter::new(&OutputPolicy::default()).unwrap();
        let mut lines = Vec::new();
        for byte in input.as_bytes() {
            lines.extend(filter.push(&[*byte]));
        }
        lines.extend(filter.finish());
        let result = lines.concat();
        assert!(!result.contains("private material"));
        assert!(!result.contains("first"));
        assert!(!result.contains("second"));
        assert!(result.contains("hello 🦀"));

        let policy = OutputPolicy {
            max_line_bytes: 4,
            ..OutputPolicy::default()
        };
        let mut filter = StreamFilter::new(&policy).unwrap();
        assert!(!filter
            .push(b"oversized secret\nnext secret\n")
            .concat()
            .contains("secret"));
        let mut filter = StreamFilter::new(&OutputPolicy::default()).unwrap();
        assert!(!filter
            .push(b"\xffsecret\nmore secret\n")
            .concat()
            .contains("secret"));
    }

    #[test]
    fn config_inherits_rules_and_rejects_invalid_settings() {
        let config = PrivacyConfig::from_toml(
            r#"
            [default]
            max_output_bytes = 100
            redact_patterns = ["internal-[0-9]+"]
            [projects.example]
            cloud_sync_enabled = false
            redact_patterns = ["customer-[0-9]+"]
        "#,
        )
        .unwrap();
        let policy = config.for_project("example");
        assert!(!policy.cloud_sync_enabled);
        assert_eq!(policy.max_output_bytes, 100);
        assert_eq!(
            redact_text("internal-12 customer-34", &policy),
            "[REDACTED] [REDACTED]"
        );
        assert!(PrivacyConfig::from_toml("[default]\nredact_patterns = ['[']").is_err());
        assert!(PrivacyConfig::from_toml("[default]\nmax_line_bytes = 0").is_err());
        assert!(PrivacyConfig::from_toml("[default]\nredact_patterns = ['']").is_err());
    }

    #[test]
    fn meter_counts_filtered_utf8_once() {
        let mut event = EventEnvelope {
            schema_version: CURRENT_SCHEMA_VERSION,
            event_id: "event".into(),
            device_id: "device".into(),
            session_id: "session".into(),
            run_id: "run".into(),
            source: "runner".into(),
            occurred_at: "2026-01-01T00:00:00Z".into(),
            sequence: 1,
            body: EventBody::RunOutput(RunOutputPayload {
                channel: OutputChannel::Stdout,
                encoding: OutputEncoding::Utf8,
                data: "🦀".into(),
                truncated: false,
            }),
        };
        let mut meter = FilteredOutputMeter::new(1);
        assert_eq!(meter.record(&event), Ok(4));
        assert_eq!(meter.record(&event), Ok(0));
        assert_eq!(meter.bytes(), 4);
        if let EventBody::RunOutput(output) = &mut event.body {
            output.data = "other".into();
        }
        assert!(meter.record(&event).is_err());
    }
}
