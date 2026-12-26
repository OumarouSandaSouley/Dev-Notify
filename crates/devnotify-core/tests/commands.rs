use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use devnotify_core::{
    ApprovalDecision, CommandBody, CommandLedger, CommandLedgerError, CommandOutcome,
    CommandReceipt, CommandRejection, CommandState, CommandValidationError, ControlCommand,
    DecisionCommand, DecisionSource, InterruptCommand, MessageCommand, ResumeCommand, StartCommand,
    COMMAND_SCHEMA_VERSION, MAX_MESSAGE_CHARS, MAX_PROMPT_CHARS,
};
use serde_json::{json, Value};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/commands/v1")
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

fn schema_errors(instance: &Value) -> Vec<String> {
    let schema_path = fixture_dir().join("command.schema.json");
    let schema: Value =
        serde_json::from_str(&fs::read_to_string(&schema_path).expect("readable command schema"))
            .expect("valid schema JSON");
    let validator = jsonschema::validator_for(&schema).expect("schema should compile");
    validator
        .iter_errors(instance)
        .map(|error| error.to_string())
        .collect()
}

fn at(value: &str) -> OffsetDateTime {
    OffsetDateTime::parse(value, &Rfc3339).expect("valid test timestamp")
}

fn base(command_id: &str, idempotency_key: &str, body: CommandBody) -> ControlCommand {
    ControlCommand {
        schema_version: COMMAND_SCHEMA_VERSION,
        command_id: command_id.to_owned(),
        idempotency_key: idempotency_key.to_owned(),
        owner_id: "user-1".to_owned(),
        device_id: "device-1".to_owned(),
        session_id: "session-1".to_owned(),
        run_id: None,
        issued_at: "2026-12-26T10:00:00Z".to_owned(),
        expires_at: "2026-12-26T10:05:00Z".to_owned(),
        body,
    }
}

fn start_command(command_id: &str, idempotency_key: &str) -> ControlCommand {
    base(
        command_id,
        idempotency_key,
        CommandBody::Start(StartCommand {
            agent: "codex".to_owned(),
            prompt: Some("Run the tests".to_owned()),
            cwd: None,
        }),
    )
}

fn decision_command(
    command_id: &str,
    idempotency_key: &str,
    approval_id: &str,
    decision: ApprovalDecision,
) -> ControlCommand {
    base(
        command_id,
        idempotency_key,
        CommandBody::Decision(DecisionCommand {
            approval_id: approval_id.to_owned(),
            decision,
            reason: None,
        }),
    )
}

#[test]
fn examples_validate_against_json_schema() {
    let paths = example_paths();
    assert_eq!(paths.len(), 5);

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

    for path in paths {
        let raw = fs::read_to_string(&path).expect("readable example");
        let value: Value = serde_json::from_str(&raw).expect("valid example JSON");
        let command: ControlCommand =
            serde_json::from_str(&raw).expect("deserializable control command");

        command.validate().expect("example should validate");
        assert_eq!(command.body.command_type(), value["type"]);
        assert_eq!(
            command.schema_version,
            value["schema_version"].as_u64().expect("u64") as u16
        );

        let serialized = serde_json::to_value(&command).expect("serializable command");
        assert_eq!(
            serialized,
            value,
            "{} changed on round-trip",
            path.display()
        );

        let reparsed: ControlCommand =
            serde_json::from_value(serialized).expect("round-tripped command should parse");
        assert_eq!(reparsed, command);

        types.insert(command.body.command_type());
    }

    assert_eq!(
        types,
        BTreeSet::from(["decision", "interrupt", "message", "resume", "start"])
    );
}

#[test]
fn accepts_unknown_fields_in_envelope_and_payload() {
    let mut value = example_value("start.json");
    value["future_envelope_field"] = json!({ "nested": true });
    value["payload"]["future_payload_field"] = json!(["a", "b"]);

    assert!(
        schema_errors(&value).is_empty(),
        "schema must allow unknown fields"
    );

    let command: ControlCommand =
        serde_json::from_value(value).expect("unknown fields must deserialize");
    command
        .validate()
        .expect("unknown fields must not break validation");
}

