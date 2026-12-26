use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use devnotify_core::{
    sort_events_by_sequence, ApprovalDecision, ApprovalResolvedPayload, EventBody, EventEnvelope,
    EventValidationError, OutputEncoding, RunCompletedPayload, RunOutputPayload,
    RunProgressPayload, RunStartedPayload, SequenceError, SequenceStatus, SequenceTracker,
    CURRENT_SCHEMA_VERSION, MAX_OUTPUT_CHARS,
};
use serde_json::{json, Value};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/events/v1")
}

fn example_paths() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(fixture_dir().join("examples"))
        .expect("examples directory should exist")
        .map(|entry| entry.expect("readable directory entry").path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
        .collect();
    paths.sort();
    paths
}

fn example_value(name: &str) -> Value {
    let path = fixture_dir().join("examples").join(name);
    serde_json::from_str(&fs::read_to_string(&path).expect("readable example"))
        .expect("valid example JSON")
}

fn parse_envelope(value: &Value) -> EventEnvelope {
    serde_json::from_value(value.clone()).expect("valid event envelope")
}

fn schema_errors(instance: &Value) -> Vec<String> {
    let schema_path = fixture_dir().join("event.schema.json");
    let schema: Value =
        serde_json::from_str(&fs::read_to_string(&schema_path).expect("readable event schema"))
            .expect("valid schema JSON");
    let validator = jsonschema::validator_for(&schema).expect("schema should compile");
    validator
        .iter_errors(instance)
        .map(|error| error.to_string())
        .collect()
}

fn event(
    event_id: &str,
    session_id: &str,
    run_id: &str,
    sequence: u64,
    body: EventBody,
) -> EventEnvelope {
    EventEnvelope {
        schema_version: CURRENT_SCHEMA_VERSION,
        event_id: event_id.to_owned(),
        device_id: "dev-test".to_owned(),
        session_id: session_id.to_owned(),
        run_id: run_id.to_owned(),
        source: "runner".to_owned(),
        occurred_at: "2026-12-25T13:55:38.294Z".to_owned(),
        sequence,
        body,
    }
}

fn started(title: &str) -> EventBody {
    EventBody::RunStarted(RunStartedPayload {
        title: Some(title.to_owned()),
        ..RunStartedPayload::default()
    })
}

fn completed() -> EventBody {
    EventBody::RunCompleted(RunCompletedPayload {
        exit_code: 0,
        duration_ms: 1000,
    })
}

#[test]
fn examples_validate_against_json_schema() {
    let paths = example_paths();
    assert_eq!(paths.len(), 10);

    for path in paths {
        let instance: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("readable example"))
                .expect("valid example JSON");
        let errors = schema_errors(&instance);
        assert!(
            errors.is_empty(),
            "{} failed JSON Schema validation: {errors:?}",
            path.display()
        );
    }
}

#[test]
fn examples_deserialize_validate_and_round_trip() {
    let paths = example_paths();
    let mut types = BTreeSet::new();
    let mut terminal_types = BTreeSet::new();

    for path in paths {
        let raw = fs::read_to_string(&path).expect("readable example");
        let value: Value = serde_json::from_str(&raw).expect("valid example JSON");
        let envelope: EventEnvelope = serde_json::from_str(&raw).expect("deserializable envelope");

        envelope.validate().expect("example should validate");
        assert_eq!(envelope.body.event_type(), value["type"]);
        assert_eq!(
            envelope.schema_version,
            value["schema_version"].as_u64().expect("u64") as u16
        );

        let serialized = serde_json::to_value(&envelope).expect("serializable envelope");
        assert_eq!(
            serialized,
            value,
            "{} changed on round-trip",
            path.display()
        );

        let reparsed: EventEnvelope =
            serde_json::from_value(serialized).expect("round-tripped envelope should parse");
        assert_eq!(reparsed, envelope);

        types.insert(envelope.body.event_type());
        if envelope.body.is_terminal() {
            terminal_types.insert(envelope.body.event_type());
        }
    }

    assert_eq!(
        types,
        BTreeSet::from([
            "approval.expired",
            "approval.requested",
            "approval.resolved",
            "run.completed",
            "run.failed",
            "run.interrupted",
            "run.output",
            "run.progress",
            "run.started",
        ])
    );
    assert_eq!(
        terminal_types,
        BTreeSet::from([
            "approval.expired",
            "approval.resolved",
            "run.completed",
            "run.failed",
            "run.interrupted",
        ])
    );
}

