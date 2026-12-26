//! Real-time child process execution with concurrent stream forwarding and
//! monotonic elapsed timing.

use std::fmt;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::excerpt::FailureExcerptBuffer;
use crate::runner_events::{local_event_buffer, EventBuffer, RunEventEmitter, RunEventOptions};
use crate::ExecutionStatus;

const STREAM_BUFFER_SIZE: usize = 8192;

/// Output stream identifier for chunks emitted by a child process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputStream {
    /// Child process standard output.
    Stdout,
    /// Child process standard error.
    Stderr,
}

impl fmt::Display for OutputStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stdout => f.write_str("stdout"),
            Self::Stderr => f.write_str("stderr"),
        }
    }
}

/// Destination for real-time output chunks produced by a running command.
pub trait OutputSink: Send + Sync {
    /// Handles a chunk of bytes from the given child output stream.
    fn write_chunk(&self, stream: OutputStream, bytes: &[u8]) -> io::Result<()>;
}

/// Default [`OutputSink`] that forwards chunks immediately to the parent's
/// `stdout` and `stderr` and flushes each chunk.
#[derive(Debug, Default, Clone, Copy)]
pub struct StdStreamSink;

impl OutputSink for StdStreamSink {
    fn write_chunk(&self, stream: OutputStream, bytes: &[u8]) -> io::Result<()> {
        match stream {
            OutputStream::Stdout => {
                let mut out = io::stdout().lock();
                out.write_all(bytes)?;
                out.flush()
            }
            OutputStream::Stderr => {
                let mut err = io::stderr().lock();
                err.write_all(bytes)?;
                err.flush()
            }
        }
    }
}

/// Specification for spawning a child command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    /// Executable name or path.
    pub program: String,
    /// Arguments passed to the executable.
    pub args: Vec<String>,
    /// Optional working directory for the child process.
    pub cwd: Option<PathBuf>,
    /// Additional environment variables set on the child process.
    pub envs: Vec<(String, String)>,
}

impl CommandSpec {
    /// Creates a new [`CommandSpec`] for `program` with no arguments.
    #[must_use]
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            envs: Vec::new(),
        }
    }

    /// Builds a [`CommandSpec`] from an argv slice/iterator (`[program, args...]`).
    ///
    /// # Errors
    ///
    /// Returns [`RunError::EmptyCommand`] if `argv` is empty or the program name
    /// is empty/whitespace.
    pub fn from_argv<I, S>(argv: I) -> Result<Self, RunError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut iter = argv.into_iter().map(Into::into);
        let Some(program) = iter.next() else {
            return Err(RunError::EmptyCommand);
        };
        if program.trim().is_empty() {
            return Err(RunError::EmptyCommand);
        }
        Ok(Self {
            program,
            args: iter.collect(),
            cwd: None,
            envs: Vec::new(),
        })
    }

    /// Appends arguments to the command.
    #[must_use]
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Sets the working directory for the child process.
    #[must_use]
    pub fn cwd(mut self, cwd: impl Into<PathBuf>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    /// Adds an environment variable override for the child process.
    #[must_use]
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.envs.push((key.into(), value.into()));
        self
    }
}

/// Summary of a completed child process execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunResult {
    /// Exit status code reported by the child process.
    pub exit_code: i32,
    /// Normalized success/failure status derived from `exit_code`.
    pub status: ExecutionStatus,
    /// Monotonic elapsed runtime measured around the child process lifetime.
    pub duration: Duration,
    /// Last clean output lines across `stdout` and `stderr` when `exit_code != 0`.
    pub failure_excerpt: Option<String>,
}

#[derive(Clone, Copy)]
struct TeeSink<'a, 'b> {
    primary: &'a dyn OutputSink,
    excerpt: &'a FailureExcerptBuffer,
    events: &'a RunEventEmitter<'b>,
}

impl OutputSink for TeeSink<'_, '_> {
    fn write_chunk(&self, stream: OutputStream, bytes: &[u8]) -> io::Result<()> {
        self.excerpt.push_chunk(stream, bytes);
        self.events.output(stream, bytes);
        self.primary.write_chunk(stream, bytes)
    }
}

/// Errors produced when spawning, streaming, or waiting on a child command.
#[derive(Debug)]
pub enum RunError {
    /// No executable was provided.
    EmptyCommand,
    /// Spawning the child process failed.
    SpawnFailed {
        /// Program name that failed to spawn.
        program: String,
        /// Underlying I/O error.
        source: io::Error,
    },
    /// Waiting for the child process to exit failed.
    WaitFailed(io::Error),
    /// Reading from or forwarding a child output stream failed.
    StreamIo {
        /// Stream where the error occurred.
        stream: OutputStream,
        /// Underlying I/O error.
        source: io::Error,
    },
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyCommand => f.write_str("no command provided"),
            Self::SpawnFailed { program, source } => {
                write!(f, "failed to start '{program}': {source}")
            }
            Self::WaitFailed(source) => write!(f, "failed while waiting for command: {source}"),
            Self::StreamIo { stream, source } => {
                write!(f, "failed streaming child {stream}: {source}")
            }
        }
    }
}

impl std::error::Error for RunError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::EmptyCommand => None,
            Self::SpawnFailed { source, .. }
            | Self::WaitFailed(source)
            | Self::StreamIo { source, .. } => Some(source),
        }
    }
}