#[test]
fn optional_fields_are_omitted_on_serialization() {
    let command = base(
        "cmd-resume",
        "idem-resume",
        CommandBody::Resume(ResumeCommand::default()),
    );
    let serialized = serde_json::to_value(&command).expect("serializable command");
    assert!(serialized.get("run_id").is_none());
    assert_eq!(serialized["payload"], json!({}));
    assert_eq!(serialized["type"], "resume");
    assert!(schema_errors(&serialized).is_empty());
}

#[test]
fn rejects_invalid_envelope_fields() {
    let valid = start_command("cmd-1", "idem-1");

    let mut unsupported = valid.clone();
    unsupported.schema_version = 2;
    assert!(matches!(
        unsupported.validate(),
        Err(CommandValidationError::UnsupportedSchemaVersion {
            found: 2,
            supported: 1
        })
    ));

    for field in [
        "command_id",
        "idempotency_key",
        "owner_id",
        "device_id",
        "session_id",
    ] {
        let mut command = valid.clone();
        match field {
            "command_id" => command.command_id = "bad id!".to_owned(),
            "idempotency_key" => command.idempotency_key.clear(),
            "owner_id" => command.owner_id = "x".repeat(129),
            "device_id" => command.device_id = "device/1".to_owned(),
            "session_id" => command.session_id.clear(),
            _ => unreachable!(),
        }
        assert!(
            matches!(
                command.validate(),
                Err(CommandValidationError::InvalidId { .. })
            ),
            "{field} should be rejected"
        );
    }

    let mut bad_run_id = valid.clone();
    bad_run_id.run_id = Some("run id".to_owned());
    assert!(matches!(
        bad_run_id.validate(),
        Err(CommandValidationError::InvalidId { field: "run_id" })
    ));

    let mut bad_issued = valid.clone();
    bad_issued.issued_at = "2026-12-26T10:00:00+01:00".to_owned();
    assert!(matches!(
        bad_issued.validate(),
        Err(CommandValidationError::InvalidTimestamp { field: "issued_at" })
    ));

    let mut bad_expires = valid.clone();
    bad_expires.expires_at = "not-a-timestamp".to_owned();
    assert!(matches!(
        bad_expires.validate(),
        Err(CommandValidationError::InvalidTimestamp {
            field: "expires_at"
        })
    ));

    let mut equal_deadline = valid.clone();
    equal_deadline.expires_at = equal_deadline.issued_at.clone();
    assert_eq!(
        equal_deadline.validate(),
        Err(CommandValidationError::DeadlineNotAfterIssuedAt)
    );

    let mut earlier_deadline = valid.clone();
    earlier_deadline.expires_at = "2026-12-26T09:59:59Z".to_owned();
    assert_eq!(
        earlier_deadline.validate(),
        Err(CommandValidationError::DeadlineNotAfterIssuedAt)
    );
}