#[test]
fn accepts_unknown_fields_in_envelope_and_payload() {
    let mut value = example_value("run.progress.json");
    value["future_envelope_field"] = json!({ "nested": true });
    value["payload"]["future_payload_field"] = json!([1, 2, 3]);

    assert!(
        schema_errors(&value).is_empty(),
        "schema must allow unknown fields"
    );

    let envelope = parse_envelope(&value);
    envelope
        .validate()
        .expect("unknown fields must not break validation");
}

#[test]
fn optional_output_fields_default_to_utf8_and_not_truncated() {
    let mut value = example_value("run.output.json");
    value["payload"] = json!({ "channel": "stdout", "data": "hello" });

    assert!(schema_errors(&value).is_empty());
    let envelope = parse_envelope(&value);
    envelope.validate().expect("defaults should validate");

    match &envelope.body {
        EventBody::RunOutput(payload) => {
            assert_eq!(payload.encoding, OutputEncoding::Utf8);
            assert!(!payload.truncated);
        }
        other => panic!("unexpected body: {other:?}"),
    }

    let serialized = serde_json::to_value(&envelope).expect("serializable envelope");
    assert_eq!(serialized["payload"]["encoding"], "utf8");
    assert!(serialized["payload"].get("truncated").is_none());
}

#[test]
fn rejects_unsupported_schema_versions() {
    for version in [0_u16, 2, u16::MAX] {
        let mut value = example_value("run.started.json");
        value["schema_version"] = json!(version);
        assert!(!schema_errors(&value).is_empty());

        let envelope = parse_envelope(&value);
        assert_eq!(
            envelope.validate(),
            Err(EventValidationError::UnsupportedSchemaVersion {
                found: version,
                supported: CURRENT_SCHEMA_VERSION,
            })
        );
    }
}

#[test]
fn rejects_unknown_types_and_enum_values() {
    let mut value = example_value("run.started.json");
    value["type"] = json!("run.paused");
    assert!(!schema_errors(&value).is_empty());
    assert!(serde_json::from_value::<EventEnvelope>(value).is_err());

    let mut value = example_value("run.output.json");
    value["payload"]["channel"] = json!("console");
    assert!(serde_json::from_value::<EventEnvelope>(value).is_err());

    let mut value = example_value("run.output.json");
    value["payload"]["encoding"] = json!("hex");
    assert!(serde_json::from_value::<EventEnvelope>(value).is_err());

    let mut value = example_value("approval.resolved.json");
    value["payload"]["decision"] = json!("maybe");
    assert!(serde_json::from_value::<EventEnvelope>(value).is_err());
}

#[test]
fn rejects_missing_required_fields() {
    let paths = example_paths();
    for path in paths {
        let raw = fs::read_to_string(&path).expect("readable example");
        let value: Value = serde_json::from_str(&raw).expect("valid example JSON");

        for field in [
            "schema_version",
            "event_id",
            "device_id",
            "session_id",
            "run_id",
            "source",
            "type",
            "occurred_at",
            "sequence",
            "payload",
        ] {
            let mut candidate = value.clone();
            candidate.as_object_mut().expect("object").remove(field);
            assert!(
                serde_json::from_value::<EventEnvelope>(candidate).is_err(),
                "{} should require '{field}'",
                path.display()
            );
        }
    }

    let mut value = example_value("approval.requested.json");
    value["payload"].as_object_mut().unwrap().remove("action");
    assert!(serde_json::from_value::<EventEnvelope>(value).is_err());

    let mut value = example_value("run.output.json");
    value["payload"].as_object_mut().unwrap().remove("data");
    assert!(serde_json::from_value::<EventEnvelope>(value).is_err());

    let mut value = example_value("run.progress.json");
    value["payload"]
        .as_object_mut()
        .unwrap()
        .remove("elapsed_ms");
    assert!(serde_json::from_value::<EventEnvelope>(value).is_err());
}

