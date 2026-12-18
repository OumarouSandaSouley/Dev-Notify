//! Entrypoint for the `devnotify` CLI binary.

mod inbox;
mod telegram_setup;

use devnotify_cli::init;

use std::io::{self, IsTerminal, Read, Write};
use std::process::ExitCode;
use std::time::{Duration, SystemTime};

use devnotify_core::{
    deliver_native_alert_with_policy, run_command, system_time_to_unix_ms, CommandSpec,
    CompletionEvent, ExecutionStatus, HistoryStore, NewExecution, NewTaskEvent, NotifyConfig,
    OutputSink, StdStreamSink, CORE_VERSION,
};
use serde::Deserialize;

const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_HISTORY_LIMIT: usize = 20;
const MAX_EVENT_INPUT_BYTES: u64 = 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Help,
    Version,
    InitHelp,
    EmitHelp,
    UiHelp,
    RetryHelp,
    TelegramTest,
    TelegramHelp,
    SetupTelegram,
    SetupHelp,
    MissingCommand,
    InvalidFlag(String),
    History {
        limit: usize,
    },
    Init(init::InitOptions),
    Emit,
    Ui,
    Retry,
    Run {
        config: NotifyConfig,
        explicit_desktop: bool,
        explicit_sound: bool,
        telegram: bool,
        cmd: Vec<String>,
    },
}

fn parse_args<I>(args: I) -> CliAction
where
    I: IntoIterator<Item = String>,
{
    let args: Vec<String> = args.into_iter().collect();
    if args.is_empty() {
        return CliAction::MissingCommand;
    }

    let mut config = NotifyConfig::default();
    let mut explicit_desktop = false;
    let mut explicit_sound = false;
    let mut telegram = false;
    let mut idx = 0;

    while idx < args.len() {
        let arg = args[idx].as_str();
        match arg {
            "-h" | "--help" => return CliAction::Help,
            "-V" | "--version" => return CliAction::Version,
            "--sound" => {
                config.sound = true;
                explicit_sound = true;
            }
            "--telegram" => telegram = true,
            "--no-sound" => {
                config.sound = false;
                explicit_sound = true;
            }
            "--desktop" => {
                config.desktop = true;
                explicit_desktop = true;
            }
            "--no-desktop" => {
                config.desktop = false;
                explicit_desktop = true;
            }
            "--suppress-quick-success" => config.suppress_quick_success = true,
            "--no-suppress-quick-success" => config.suppress_quick_success = false,
            "--suppress-when-focused" => config.suppress_when_focused = true,
            "--no-suppress-when-focused" => config.suppress_when_focused = false,
            "--min-duration" => {
                let Some(val) = args.get(idx + 1) else {
                    return CliAction::InvalidFlag("--min-duration requires a value".to_owned());
                };
                let Ok(secs) = val.parse::<u64>() else {
                    return CliAction::InvalidFlag(format!(
                        "invalid --min-duration value: '{val}'"
                    ));
                };
                config.min_duration = Duration::from_secs(secs);
                idx += 1;
            }
            "--" => {
                let rest = args[idx + 1..].to_vec();
                return if rest.is_empty() {
                    CliAction::MissingCommand
                } else {
                    CliAction::Run {
                        config,
                        explicit_desktop,
                        explicit_sound,
                        telegram,
                        cmd: rest,
                    }
                };
            }
            "history" if idx == 0 => {
                return parse_history_args(&args[1..]);
            }
            "emit" if idx == 0 => {
                return parse_emit_args(&args[1..]);
            }
            "ui" if idx == 0 => {
                return parse_ui_args(&args[1..]);
            }
            "retry" if idx == 0 => {
                return parse_retry_args(&args[1..]);
            }
            "telegram-test" if idx == 0 => {
                return match &args[1..] {
                    [] => CliAction::TelegramTest,
                    [arg] if arg == "--help" || arg == "-h" => CliAction::TelegramHelp,
                    _ => CliAction::InvalidFlag("telegram-test accepts no arguments".to_owned()),
                };
            }
            "setup" if idx == 0 => {
                return match &args[1..] {
                    [arg] if arg == "telegram" => CliAction::SetupTelegram,
                    [] => CliAction::SetupHelp,
                    [arg] if arg == "--help" || arg == "-h" => CliAction::SetupHelp,
                    [name, flag] if name == "telegram" && (flag == "--help" || flag == "-h") => {
                        CliAction::SetupHelp
                    }
                    _ => CliAction::InvalidFlag("usage: devnotify setup telegram".to_owned()),
                };
            }
            "init" if idx == 0 => {
                return parse_init_args(&args[1..]);
            }
            other if other.starts_with('-') => {
                return CliAction::InvalidFlag(format!("unknown option: '{other}'"));
            }
            _ => {
                return CliAction::Run {
                    config,
                    explicit_desktop,
                    explicit_sound,
                    telegram,
                    cmd: args[idx..].to_vec(),
                };
            }
        }
        idx += 1;
    }

    CliAction::MissingCommand
}