#[test]
fn rejects_invalid_payloads() {
    let mut bad_agent = start_command("cmd-1", "idem-1");
    bad_agent.body = CommandBody::Start(StartCommand {
        agent: "Codex".to_owned(),
        prompt: None,
        cwd: None,
    });
    assert_eq!(
        bad_agent.validate(),
        Err(CommandValidationError::InvalidAgent)
    );

    let mut empty_prompt = start_command("cmd-1", "idem-1");
    empty_prompt.body = CommandBody::Start(StartCommand {
        agent: "codex".to_owned(),
        prompt: Some(String::new()),
        cwd: None,
    });
    assert_eq!(
        empty_prompt.validate(),
        Err(CommandValidationError::EmptyField { field: "prompt" })
    );

    let mut long_prompt = start_command("cmd-1", "idem-1");
    long_prompt.body = CommandBody::Resume(ResumeCommand {
        prompt: Some("a".repeat(MAX_PROMPT_CHARS + 1)),
    });
    assert!(matches!(
        long_prompt.validate(),
        Err(CommandValidationError::FieldTooLong {
            field: "prompt",
            max_chars: MAX_PROMPT_CHARS,
            ..
        })
    ));

    let mut empty_message = base(
        "cmd-1",
        "idem-1",
        CommandBody::Message(MessageCommand {
            text: String::new(),
        }),
    );
    assert_eq!(
        empty_message.validate(),
        Err(CommandValidationError::EmptyField { field: "text" })
    );
    empty_message.body = CommandBody::Message(MessageCommand {
        text: "a".repeat(MAX_MESSAGE_CHARS + 1),
    });
    assert!(matches!(
        empty_message.validate(),
        Err(CommandValidationError::FieldTooLong {
            field: "text",
            max_chars: MAX_MESSAGE_CHARS,
            ..
        })
    ));

    let interrupt_without_run = base(
        "cmd-1",
        "idem-1",
        CommandBody::Interrupt(InterruptCommand {
            reason: Some("user_cancelled".to_owned()),
        }),
    );
    assert_eq!(
        interrupt_without_run.validate(),
        Err(CommandValidationError::MissingRunIdForInterrupt)
    );

    let mut bad_approval =
        decision_command("cmd-1", "idem-1", "approval id", ApprovalDecision::Approved);
    assert!(matches!(
        bad_approval.validate(),
        Err(CommandValidationError::InvalidId {
            field: "approval_id"
        })
    ));

    bad_approval.body = CommandBody::Decision(DecisionCommand {
        approval_id: "approval-1".to_owned(),
        decision: ApprovalDecision::Denied,
        reason: Some("r".repeat(129)),
    });
    assert!(matches!(
        bad_approval.validate(),
        Err(CommandValidationError::FieldTooLong {
            field: "reason",
            ..
        })
    ));
}

#[test]
fn json_schema_rejects_structural_violations() {
    let mut missing_payload_field = example_value("message.json");
    missing_payload_field["payload"] = json!({});
    assert!(!schema_errors(&missing_payload_field).is_empty());

    let mut interrupt_without_run = example_value("interrupt.json");
    interrupt_without_run
        .as_object_mut()
        .expect("object")
        .remove("run_id");
    assert!(!schema_errors(&interrupt_without_run).is_empty());

    let mut unknown_type = example_value("start.json");
    unknown_type["type"] = json!("pause");
    assert!(!schema_errors(&unknown_type).is_empty());

    let mut wrong_version = example_value("start.json");
    wrong_version["schema_version"] = json!(2);
    assert!(!schema_errors(&wrong_version).is_empty());

    let mut bad_decision = example_value("decision.json");
    bad_decision["payload"]["decision"] = json!("maybe");
    assert!(!schema_errors(&bad_decision).is_empty());

    assert!(serde_json::from_value::<ControlCommand>(missing_payload_field).is_err());
    assert!(serde_json::from_value::<ControlCommand>(unknown_type).is_err());
    assert!(serde_json::from_value::<ControlCommand>(bad_decision).is_err());
}

#[test]
fn ledger_receives_executes_and_refuses_terminal_changes() {
    let mut ledger = CommandLedger::new();
    let now = at("2026-12-26T10:01:00Z");
    let command = start_command("cmd-1", "idem-1");

    let receipt = ledger
        .receive(command, now)
        .expect("valid command should be accepted");
    let CommandReceipt::Received(record) = receipt else {
        panic!("expected received, got {receipt:?}");
    };
    assert_eq!(record.state, CommandState::Received);
    assert_eq!(record.rejection, None);

    let outcome = ledger
        .execute("cmd-1", at("2026-12-26T10:02:00Z"))
        .expect("received command should execute");
    let CommandOutcome::Executed(record) = outcome else {
        panic!("expected executed, got {outcome:?}");
    };
    assert_eq!(record.state, CommandState::Executed);
    assert_eq!(
        ledger.get("cmd-1").expect("stored").state,
        CommandState::Executed
    );

    let err = ledger
        .execute("cmd-1", at("2026-12-26T10:03:00Z"))
        .expect_err("terminal state must not execute twice");
    assert_eq!(
        err,
        CommandLedgerError::InvalidTransition {
            command_id: "cmd-1".to_owned(),
            state: CommandState::Executed,
        }
    );
    let err = ledger
        .reject("cmd-1", CommandRejection::UnsupportedCapability)
        .expect_err("terminal state must not reject");
    assert!(matches!(err, CommandLedgerError::InvalidTransition { .. }));
}