#[test]
fn rejects_invalid_identifiers() {
    let long_id = "a".repeat(129);
    let invalid_ids = ["", "has space", "bad/slash", "bad.dot", long_id.as_str()];

    for field in ["event_id", "device_id", "session_id", "run_id"] {
        for invalid in invalid_ids {
            let mut value = example_value("run.started.json");
            value[field] = json!(invalid);
            let envelope = parse_envelope(&value);
            assert_eq!(
                envelope.validate(),
                Err(EventValidationError::InvalidId { field })
            );
        }
    }

    let mut value = example_value("approval.requested.json");
    value["payload"]["approval_id"] = json!("bad id");
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::InvalidId {
            field: "approval_id"
        })
    );

    let mut value = example_value("run.started.json");
    value["event_id"] = json!("a".repeat(128));
    parse_envelope(&value)
        .validate()
        .expect("128-character identifiers are allowed");
}

#[test]
fn rejects_invalid_source_and_timestamps() {
    for source in ["", "Runner", "9bad!", "has space", &"a".repeat(65)] {
        let mut value = example_value("run.started.json");
        value["source"] = json!(source);
        assert_eq!(
            parse_envelope(&value).validate(),
            Err(EventValidationError::InvalidSource)
        );
    }

    for timestamp in [
        "not-a-date",
        "2026-12-25 13:55:38Z",
        "2026-12-25T13:55:38+00:00",
        "2026-12-25t13:55:38Z",
        "2026-13-25T13:55:38Z",
        "2026-12-25T13:55:38",
    ] {
        let mut value = example_value("run.started.json");
        value["occurred_at"] = json!(timestamp);
        assert_eq!(
            parse_envelope(&value).validate(),
            Err(EventValidationError::InvalidTimestamp {
                field: "occurred_at"
            })
        );
    }

    let mut value = example_value("approval.requested.json");
    value["payload"]["expires_at"] = json!("tomorrow");
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::InvalidTimestamp {
            field: "expires_at"
        })
    );
}

#[test]
fn rejects_zero_sequence_and_invalid_payloads() {
    let mut value = example_value("run.started.json");
    value["sequence"] = json!(0);
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::ZeroSequence)
    );

    let mut value = example_value("run.output.base64.json");
    value["payload"]["data"] = json!("not base64!");
    assert!(!schema_errors(&value).is_empty());
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::InvalidBase64)
    );

    let mut value = example_value("run.output.json");
    value["payload"]["data"] = json!("");
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::EmptyField { field: "data" })
    );

    let mut value = example_value("run.output.json");
    let too_long = "a".repeat(MAX_OUTPUT_CHARS + 1);
    value["payload"]["data"] = json!(too_long);
    assert!(!schema_errors(&value).is_empty());
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::FieldTooLong {
            field: "data",
            max_chars: MAX_OUTPUT_CHARS,
            actual_chars: MAX_OUTPUT_CHARS + 1,
        })
    );

    let mut value = example_value("run.progress.json");
    value["payload"]["percent"] = json!(100);
    assert!(!schema_errors(&value).is_empty());
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::InvalidPercent { value: 100 })
    );

    let mut value = example_value("run.progress.json");
    value["payload"]["expected_ms"] = json!(0);
    assert!(!schema_errors(&value).is_empty());
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::InvalidExpectedDuration)
    );

    let mut value = example_value("run.completed.json");
    value["payload"]["exit_code"] = json!(1);
    assert!(!schema_errors(&value).is_empty());
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::InvalidExitCode {
            event: "run.completed",
            exit_code: 1,
        })
    );

    let mut value = example_value("run.failed.json");
    value["payload"]["exit_code"] = json!(0);
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::InvalidExitCode {
            event: "run.failed",
            exit_code: 0,
        })
    );

    let mut value = example_value("run.started.json");
    value["payload"]["title"] = json!("");
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::EmptyField { field: "title" })
    );

    let mut value = example_value("run.started.json");
    value["payload"]["title"] = json!("t".repeat(513));
    assert!(!schema_errors(&value).is_empty());
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::FieldTooLong {
            field: "title",
            max_chars: 512,
            actual_chars: 513,
        })
    );

    let mut value = example_value("approval.requested.json");
    value["payload"]["action"] = json!("");
    assert_eq!(
        parse_envelope(&value).validate(),
        Err(EventValidationError::EmptyField { field: "action" })
    );
}