fn parse_emit_args(args: &[String]) -> CliAction {
    match args {
        [] => CliAction::Emit,
        [arg] if arg == "-h" || arg == "--help" => CliAction::EmitHelp,
        _ => CliAction::InvalidFlag(
            "emit accepts no arguments; pass one JSON event on stdin".to_owned(),
        ),
    }
}

fn parse_ui_args(args: &[String]) -> CliAction {
    match args {
        [] => CliAction::Ui,
        [arg] if arg == "-h" || arg == "--help" => CliAction::UiHelp,
        _ => CliAction::InvalidFlag("ui accepts no arguments".to_owned()),
    }
}

fn parse_retry_args(args: &[String]) -> CliAction {
    match args {
        [] => CliAction::Retry,
        [arg] if arg == "-h" || arg == "--help" => CliAction::RetryHelp,
        _ => CliAction::InvalidFlag("retry accepts no arguments".to_owned()),
    }
}

fn parse_history_args(args: &[String]) -> CliAction {
    let mut limit = DEFAULT_HISTORY_LIMIT;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return CliAction::Help,
            "--limit" => {
                let Some(val) = args.get(idx + 1) else {
                    return CliAction::InvalidFlag("--limit requires a value".to_owned());
                };
                let Ok(parsed) = val.parse::<usize>() else {
                    return CliAction::InvalidFlag(format!("invalid --limit value: '{val}'"));
                };
                limit = parsed;
                idx += 1;
            }
            other => {
                return CliAction::InvalidFlag(format!("unknown history option: '{other}'"));
            }
        }
        idx += 1;
    }
    CliAction::History { limit }
}

fn parse_init_args(args: &[String]) -> CliAction {
    match init::parse_args(args) {
        Ok(init::InitRequest::Help) => CliAction::InitHelp,
        Ok(init::InitRequest::Run(options)) => CliAction::Init(options),
        Err(message) => CliAction::InvalidFlag(message),
    }
}

fn format_help() -> String {
    let defaults = NotifyConfig::default();
    format!(
        "devnotify {CLI_VERSION} (core {CORE_VERSION})\n\
         Get notified when long-running commands finish.\n\n\
         Usage:\n  devnotify [options] [--] <command...>\n  devnotify history [--limit <n>]\n  devnotify emit < event.json\n  devnotify init [<shell>] [options]\n\n\
         Task inbox:\n  devnotify ui\n\n\
         Retry:\n  devnotify retry\n\n\
         Options:\n  \
           --sound / --no-sound                             Enable or disable audio chime\n  \
           --desktop / --no-desktop                         Enable or disable desktop toast\n  \
           --min-duration <secs>                            Quick-success threshold (default: {}s)\n  \
           --suppress-quick-success / --no-suppress-...     Suppress successes under min-duration\n  \
           --suppress-when-focused / --no-suppress-...      Suppress alerts when terminal is focused\n  \
           -h, --help                                       Show help\n  \
           -V, --version                                    Show version\n\n\
         Run 'devnotify init --help' for shell wrapper options.",
        defaults.min_duration.as_secs(),
    )
}