#[test]
fn ledger_rejects_a_received_command_with_a_reason() {
    let mut ledger = CommandLedger::new();
    let command = start_command("cmd-1", "idem-1");
    ledger
        .receive(command, at("2026-12-26T10:01:00Z"))
        .expect("valid command");

    let outcome = ledger
        .reject("cmd-1", CommandRejection::UnsupportedCapability)
        .expect("received command can be rejected");
    let CommandOutcome::Rejected(record) = outcome else {
        panic!("expected rejected, got {outcome:?}");
    };
    assert_eq!(record.state, CommandState::Rejected);
    assert_eq!(
        record.rejection,
        Some(CommandRejection::UnsupportedCapability)
    );
    assert_eq!(
        ledger.get("cmd-1").expect("stored").rejection,
        Some(CommandRejection::UnsupportedCapability)
    );
}

#[test]
fn ledger_expires_commands_at_the_deadline() {
    let mut ledger = CommandLedger::new();
    let command = start_command("cmd-1", "idem-1");
    ledger
        .receive(command, at("2026-12-26T10:01:00Z"))
        .expect("accepted before deadline");

    let due_before = ledger.expire_due(at("2026-12-26T10:04:59Z"));
    assert!(due_before.is_empty());
    assert_eq!(
        ledger.get("cmd-1").expect("stored").state,
        CommandState::Received
    );

    let due = ledger.expire_due(at("2026-12-26T10:05:00Z"));
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].command.command_id, "cmd-1");
    assert_eq!(due[0].state, CommandState::Expired);
    assert_eq!(
        ledger.get("cmd-1").expect("stored").state,
        CommandState::Expired
    );

    let err = ledger
        .execute("cmd-1", at("2026-12-26T10:05:00Z"))
        .expect_err("expired command must not execute");
    assert_eq!(
        err,
        CommandLedgerError::InvalidTransition {
            command_id: "cmd-1".to_owned(),
            state: CommandState::Expired,
        }
    );

    let late = start_command("cmd-2", "idem-2");
    let receipt = ledger
        .receive(late, at("2026-12-26T10:05:00Z"))
        .expect("late command is stored as expired");
    let CommandReceipt::Expired(record) = receipt else {
        panic!("expected expired, got {receipt:?}");
    };
    assert_eq!(record.state, CommandState::Expired);
    assert_eq!(record.rejection, None);
}

#[test]
fn ledger_expires_when_execute_runs_past_the_deadline() {
    let mut ledger = CommandLedger::new();
    ledger
        .receive(start_command("cmd-1", "idem-1"), at("2026-12-26T10:01:00Z"))
        .expect("accepted");

    let outcome = ledger
        .execute("cmd-1", at("2026-12-26T10:05:00Z"))
        .expect("expiry is a normal outcome");
    let CommandOutcome::Expired(record) = outcome else {
        panic!("expected expired, got {outcome:?}");
    };
    assert_eq!(record.state, CommandState::Expired);
    assert_eq!(
        ledger.get("cmd-1").expect("stored").state,
        CommandState::Expired
    );
}