#[test]
fn tracker_accepts_in_order_events_and_deduplicates() {
    let mut tracker = SequenceTracker::new("ses-a");
    assert_eq!(tracker.next_expected_sequence(), 1);

    let first = event("evt-1", "ses-a", "run-1", 1, started("tests"));
    let second = event("evt-2", "ses-a", "run-1", 2, completed());
    first.validate().unwrap();
    second.validate().unwrap();

    assert_eq!(tracker.accept(&first), Ok(SequenceStatus::InOrder));
    assert_eq!(tracker.next_expected_sequence(), 2);
    assert_eq!(tracker.accept(&first), Ok(SequenceStatus::Duplicate));
    assert_eq!(tracker.next_expected_sequence(), 2);
    assert_eq!(tracker.accept(&second), Ok(SequenceStatus::InOrder));
    assert_eq!(tracker.next_expected_sequence(), 3);

    let mut modified = first.clone();
    modified.body = started("different title");
    assert_eq!(
        tracker.accept(&modified),
        Err(SequenceError::EventIdConflict {
            event_id: "evt-1".to_owned(),
        })
    );

    let conflicting_sequence = event("evt-3", "ses-a", "run-1", 2, completed());
    assert_eq!(
        tracker.accept(&conflicting_sequence),
        Err(SequenceError::SequenceConflict {
            sequence: 2,
            existing_event_id: "evt-2".to_owned(),
            incoming_event_id: "evt-3".to_owned(),
        })
    );
    assert_eq!(tracker.next_expected_sequence(), 3);

    let other_session = event("evt-4", "ses-b", "run-2", 1, started("other"));
    assert_eq!(
        tracker.accept(&other_session),
        Err(SequenceError::WrongSession {
            expected: "ses-a".to_owned(),
            actual: "ses-b".to_owned(),
        })
    );

    let zero = event("evt-5", "ses-a", "run-1", 0, started("zero"));
    assert_eq!(tracker.accept(&zero), Err(SequenceError::ZeroSequence));
}

#[test]
fn tracker_reports_gaps_and_resolves_out_of_order_events() {
    let mut tracker = SequenceTracker::new("ses-a");

    let third = event("evt-3", "ses-a", "run-1", 3, completed());
    assert_eq!(
        tracker.accept(&third),
        Ok(SequenceStatus::Gap {
            expected: 1,
            received: 3,
        })
    );
    assert_eq!(tracker.next_expected_sequence(), 1);

    let first = event("evt-1", "ses-a", "run-1", 1, started("tests"));
    assert_eq!(tracker.accept(&first), Ok(SequenceStatus::InOrder));
    assert_eq!(tracker.next_expected_sequence(), 2);

    let second = event("evt-2", "ses-a", "run-1", 2, completed());
    assert_eq!(tracker.accept(&second), Ok(SequenceStatus::InOrder));
    assert_eq!(tracker.next_expected_sequence(), 4);

    let fourth = event("evt-4", "ses-a", "run-2", 4, started("next"));
    assert_eq!(tracker.accept(&fourth), Ok(SequenceStatus::InOrder));
    assert_eq!(tracker.next_expected_sequence(), 5);

    let mut waiting = SequenceTracker::new("ses-a");
    let first = event("evt-10", "ses-a", "run-1", 1, started("tests"));
    let fourth = event("evt-13", "ses-a", "run-1", 4, completed());
    assert_eq!(waiting.accept(&first), Ok(SequenceStatus::InOrder));
    assert_eq!(
        waiting.accept(&fourth),
        Ok(SequenceStatus::Gap {
            expected: 2,
            received: 4,
        })
    );
    assert_eq!(waiting.next_expected_sequence(), 2);

    let mut other_session = SequenceTracker::new("ses-b");
    let other_first = event("evt-20", "ses-b", "run-1", 1, started("other"));
    assert_eq!(
        other_session.accept(&other_first),
        Ok(SequenceStatus::InOrder)
    );
    assert_eq!(other_session.next_expected_sequence(), 2);
}