fn format_emit_help() -> &'static str {
    concat!(
        "Usage: devnotify emit < event.json\n\n",
        "Accept one JSON task event on stdin and save it locally.\n\n",
        "Required fields:\n",
        "  type       task.started, task.completed, or task.failed\n",
        "  task_id    Stable identifier supplied by the caller\n",
        "  title      Human-readable task title\n",
        "  source     Tool or script name\n\n",
        "Optional fields:\n",
        "  cwd          Working directory (defaults to the current directory)\n",
        "  timestamp_ms Event time in Unix epoch milliseconds (defaults to now)\n",
        "  details      Additional context, such as a failure explanation\n\n",
        "Example:\n",
        "  printf '%s' '{\"type\":\"task.completed\",\"task_id\":\"abc123\",",
        "\"title\":\"Tests\",\"source\":\"claude-code\"}' | devnotify emit"
    )
}

fn format_ui_help() -> &'static str {
    "Usage: devnotify ui\n\nOpen a keyboard-navigable inbox of recent running, failed, and completed tasks.\nUse the arrow keys to move, Enter to view details, or Esc to quit."
}

fn format_retry_help() -> &'static str {
    "Usage: devnotify retry\n\nRe-run the latest failed command in its saved working directory. If no failed command exists, devnotify explains that there is nothing to retry."
}

fn format_version() -> String {
    format!("devnotify {CLI_VERSION} (core {CORE_VERSION})")
}

fn write_stdout_line<W: Write>(out: &mut W, text: &str) -> ExitCode {
    if writeln!(out, "{text}").is_err() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn to_exit_code(code: i32) -> ExitCode {
    if code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(u8::try_from(code).unwrap_or(1))
    }
}

fn format_duration_ms(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else {
        format!("{:.1}s", ms as f64 / 1000.0)
    }
}