#[test]
fn replay_returns_the_stored_record_without_duplicate_execution() {
    let mut ledger = CommandLedger::new();
    let command = start_command("cmd-1", "idem-1");
    ledger
        .receive(command.clone(), at("2026-12-26T10:01:00Z"))
        .expect("first receive");

    let replay = ledger
        .receive(command.clone(), at("2026-12-26T10:01:30Z"))
        .expect("replay is not an error");
    let CommandReceipt::Duplicate(record) = replay else {
        panic!("expected duplicate, got {replay:?}");
    };
    assert_eq!(record.state, CommandState::Received);

    ledger
        .execute("cmd-1", at("2026-12-26T10:02:00Z"))
        .expect("execute once");

    let after_execute = ledger
        .receive(command, at("2026-12-26T10:03:00Z"))
        .expect("replay after execution");
    let CommandReceipt::Duplicate(record) = after_execute else {
        panic!("expected duplicate, got {after_execute:?}");
    };
    assert_eq!(record.state, CommandState::Executed);
    assert!(matches!(
        ledger.execute("cmd-1", at("2026-12-26T10:04:00Z")),
        Err(CommandLedgerError::InvalidTransition { .. })
    ));
}

#[test]
fn changed_target_or_payload_with_same_idempotency_key_conflicts() {
    let mut ledger = CommandLedger::new();
    let original = start_command("cmd-1", "idem-1");
    ledger
        .receive(original.clone(), at("2026-12-26T10:01:00Z"))
        .expect("first receive");

    let mut changed_target = original.clone();
    changed_target.device_id = "device-2".to_owned();
    let err = ledger
        .receive(changed_target, at("2026-12-26T10:01:10Z"))
        .expect_err("changed target must conflict");
    assert_eq!(
        err,
        CommandLedgerError::IdempotencyConflict {
            idempotency_key: "idem-1".to_owned(),
            existing_command_id: "cmd-1".to_owned(),
            incoming_command_id: "cmd-1".to_owned(),
        }
    );

    let mut changed_session = original.clone();
    changed_session.session_id = "session-2".to_owned();
    assert!(matches!(
        ledger.receive(changed_session, at("2026-12-26T10:01:15Z")),
        Err(CommandLedgerError::IdempotencyConflict { .. })
    ));

    let mut changed_payload = original.clone();
    changed_payload.body = CommandBody::Message(MessageCommand {
        text: "different".to_owned(),
    });
    assert!(matches!(
        ledger.receive(changed_payload, at("2026-12-26T10:01:20Z")),
        Err(CommandLedgerError::IdempotencyConflict { .. })
    ));

    let mut reused_command_id = original.clone();
    reused_command_id.idempotency_key = "idem-2".to_owned();
    assert_eq!(
        ledger
            .receive(reused_command_id, at("2026-12-26T10:01:25Z"))
            .expect_err("command id must be unique"),
        CommandLedgerError::CommandIdConflict {
            command_id: "cmd-1".to_owned(),
            existing_idempotency_key: "idem-1".to_owned(),
        }
    );
    assert_eq!(
        ledger.get("cmd-1").expect("original still stored").command,
        original
    );

    let mut other_owner = start_command("cmd-2", "idem-1");
    other_owner.owner_id = "user-2".to_owned();
    assert!(matches!(
        ledger
            .receive(other_owner, at("2026-12-26T10:01:30Z"))
            .expect("idempotency keys are scoped per owner"),
        CommandReceipt::Received(_)
    ));
}

#[test]
fn local_decision_rejects_later_remote_decision() {
    let mut ledger = CommandLedger::new();
    let rejected = ledger
        .record_local_decision("approval-1", ApprovalDecision::Denied)
        .expect("first local decision is recorded");
    assert!(rejected.is_empty());
    let resolution = ledger
        .approval_resolution("approval-1")
        .expect("local resolution stored");
    assert_eq!(resolution.decision, ApprovalDecision::Denied);
    assert_eq!(resolution.source, DecisionSource::Local);
    assert_eq!(resolution.command_id, None);

    let duplicate_local = ledger
        .record_local_decision("approval-1", ApprovalDecision::Denied)
        .expect_err("second local decision must fail");
    assert!(matches!(
        duplicate_local,
        CommandLedgerError::ApprovalAlreadyResolved {
            source: DecisionSource::Local,
            ..
        }
    ));

    let remote = decision_command(
        "cmd-dec",
        "idem-dec",
        "approval-1",
        ApprovalDecision::Approved,
    );
    let receipt = ledger
        .receive(remote, at("2026-12-26T10:01:00Z"))
        .expect("conflicting decision is stored as rejected");
    let CommandReceipt::Rejected(record) = receipt else {
        panic!("expected rejected, got {receipt:?}");
    };
    assert_eq!(record.state, CommandState::Rejected);
    assert_eq!(
        record.rejection,
        Some(CommandRejection::ConflictWithLocalDecision)
    );
    assert!(matches!(
        ledger.execute("cmd-dec", at("2026-12-26T10:02:00Z")),
        Err(CommandLedgerError::InvalidTransition {
            state: CommandState::Rejected,
            ..
        })
    ));
    assert_eq!(
        ledger
            .approval_resolution("approval-1")
            .expect("resolution")
            .decision,
        ApprovalDecision::Denied
    );
}