#[test]
fn sorts_events_by_session_and_sequence() {
    let mut events = vec![
        event("evt-3", "ses-a", "run-1", 3, completed()),
        event("evt-1", "ses-b", "run-2", 1, started("b")),
        event("evt-1", "ses-a", "run-1", 1, started("a")),
        event("evt-2", "ses-a", "run-1", 2, completed()),
    ];

    sort_events_by_sequence(&mut events);

    let order: Vec<(&str, u64)> = events
        .iter()
        .map(|envelope| (envelope.session_id.as_str(), envelope.sequence))
        .collect();
    assert_eq!(
        order,
        vec![("ses-a", 1), ("ses-a", 2), ("ses-a", 3), ("ses-b", 1)]
    );
}

#[test]
fn finishing_a_run_does_not_close_the_session() {
    let mut tracker = SequenceTracker::new("ses-1");

    let first_turn_start = event("evt-1", "ses-1", "run-1", 1, started("first turn"));
    let first_turn_end = event("evt-2", "ses-1", "run-1", 2, completed());
    assert!(!first_turn_start.body.is_terminal());
    assert!(first_turn_end.body.is_terminal());

    assert_eq!(
        tracker.accept(&first_turn_start),
        Ok(SequenceStatus::InOrder)
    );
    assert_eq!(tracker.accept(&first_turn_end), Ok(SequenceStatus::InOrder));
    assert_eq!(tracker.next_expected_sequence(), 3);

    let second_turn_start = event("evt-3", "ses-1", "run-2", 3, started("second turn"));
    second_turn_start.validate().unwrap();
    assert_eq!(
        tracker.accept(&second_turn_start),
        Ok(SequenceStatus::InOrder)
    );
    assert_eq!(tracker.next_expected_sequence(), 4);

    let third_turn = event("evt-4", "ses-1", "run-3", 4, completed());
    assert_eq!(tracker.accept(&third_turn), Ok(SequenceStatus::InOrder));
}

#[test]
fn typed_payload_round_trips_without_default_noise() {
    let envelope = event(
        "evt-1",
        "ses-a",
        "run-1",
        1,
        EventBody::RunOutput(RunOutputPayload {
            channel: devnotify_core::OutputChannel::Stdout,
            encoding: OutputEncoding::Utf8,
            data: "hello".to_owned(),
            truncated: false,
        }),
    );
    envelope.validate().unwrap();
    let serialized = serde_json::to_value(&envelope).unwrap();
    assert!(serialized["payload"].get("truncated").is_none());

    let progress = EventBody::RunProgress(RunProgressPayload {
        elapsed_ms: 1000,
        expected_ms: Some(5000),
        percent: Some(20),
        is_slowdown: Some(false),
        stage: Some("building".to_owned()),
    });
    let envelope = event("evt-2", "ses-a", "run-1", 2, progress);
    envelope.validate().unwrap();
    let serialized = serde_json::to_value(&envelope).unwrap();
    assert_eq!(serialized["payload"]["expected_ms"], 5000);

    let resolved = EventBody::ApprovalResolved(ApprovalResolvedPayload {
        approval_id: "apr_1".to_owned(),
        decision: ApprovalDecision::Denied,
    });
    let envelope = event("evt-3", "ses-a", "run-1", 3, resolved);
    envelope.validate().unwrap();
    let serialized = serde_json::to_value(&envelope).unwrap();
    assert_eq!(serialized["type"], "approval.resolved");
    assert_eq!(serialized["payload"]["decision"], "denied");
}
