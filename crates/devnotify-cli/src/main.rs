//! Entrypoint for the `devnotify` CLI binary.

mod init;

use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;
use std::time::{Duration, SystemTime};

use devnotify_core::{
    deliver_native_alert_with_policy, run_command, CommandSpec, CompletionEvent, ExecutionStatus,
    HistoryStore, NewExecution, NotifyConfig, OutputSink, StdStreamSink, CORE_VERSION,
};

const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_HISTORY_LIMIT: usize = 20;

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Help,
    Version,
    InitHelp,
    MissingCommand,
    InvalidFlag(String),
    History {
        limit: usize,
    },
    Init(init::InitOptions),
    Run {
        config: NotifyConfig,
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
    let mut idx = 0;

    while idx < args.len() {
        let arg = args[idx].as_str();
        match arg {
            "-h" | "--help" => return CliAction::Help,
            "-V" | "--version" => return CliAction::Version,
            "--sound" => config.sound = true,
            "--no-sound" => config.sound = false,
            "--desktop" => config.desktop = true,
            "--no-desktop" => config.desktop = false,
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
                    CliAction::Run { config, cmd: rest }
                };
            }
            "history" if idx == 0 => {
                return parse_history_args(&args[1..]);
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
                    cmd: args[idx..].to_vec(),
                };
            }
        }
        idx += 1;
    }

    CliAction::MissingCommand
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
         Usage:\n  devnotify [options] [--] <command...>\n  devnotify history [--limit <n>]\n  devnotify init [<shell>] [options]\n\n\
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
        CliAction::MissingCommand => {
            let _ = writeln!(err, "{}", format_help());
            ExitCode::from(2)
        }
        CliAction::InvalidFlag(msg) => {
            let _ = writeln!(err, "devnotify: {msg}");
            ExitCode::from(2)
        }
        CliAction::History { limit } => run_history(limit, out, err),
        CliAction::Init(options) => init::run(options, io::stdin().is_terminal(), out, err),
        CliAction::Run { config, cmd } => {
            let command_label = cmd.join(" ");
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
                if let Err(error) = store.record_execution(&entry) {
                    let _ = writeln!(err, "devnotify: warning: failed to save history: {error}");
                }
            }

            let event = CompletionEvent::from_run_result(command_label, &result);
            let (_decision, report) = deliver_native_alert_with_policy(&event, &config);
            for warning in report.warnings() {
                let _ = writeln!(err, "devnotify: warning: {warning}");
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
        assert_eq!(
            parse_args(["--".to_owned(), "-V".to_owned()]),
            CliAction::Run {
                config: NotifyConfig::default(),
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