#[test]
fn local_decision_preempts_pending_remote_decision() {
    let mut ledger = CommandLedger::new();
    let remote = decision_command(
        "cmd-dec",
        "idem-dec",
        "approval-1",
        ApprovalDecision::Approved,
    );
    let receipt = ledger
        .receive(remote, at("2026-12-26T10:01:00Z"))
        .expect("remote decision is pending");
    let CommandReceipt::Received(record) = receipt else {
        panic!("expected received, got {receipt:?}");
    };
    assert_eq!(record.state, CommandState::Received);
    assert!(ledger.approval_resolution("approval-1").is_none());

    let rejected = ledger
        .record_local_decision("approval-1", ApprovalDecision::Denied)
        .expect("local decision wins");
    assert_eq!(rejected, vec!["cmd-dec".to_owned()]);
    let record = ledger.get("cmd-dec").expect("stored");
    assert_eq!(record.state, CommandState::Rejected);
    assert_eq!(
        record.rejection,
        Some(CommandRejection::ConflictWithLocalDecision)
    );
    assert_eq!(
        ledger
            .approval_resolution("approval-1")
            .expect("resolution")
            .source,
        DecisionSource::Local
    );

    let outcome = ledger
        .execute("cmd-dec", at("2026-12-26T10:02:00Z"))
        .expect_err("rejected pending decision must not execute");
    assert!(matches!(
        outcome,
        CommandLedgerError::InvalidTransition { .. }
    ));
}

#[test]
fn first_executed_remote_decision_wins_and_blocks_others() {
    let mut ledger = CommandLedger::new();
    let first = decision_command(
        "cmd-dec-1",
        "idem-dec-1",
        "approval-1",
        ApprovalDecision::Approved,
    );
    let second = decision_command(
        "cmd-dec-2",
        "idem-dec-2",
        "approval-1",
        ApprovalDecision::Denied,
    );

    ledger
        .receive(first, at("2026-12-26T10:01:00Z"))
        .expect("first pending");
    let second_receipt = ledger
        .receive(second, at("2026-12-26T10:01:10Z"))
        .expect("second stored as rejected");
    let CommandReceipt::Rejected(record) = second_receipt else {
        panic!("expected rejected, got {second_receipt:?}");
    };
    assert_eq!(
        record.rejection,
        Some(CommandRejection::ApprovalAlreadyResolved)
    );

    let outcome = ledger
        .execute("cmd-dec-1", at("2026-12-26T10:02:00Z"))
        .expect("first executes");
    let CommandOutcome::Executed(record) = outcome else {
        panic!("expected executed, got {outcome:?}");
    };
    assert_eq!(record.state, CommandState::Executed);
    let resolution = ledger
        .approval_resolution("approval-1")
        .expect("remote resolution");
    assert_eq!(resolution.decision, ApprovalDecision::Approved);
    assert_eq!(resolution.source, DecisionSource::Remote);
    assert_eq!(resolution.command_id.as_deref(), Some("cmd-dec-1"));

    let local_err = ledger
        .record_local_decision("approval-1", ApprovalDecision::Denied)
        .expect_err("local decision must not override executed remote decision");
    assert_eq!(
        local_err,
        CommandLedgerError::ApprovalAlreadyResolved {
            approval_id: "approval-1".to_owned(),
            decision: ApprovalDecision::Approved,
            source: DecisionSource::Remote,
        }
    );

    let third = decision_command(
        "cmd-dec-3",
        "idem-dec-3",
        "approval-1",
        ApprovalDecision::Denied,
    );
    let receipt = ledger
        .receive(third, at("2026-12-26T10:03:00Z"))
        .expect("third stored as rejected");
    let CommandReceipt::Rejected(record) = receipt else {
        panic!("expected rejected, got {receipt:?}");
    };
    assert_eq!(
        record.rejection,
        Some(CommandRejection::ApprovalAlreadyResolved)
    );
}