/// Runs `spec`, streaming `stdout` and `stderr` concurrently to `sink` before
/// exit and returning the exit code and monotonic elapsed duration.
///
/// # Errors
///
/// Returns [`RunError`] if `spec` is empty, spawning fails, streaming fails, or
/// waiting on the child fails.
pub fn run_command(spec: &CommandSpec, sink: &dyn OutputSink) -> Result<RunResult, RunError> {
    let directory = spec
        .cwd
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let privacy = crate::privacy::policy_for_directory(&directory);
    run_command_with_events(
        spec,
        sink,
        RunEventOptions {
            include_output: privacy.capture_output,
            privacy,
            ..RunEventOptions::default()
        },
        local_event_buffer(),
    )
}

/// Runs a command with an explicit local event buffer and session context.
/// Raw output is included only when `options.include_output` is enabled.
/// Event collection never performs network or disk I/O.
///
/// # Errors
/// Returns the same execution errors as [`run_command`].
pub fn run_command_with_events(
    spec: &CommandSpec,
    sink: &dyn OutputSink,
    options: RunEventOptions,
    buffer: &EventBuffer,
) -> Result<RunResult, RunError> {
    let events = RunEventEmitter::new(options, buffer);
    let started = Instant::now();
    let result = run_command_inner(spec, sink, &events);
    let (exit_code, duration) = match &result {
        Ok(result) => (Some(result.exit_code), result.duration),
        Err(_) => (None, started.elapsed()),
    };
    events.finished(
        exit_code,
        u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
    );
    result
}

fn run_command_inner(
    spec: &CommandSpec,
    sink: &dyn OutputSink,
    events: &RunEventEmitter<'_>,
) -> Result<RunResult, RunError> {
    if spec.program.trim().is_empty() {
        return Err(RunError::EmptyCommand);
    }

    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(cwd) = &spec.cwd {
        command.current_dir(cwd);
    }
    for (key, value) in &spec.envs {
        command.env(key, value);
    }

    let started = Instant::now();
    let mut child = command.spawn().map_err(|source| RunError::SpawnFailed {
        program: spec.program.clone(),
        source,
    })?;
    events.started();

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let excerpt = FailureExcerptBuffer::new();
    let tee = TeeSink {
        primary: sink,
        excerpt: &excerpt,
        events,
    };

    let (wait_result, stdout_result, stderr_result) = thread::scope(|scope| {
        let stdout_handle = stdout
            .map(|reader| scope.spawn(move || pump_stream(reader, OutputStream::Stdout, &tee)));
        let stderr_handle = stderr
            .map(|reader| scope.spawn(move || pump_stream(reader, OutputStream::Stderr, &tee)));

        let wait_result = child.wait().map(|status| (status, started.elapsed()));

        let stdout_result = join_pump(stdout_handle, OutputStream::Stdout);
        let stderr_result = join_pump(stderr_handle, OutputStream::Stderr);

        (wait_result, stdout_result, stderr_result)
    });

    let (exit_status, duration) = wait_result.map_err(RunError::WaitFailed)?;
    stdout_result?;
    stderr_result?;

    let exit_code = extract_exit_code(exit_status);
    Ok(RunResult {
        exit_code,
        status: ExecutionStatus::from_exit_code(exit_code),
        duration,
        failure_excerpt: excerpt.into_excerpt(exit_code),
    })
}

fn pump_stream<R: Read>(
    mut reader: R,
    stream: OutputStream,
    sink: &dyn OutputSink,
) -> Result<(), RunError> {
    let mut buf = [0u8; STREAM_BUFFER_SIZE];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => sink
                .write_chunk(stream, &buf[..n])
                .map_err(|source| RunError::StreamIo { stream, source })?,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(source) => return Err(RunError::StreamIo { stream, source }),
        }
    }
}

fn join_pump(
    handle: Option<thread::ScopedJoinHandle<'_, Result<(), RunError>>>,
    stream: OutputStream,
) -> Result<(), RunError> {
    let Some(handle) = handle else {
        return Ok(());
    };
    handle.join().unwrap_or_else(|_| {
        Err(RunError::StreamIo {
            stream,
            source: io::Error::other("stream reader thread panicked"),
        })
    })
}

fn extract_exit_code(status: ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }

    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_argv_rejects_empty_and_blank_commands() {
        assert!(matches!(
            CommandSpec::from_argv(Vec::<String>::new()),
            Err(RunError::EmptyCommand)
        ));
        assert!(matches!(
            CommandSpec::from_argv(["   "]),
            Err(RunError::EmptyCommand)
        ));
    }

    #[test]
    fn from_argv_parses_program_and_args() {
        let spec = CommandSpec::from_argv(["cargo", "test", "--workspace"])
            .expect("valid command spec")
            .cwd(".");
        assert_eq!(spec.program, "cargo");
        assert_eq!(spec.args, vec!["test", "--workspace"]);
        assert_eq!(spec.cwd, Some(PathBuf::from(".")));
    }

    #[test]
    fn spawn_error_returns_spawn_failed() {
        let spec = CommandSpec::new("devnotify_nonexistent_binary_12345");
        let err = run_command(&spec, &StdStreamSink).expect_err("expected spawn failure");
        assert!(matches!(err, RunError::SpawnFailed { .. }));
    }
}
