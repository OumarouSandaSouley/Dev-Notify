//! Entrypoint for the `devnotify` CLI binary.

use std::io::{self, Write};
use std::process::ExitCode;

use devnotify_core::{
    run_command, CommandSpec, NotifyConfig, OutputSink, StdStreamSink, CORE_VERSION,
};

const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Parsed top-level action for the CLI.
#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Help,
    Version,
    MissingCommand,
    Run(Vec<String>),
}

fn parse_args<I>(args: I) -> CliAction
where
    I: IntoIterator<Item = String>,
{
    let args: Vec<String> = args.into_iter().collect();
    match args.first().map(String::as_str) {
        None => CliAction::MissingCommand,
        Some("-h" | "--help") => CliAction::Help,
        Some("-V" | "--version") => CliAction::Version,
        Some("--") => {
            if args.len() <= 1 {
                CliAction::MissingCommand
            } else {
                CliAction::Run(args[1..].to_vec())
            }
        }
        Some(_) => CliAction::Run(args),
    }
}

fn format_help() -> String {
    let defaults = NotifyConfig::default();
    format!(
        "devnotify {CLI_VERSION} (core {CORE_VERSION})\n\
         Get notified when long-running commands finish.\n\n\
         Usage:\n  devnotify [options] [--] <command...>\n\n\
         Options:\n  -h, --help       Show help\n  -V, --version    Show version\n\n\
         Defaults: desktop={}, sound={}, min_duration={}s",
        defaults.desktop,
        defaults.sound,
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

fn run<I, WOut, WErr>(args: I, out: &mut WOut, err: &mut WErr, sink: &dyn OutputSink) -> ExitCode
where
    I: IntoIterator<Item = String>,
    WOut: Write,
    WErr: Write,
{
    match parse_args(args) {
        CliAction::Help => write_stdout_line(out, &format_help()),
        CliAction::Version => write_stdout_line(out, &format_version()),
        CliAction::MissingCommand => {
            let _ = writeln!(err, "{}", format_help());
            ExitCode::from(2)
        }
        CliAction::Run(cmd) => {
            let spec = match CommandSpec::from_argv(cmd) {
                Ok(spec) => spec,
                Err(error) => {
                    let _ = writeln!(err, "devnotify: {error}");
                    return ExitCode::from(2);
                }
            };

            match run_command(&spec, sink) {
                Ok(result) => to_exit_code(result.exit_code),
                Err(error) => {
                    let _ = writeln!(err, "devnotify: {error}");
                    ExitCode::FAILURE
                }
            }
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
    fn parses_help_version_and_double_dash_commands() {
        assert_eq!(parse_args(["--help".to_owned()]), CliAction::Help);
        assert_eq!(parse_args(["-h".to_owned()]), CliAction::Help);
        assert_eq!(parse_args(["--version".to_owned()]), CliAction::Version);
        assert_eq!(parse_args(["-V".to_owned()]), CliAction::Version);
        assert_eq!(parse_args(Vec::<String>::new()), CliAction::MissingCommand);
        assert_eq!(parse_args(["--".to_owned()]), CliAction::MissingCommand);
        assert_eq!(
            parse_args(["--".to_owned(), "-V".to_owned()]),
            CliAction::Run(vec!["-V".to_owned()])
        );
        assert_eq!(
            parse_args(["cargo".to_owned(), "test".to_owned()]),
            CliAction::Run(vec!["cargo".to_owned(), "test".to_owned()])
        );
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
