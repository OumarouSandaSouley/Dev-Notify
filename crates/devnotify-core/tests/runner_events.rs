use std::io::{self, Write};

use devnotify_core::{
    run_command_with_events, CommandSpec, EventBody, EventBuffer, OutputChannel, OutputSink,
    OutputStream, RunEventContext, RunEventOptions,
};

struct Discard;
impl OutputSink for Discard {
    fn write_chunk(&self, _: OutputStream, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn child_helper() {
    let Ok(mode) = std::env::var("DEVNOTIFY_EVENT_TEST_MODE") else {
        return;
    };
    io::stdout().write_all("bonjour 🦀".as_bytes()).unwrap();
    io::stderr().write_all(&[0xff, 0x00, 0xfe]).unwrap();
    if mode == "fail" {
        std::process::exit(42);
    }
}

fn child(mode: &str) -> CommandSpec {
    CommandSpec::new(std::env::current_exe().unwrap().to_string_lossy())
        .args(["--exact", "child_helper", "--nocapture"])
        .env("DEVNOTIFY_EVENT_TEST_MODE", mode)
}

#[test]
fn default_metadata_excludes_output_and_command() {
    let buffer = EventBuffer::new(20);
    let result =
        run_command_with_events(&child("ok"), &Discard, RunEventOptions::default(), &buffer)
            .unwrap();
    assert_eq!(result.exit_code, 0);
    let events = buffer.drain();
    assert_eq!(events.len(), 2);
    assert!(
        matches!(&events[0].body, EventBody::RunStarted(p) if p.command.is_none() && p.cwd.is_none())
    );
    assert!(matches!(&events[1].body, EventBody::RunCompleted(_)));
    for (i, event) in events.iter().enumerate() {
        event.validate().unwrap();
        assert_eq!(event.sequence, i as u64 + 1);
    }
}

#[test]
fn opt_in_captures_both_streams_and_failure_in_order() {
    let buffer = EventBuffer::new(100);
    let context = RunEventContext::new("device", "session", "run1");
    let options = RunEventOptions {
        context: context.clone(),
        include_output: true,
        ..RunEventOptions::default()
    };
    let result = run_command_with_events(&child("fail"), &Discard, options, &buffer).unwrap();
    assert_eq!(result.exit_code, 42);
    let events = buffer.drain();
    assert!(matches!(
        events.first().unwrap().body,
        EventBody::RunStarted(_)
    ));
    assert!(
        matches!(&events.last().unwrap().body, EventBody::RunFailed(p) if p.exit_code == Some(42) && p.failure_excerpt.is_none())
    );
    assert!(events.iter().any(|e| matches!(&e.body, EventBody::RunOutput(p) if p.channel == OutputChannel::Stdout && p.data.contains("bonjour"))));
    assert!(events.iter().any(|e| matches!(&e.body, EventBody::RunOutput(p) if p.channel == OutputChannel::Stderr && p.data.contains("[REDACTED]"))));
    for (i, event) in events.iter().enumerate() {
        event.validate().unwrap();
        assert_eq!(event.sequence, i as u64 + 1);
    }
    let next = events.len() as u64 + 1;
    run_command_with_events(
        &child("ok"),
        &Discard,
        RunEventOptions {
            context: context.next_run("run2"),
            include_output: false,
            ..RunEventOptions::default()
        },
        &buffer,
    )
    .unwrap();
    let events = buffer.drain();
    assert_eq!(events[0].sequence, next);
    assert_eq!(events[0].run_id, "run2");
}

#[test]
fn spawn_failure_and_bounded_buffer_do_not_change_result() {
    let buffer = EventBuffer::new(1);
    let result = run_command_with_events(
        &CommandSpec::new("devnotify_nonexistent_binary_12345"),
        &Discard,
        RunEventOptions::default(),
        &buffer,
    );
    assert!(result.is_err());
    assert!(matches!(buffer.drain()[0].body, EventBody::RunFailed(_)));
    let result =
        run_command_with_events(&child("ok"), &Discard, RunEventOptions::default(), &buffer)
            .unwrap();
    assert_eq!(result.exit_code, 0);
    assert_eq!(buffer.dropped(), 1);
    assert!(matches!(buffer.drain()[0].body, EventBody::RunCompleted(_)));
}

#[test]
fn disabled_sync_and_output_budget_are_enforced() {
    use devnotify_core::privacy::OutputPolicy;

    let buffer = EventBuffer::new(100);
    let options = RunEventOptions {
        include_output: true,
        privacy: OutputPolicy {
            cloud_sync_enabled: false,
            ..OutputPolicy::default()
        },
        ..RunEventOptions::default()
    };
    let result = run_command_with_events(&child("ok"), &Discard, options, &buffer).unwrap();
    assert_eq!(result.exit_code, 0);
    assert!(buffer.drain().is_empty());

    let options = RunEventOptions {
        include_output: true,
        privacy: OutputPolicy {
            max_output_bytes: 5,
            ..OutputPolicy::default()
        },
        ..RunEventOptions::default()
    };
    run_command_with_events(&child("ok"), &Discard, options, &buffer).unwrap();
    let bytes: usize = buffer
        .drain()
        .iter()
        .filter_map(|e| match &e.body {
            EventBody::RunOutput(p) => Some(p.data.len()),
            _ => None,
        })
        .sum();
    assert!(bytes <= 5);
}