#[test]
fn expired_pending_decision_releases_approval_for_local_decision() {
    let mut ledger = CommandLedger::new();
    let remote = decision_command(
        "cmd-dec",
        "idem-dec",
        "approval-1",
        ApprovalDecision::Approved,
    );
    ledger
        .receive(remote, at("2026-12-26T10:01:00Z"))
        .expect("pending");

    let outcome = ledger
        .execute("cmd-dec", at("2026-12-26T10:05:00Z"))
        .expect("expiry is a normal outcome");
    let CommandOutcome::Expired(record) = outcome else {
        panic!("expected expired, got {outcome:?}");
    };
    assert_eq!(record.state, CommandState::Expired);
    assert!(ledger.approval_resolution("approval-1").is_none());

    let rejected = ledger
        .record_local_decision("approval-1", ApprovalDecision::Denied)
        .expect("approval remains resolvable locally");
    assert!(rejected.is_empty());
    assert_eq!(
        ledger
            .approval_resolution("approval-1")
            .expect("resolution")
            .source,
        DecisionSource::Local
    );
}

#[test]
fn ledger_reports_unknown_commands_and_invalid_approval_ids() {
    let mut ledger = CommandLedger::new();
    assert_eq!(
        ledger
            .execute("missing", at("2026-12-26T10:01:00Z"))
            .expect_err("unknown command"),
        CommandLedgerError::UnknownCommand {
            command_id: "missing".to_owned(),
        }
    );
    assert_eq!(
        ledger
            .reject("missing", CommandRejection::Unauthorized)
            .expect_err("unknown command"),
        CommandLedgerError::UnknownCommand {
            command_id: "missing".to_owned(),
        }
    );
    assert_eq!(
        ledger
            .record_local_decision("", ApprovalDecision::Approved)
            .expect_err("invalid approval id"),
        CommandLedgerError::InvalidApprovalId {
            approval_id: String::new(),
        }
    );

    let invalid = start_command("cmd-1", "idem-1");
    let mut broken = invalid.clone();
    broken.expires_at = broken.issued_at.clone();
    let err = ledger
        .receive(broken, at("2026-12-26T10:01:00Z"))
        .expect_err("invalid command must fail");
    assert_eq!(
        err,
        CommandLedgerError::Invalid(CommandValidationError::DeadlineNotAfterIssuedAt)
    );
    assert!(ledger.get("cmd-1").is_none());
}

#[test]
fn interrupt_requires_and_binds_a_run_id() {
    let mut interrupt = base(
        "cmd-int",
        "idem-int",
        CommandBody::Interrupt(InterruptCommand {
            reason: Some("user_cancelled".to_owned()),
        }),
    );
    assert_eq!(
        interrupt.validate(),
        Err(CommandValidationError::MissingRunIdForInterrupt)
    );

    interrupt.run_id = Some("run-1".to_owned());
    interrupt.validate().expect("interrupt with run_id");

    let mut ledger = CommandLedger::new();
    let receipt = ledger
        .receive(interrupt, at("2026-12-26T10:01:00Z"))
        .expect("valid interrupt accepted");
    let CommandReceipt::Received(record) = receipt else {
        panic!("expected received, got {receipt:?}");
    };
    assert_eq!(record.command.run_id.as_deref(), Some("run-1"));
    assert_eq!(record.command.body.command_type(), "interrupt");
}