fn run_telegram_test<WOut: Write, WErr: Write>(out: &mut WOut, err: &mut WErr) -> ExitCode {
    use devnotify_core::{AlertPayload, NotifierPlugin, TelegramNotifier};

    let (token, chat_id) = match telegram_setup::credentials() {
        Ok(credentials) => credentials,
        Err(error) => {
            let _ = writeln!(err, "devnotify: {error}");
            return ExitCode::FAILURE;
        }
    };
    let notifier = match TelegramNotifier::new(token, chat_id) {
        Ok(notifier) => notifier,
        Err(error) => {
            let _ = writeln!(err, "devnotify: {error}");
            return ExitCode::FAILURE;
        }
    };
    let alert = AlertPayload {
        command: "Telegram test".to_owned(),
        exit_code: 0,
        status: ExecutionStatus::Succeeded,
        duration: Duration::ZERO,
        failure_excerpt: None,
    };
    match notifier.deliver(&alert) {
        Ok(()) => write_stdout_line(out, "Telegram test message sent."),
        Err(error) => {
            let _ = writeln!(err, "devnotify: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_history<WOut: Write, WErr: Write>(limit: usize, out: &mut WOut, err: &mut WErr) -> ExitCode {
    let store = match HistoryStore::open_default() {
        Ok(store) => store,
        Err(error) => {
            let _ = writeln!(err, "devnotify: failed to open history store: {error}");
            return ExitCode::FAILURE;
        }
    };

    let records = match store.list_recent(limit) {
        Ok(records) => records,
        Err(error) => {
            let _ = writeln!(err, "devnotify: failed to read history: {error}");
            return ExitCode::FAILURE;
        }
    };

    if records.is_empty() {
        return write_stdout_line(out, "No saved executions yet.");
    }

    for rec in records {
        let badge = match rec.status {
            ExecutionStatus::Succeeded => "OK  ",
            ExecutionStatus::Failed => "FAIL",
        };
        let dur = format_duration_ms(rec.duration_ms);
        if writeln!(
            out,
            "[{badge}] {:>7}  exit={:<3}  {}",
            dur, rec.exit_code, rec.command
        )
        .is_err()
        {
            return ExitCode::FAILURE;
        }
    }

    ExitCode::SUCCESS
}

fn run_retry<WErr: Write>(err: &mut WErr, sink: &dyn OutputSink) -> ExitCode {
    let store = match HistoryStore::open_default() {
        Ok(store) => store,
        Err(error) => {
            let _ = writeln!(err, "devnotify: failed to open history store: {error}");
            return ExitCode::FAILURE;
        }
    };
    let Some((failed, saved_argv)) = (match store.last_failed_with_args() {
        Ok(result) => result,
        Err(error) => {
            let _ = writeln!(
                err,
                "devnotify: failed to find last failed command: {error}"
            );
            return ExitCode::FAILURE;
        }
    }) else {
        let _ = writeln!(err, "devnotify: no failed command to retry");
        return ExitCode::FAILURE;
    };

    let command_argv = match saved_argv {
        Some(argv) => argv,
        None => {
            let _ = writeln!(
                err,
                "devnotify: warning: this older history entry did not save argument boundaries; retrying by splitting its command on whitespace"
            );
            failed
                .command
                .split_whitespace()
                .map(str::to_owned)
                .collect()
        }
    };
    let spec = match CommandSpec::from_argv(command_argv.clone()) {
        Ok(spec) => spec.cwd(failed.cwd.clone()),
        Err(error) => {
            let _ = writeln!(err, "devnotify: cannot retry saved command: {error}");
            return ExitCode::FAILURE;
        }
    };

    let started_at = SystemTime::now();
    let result = match run_command(&spec, sink) {
        Ok(result) => result,
        Err(error) => {
            let _ = writeln!(err, "devnotify: retry failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let finished_at = SystemTime::now();
    let entry = NewExecution::from_run_result(
        &failed.command,
        &failed.cwd,
        &result,
        started_at,
        finished_at,
    );
    if let Err(error) = store.record_execution_with_args(&entry, Some(&command_argv)) {
        let _ = writeln!(
            err,
            "devnotify: warning: failed to save retry history: {error}"
        );
    }

    let event = CompletionEvent::from_run_result(failed.command, &result);
    let (_decision, report) = deliver_native_alert_with_policy(&event, &NotifyConfig::default());
    for warning in report.warnings() {
        let _ = writeln!(err, "devnotify: warning: {warning}");
    }
    to_exit_code(result.exit_code)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EmitPayload {
    #[serde(rename = "type")]
    event_type: String,
    task_id: String,
    title: String,
    source: String,
    cwd: Option<String>,
    timestamp_ms: Option<i64>,
    details: Option<String>,
}

fn non_empty_field(name: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("field '{name}' must not be empty"));
    }
    if value.len() > 4096 {
        return Err(format!("field '{name}' exceeds the 4096-byte limit"));
    }
    Ok(())
}

fn run_emit<R: Read, WErr: Write>(input: &mut R, err: &mut WErr) -> ExitCode {
    let mut bytes = Vec::new();
    if let Err(error) = input
        .take(MAX_EVENT_INPUT_BYTES + 1)
        .read_to_end(&mut bytes)
    {
        let _ = writeln!(
            err,
            "devnotify: failed to read task event from stdin: {error}"
        );
        return ExitCode::FAILURE;
    }
    if bytes.len() as u64 > MAX_EVENT_INPUT_BYTES {
        let _ = writeln!(
            err,
            "devnotify: invalid task event: input exceeds the 1 MiB limit"
        );
        return ExitCode::from(2);
    }

    let payload: EmitPayload = match serde_json::from_slice(&bytes) {
        Ok(payload) => payload,
        Err(error) => {
            let _ = writeln!(err, "devnotify: invalid task event JSON: {error}");
            return ExitCode::from(2);
        }
    };
    if !matches!(
        payload.event_type.as_str(),
        "task.started" | "task.completed" | "task.failed"
    ) {
        let _ = writeln!(err, "devnotify: invalid task event type '{}'; expected task.started, task.completed, or task.failed", payload.event_type);
        return ExitCode::from(2);
    }
    for (name, value) in [
        ("task_id", payload.task_id.as_str()),
        ("title", payload.title.as_str()),
        ("source", payload.source.as_str()),
    ] {
        if let Err(message) = non_empty_field(name, value) {
            let _ = writeln!(err, "devnotify: invalid task event: {message}");
            return ExitCode::from(2);
        }
    }
    if let Some(cwd) = &payload.cwd {
        if let Err(message) = non_empty_field("cwd", cwd) {
            let _ = writeln!(err, "devnotify: invalid task event: {message}");
            return ExitCode::from(2);
        }
    }
    if let Some(details) = &payload.details {
        if details.len() > 64 * 1024 {
            let _ = writeln!(
                err,
                "devnotify: invalid task event: field 'details' exceeds the 65536-byte limit"
            );
            return ExitCode::from(2);
        }
    }

    let cwd = match payload.cwd {
        Some(cwd) => cwd,
        None => match std::env::current_dir() {
            Ok(cwd) => cwd.to_string_lossy().into_owned(),
            Err(error) => {
                let _ = writeln!(
                    err,
                    "devnotify: failed to determine current directory: {error}"
                );
                return ExitCode::FAILURE;
            }
        },
    };
    let received_at_ms = system_time_to_unix_ms(SystemTime::now());
    let event = NewTaskEvent {
        event_type: payload.event_type,
        task_id: payload.task_id,
        title: payload.title,
        source: payload.source,
        cwd,
        details: payload.details,
        occurred_at_ms: payload.timestamp_ms.unwrap_or(received_at_ms),
        received_at_ms,
    };
    let store = match HistoryStore::open_default() {
        Ok(store) => store,
        Err(error) => {
            let _ = writeln!(err, "devnotify: failed to open event store: {error}");
            return ExitCode::FAILURE;
        }
    };
    match store.record_task_event(&event) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(err, "devnotify: failed to save task event: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run<I, WOut, WErr>(args: I, out: &mut WOut, err: &mut WErr, sink: &dyn OutputSink) -> ExitCode
where
    I: IntoIterator<Item = String>,
    WOut: Write,
    WErr: Write,
{
    match parse_args(args) {
        CliAction::Help => write_stdout_line(out, &format_help()),
        CliAction::Version => write_stdout_line(out, &format_version()),
        CliAction::InitHelp => write_stdout_line(out, &init::format_help()),
        CliAction::EmitHelp => write_stdout_line(out, format_emit_help()),
        CliAction::UiHelp => write_stdout_line(out, format_ui_help()),
        CliAction::RetryHelp => write_stdout_line(out, format_retry_help()),
        CliAction::TelegramHelp => write_stdout_line(out, "Usage: devnotify telegram-test\nSet DEVNOTIFY_TELEGRAM_BOT_TOKEN and DEVNOTIFY_TELEGRAM_CHAT_ID to send a test message."),
        CliAction::TelegramTest => run_telegram_test(out, err),
        CliAction::SetupHelp => write_stdout_line(out, "Usage: devnotify setup telegram\nConfigure Telegram and select shells for automatic notifications."),
        CliAction::SetupTelegram => telegram_setup::run(io::stdin().is_terminal(), out, err),
        CliAction::MissingCommand => {
            let _ = writeln!(err, "{}", format_help());
            ExitCode::from(2)
        }
        CliAction::InvalidFlag(msg) => {
            let _ = writeln!(err, "devnotify: {msg}");
            ExitCode::from(2)
        }
        CliAction::History { limit } => run_history(limit, out, err),
        CliAction::Emit => run_emit(&mut io::stdin(), err),
        CliAction::Ui => inbox::run(err),
        CliAction::Retry => run_retry(err, sink),
        CliAction::Init(options) => init::run(options, io::stdin().is_terminal(), out, err),
        CliAction::Run {
            mut config,
            explicit_desktop,
            explicit_sound,
            telegram,
            cmd,
        } => {
            if let Ok(enabled) = init::notifications_enabled() {
                config = init::apply_saved_switch(
                    config,
                    enabled,
                    explicit_desktop,
                    explicit_sound,
                );
            }
            let command_label = cmd.join(" ");
            let command_argv = cmd.clone();
            let spec = match CommandSpec::from_argv(cmd) {
                Ok(spec) => spec,
                Err(error) => {
                    let _ = writeln!(err, "devnotify: {error}");
                    return ExitCode::from(2);
                }
            };

            let started_at = SystemTime::now();
            let result = match run_command(&spec, sink) {
                Ok(result) => result,
                Err(error) => {
                    let _ = writeln!(err, "devnotify: {error}");
                    return ExitCode::FAILURE;
                }
            };
            let finished_at = SystemTime::now();

            let cwd = std::env::current_dir().unwrap_or_default();
            if let Ok(store) = HistoryStore::open_default() {
                let entry = NewExecution::from_run_result(
                    &command_label,
                    &cwd,
                    &result,
                    started_at,
                    finished_at,
                );
                if let Err(error) = store.record_execution_with_args(&entry, Some(&command_argv)) {
                    let _ = writeln!(err, "devnotify: warning: failed to save history: {error}");
                }
            }

            let event = CompletionEvent::from_run_result(command_label, &result);
            let (_decision, report) = deliver_native_alert_with_policy(&event, &config);
            for warning in report.warnings() {
                let _ = writeln!(err, "devnotify: warning: {warning}");
            }
            if telegram {
                use devnotify_core::{AlertPayload, NotifierPlugin, TelegramNotifier};
                let delivery = telegram_setup::credentials()
                    .and_then(|(token, chat_id)| TelegramNotifier::new(token, chat_id))
                    .and_then(|notifier| notifier.deliver(&AlertPayload::from(&event)));
                if let Err(error) = delivery {
                    let _ = writeln!(err, "devnotify: warning: {error}");
                }
            }

            to_exit_code(result.exit_code)
        }
    }
}

fn main() -> ExitCode {
    let mut stdout = io::stdout();
    let mut stderr = io::stderr();
    run(
        std::env::args().skip(1),
        &mut stdout,
        &mut stderr,
        &StdStreamSink,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_help_version_history_and_flags() {
        assert!(matches!(
            parse_args(["--telegram", "--", "cargo", "test"].map(str::to_owned)),
            CliAction::Run { telegram: true, cmd, .. } if cmd == ["cargo", "test"]
        ));
        assert_eq!(parse_args(["--help".to_owned()]), CliAction::Help);
        assert_eq!(parse_args(["-h".to_owned()]), CliAction::Help);
        assert_eq!(parse_args(["--version".to_owned()]), CliAction::Version);
        assert_eq!(parse_args(["-V".to_owned()]), CliAction::Version);
        assert_eq!(parse_args(Vec::<String>::new()), CliAction::MissingCommand);
        assert_eq!(parse_args(["--".to_owned()]), CliAction::MissingCommand);
        assert_eq!(
            parse_args(["history".to_owned()]),
            CliAction::History {
                limit: DEFAULT_HISTORY_LIMIT
            }
        );
        assert_eq!(
            parse_args(["history".to_owned(), "--limit".to_owned(), "5".to_owned()]),
            CliAction::History { limit: 5 }
        );
        assert_eq!(parse_args(["ui".to_owned()]), CliAction::Ui);
        assert_eq!(
            parse_args(["ui".to_owned(), "--help".to_owned()]),
            CliAction::UiHelp
        );
        assert!(matches!(
            parse_args(["ui".to_owned(), "--filter".to_owned()]),
            CliAction::InvalidFlag(_)
        ));
        assert_eq!(
            parse_args(["--".to_owned(), "-V".to_owned()]),
            CliAction::Run {
                config: NotifyConfig::default(),
                explicit_desktop: false,
                explicit_sound: false,
                telegram: false,
                cmd: vec!["-V".to_owned()],
            }
        );
        assert_eq!(
            parse_args([
                "--no-sound".to_owned(),
                "--suppress-quick-success".to_owned(),
                "--min-duration".to_owned(),
                "10".to_owned(),
                "cargo".to_owned(),
                "test".to_owned(),
            ]),
            CliAction::Run {
                config: NotifyConfig {
                    sound: false,
                    suppress_quick_success: true,
                    min_duration: Duration::from_secs(10),
                    ..NotifyConfig::default()
                },
                explicit_desktop: false,
                explicit_sound: true,
                telegram: false,
                cmd: vec!["cargo".to_owned(), "test".to_owned()],
            }
        );
    }

    #[test]
    fn parses_init_requests_and_rejects_unknown_shells() {
        assert_eq!(
            parse_args(["init".to_owned(), "--help".to_owned()]),
            CliAction::InitHelp
        );
        assert_eq!(
            parse_args(["init".to_owned(), "bash".to_owned()]),
            CliAction::Init(init::InitOptions {
                shell: Some(init::Shell::Bash),
                ..init::InitOptions::default()
            })
        );
        assert!(matches!(
            parse_args(["init".to_owned(), "fish".to_owned()]),
            CliAction::InvalidFlag(_)
        ));
        assert!(matches!(
            parse_args(["init".to_owned(), "--bogus".to_owned()]),
            CliAction::InvalidFlag(_)
        ));
    }

    #[test]
    fn help_and_version_output_include_core_version() {
        let mut out = Vec::new();
        let mut err = Vec::new();

        let code = run(["--version".to_owned()], &mut out, &mut err, &StdStreamSink);
        assert_eq!(code, ExitCode::SUCCESS);
        let text = String::from_utf8(out).expect("utf8 output");
        assert!(text.contains(CORE_VERSION));
        assert!(err.is_empty());

        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run(["--help".to_owned()], &mut out, &mut err, &StdStreamSink);
        assert_eq!(code, ExitCode::SUCCESS);
        let help = String::from_utf8(out).expect("utf8 output");
        assert!(help.contains("Usage:"));
        assert!(help.contains("history"));
        assert!(help.contains("ui"));
        assert!(help.contains("init"));
        assert!(help.contains(CORE_VERSION));
        assert!(err.is_empty());
    }

    #[test]
    fn help_and_version_return_failure_when_stdout_fails() {
        struct FailingWriter;
        impl Write for FailingWriter {
            fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "broken pipe"))
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let mut out = FailingWriter;
        let mut err = Vec::new();
        assert_eq!(
            run(["--help".to_owned()], &mut out, &mut err, &StdStreamSink),
            ExitCode::FAILURE
        );
        assert_eq!(
            run(["--version".to_owned()], &mut out, &mut err, &StdStreamSink),
            ExitCode::FAILURE
        );
        assert!(err.is_empty());
    }

    #[test]
    fn to_exit_code_never_maps_nonzero_to_zero() {
        assert_eq!(to_exit_code(0), ExitCode::SUCCESS);
        assert_eq!(to_exit_code(1), ExitCode::from(1));
        assert_eq!(to_exit_code(42), ExitCode::from(42));
        assert_eq!(to_exit_code(-1), ExitCode::from(1));
        assert_eq!(to_exit_code(256), ExitCode::from(1));
    }
}
