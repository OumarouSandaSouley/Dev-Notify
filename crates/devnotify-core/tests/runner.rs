use std::env;
use std::io::{self, Write};
use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use devnotify_core::{
    run_command, CommandSpec, ExecutionStatus, OutputSink, OutputStream, FAILURE_EXCERPT_MAX_LINES,
};

const CHILD_ENV: &str = "DEVNOTIFY_CORE_RUNNER_TEST_MODE";

#[test]
fn child_helper() {
    let Ok(mode) = env::var(CHILD_ENV) else {
        return;
    };

    match mode.as_str() {
        "stream_before_exit" => {
            println!("FIRST_STDOUT_MARKER");
            let _ = io::stdout().flush();
            eprintln!("FIRST_STDERR_MARKER");
            let _ = io::stderr().flush();
            thread::sleep(Duration::from_millis(200));
            println!("SECOND_STDOUT_MARKER");
            let _ = io::stdout().flush();
        }
        "flood_both_streams" => {
            // 256 KiB per stream exceeds standard OS pipe buffer sizes (4–64 KiB).
            let stdout_chunk = vec![b'#'; 4096];
            let stderr_chunk = vec![b'@'; 4096];
            let mut out = io::stdout().lock();
            let mut err = io::stderr().lock();
            for _ in 0..64 {
                out.write_all(&stdout_chunk).expect("write stdout chunk");
                err.write_all(&stderr_chunk).expect("write stderr chunk");
            }
            out.flush().expect("flush stdout");
            err.flush().expect("flush stderr");
        }
        "exit_42" => {
            eprintln!("ERR_EXIT_42");
            let _ = io::stderr().flush();
            std::process::exit(42);
        }
        "cwd_check" => {
            let cwd = env::current_dir().expect("current dir");
            println!("CWD={}", cwd.display());
            let _ = io::stdout().flush();
        }
        "fail_with_overflow_ansi" => {
            for i in 1..=40 {
                println!("\x1b[36mout-line-{i}\x1b[0m");
                let _ = io::stdout().flush();
                eprintln!("\x1b[31merr-line-{i}\x1b[0m");
                let _ = io::stderr().flush();
            }
            std::process::exit(1);
        }
        "fail_with_both_streams_ansi" => {
            println!("\x1b[36mboth-out-1\x1b[0m");
            let _ = io::stdout().flush();
            eprintln!("\x1b[31mboth-err-1\x1b[0m");
            let _ = io::stderr().flush();
            std::process::exit(1);
        }
        other => panic!("unknown child mode: {other}"),
    }
}

fn child_spec(mode: &str) -> CommandSpec {
    let exe = env::current_exe().expect("current_exe");
    CommandSpec::new(exe.to_string_lossy().into_owned())
        .args(["--exact", "child_helper", "--nocapture"])
        .env(CHILD_ENV, mode)
}

struct RecordingSink {
    stdout: Mutex<Vec<u8>>,
    stderr: Mutex<Vec<u8>>,
    events: mpsc::Sender<(OutputStream, Instant, String)>,
}

impl RecordingSink {
    fn new() -> (Self, mpsc::Receiver<(OutputStream, Instant, String)>) {
        let (tx, rx) = mpsc::channel();
        (
            Self {
                stdout: Mutex::new(Vec::new()),
                stderr: Mutex::new(Vec::new()),
                events: tx,
            },
            rx,
        )
    }
}

impl OutputSink for RecordingSink {
    fn write_chunk(&self, stream: OutputStream, bytes: &[u8]) -> io::Result<()> {
        let text = String::from_utf8_lossy(bytes).into_owned();
        let now = Instant::now();
        match stream {
            OutputStream::Stdout => self
                .stdout
                .lock()
                .expect("stdout lock")
                .extend_from_slice(bytes),
            OutputStream::Stderr => self
                .stderr
                .lock()
                .expect("stderr lock")
                .extend_from_slice(bytes),
        }
        let _ = self.events.send((stream, now, text));
        Ok(())
    }
}

#[test]
fn streams_stdout_and_stderr_before_exit_and_measures_elapsed_time() {
    let (sink, rx) = RecordingSink::new();
    let spec = child_spec("stream_before_exit");

    let result = thread::scope(|scope| {
        let monitor = scope.spawn(move || {
            let mut first_stdout_at = None;
            let mut first_stderr_at = None;
            while let Ok((stream, at, chunk)) = rx.recv() {
                if stream == OutputStream::Stdout
                    && first_stdout_at.is_none()
                    && chunk.contains("FIRST_STDOUT_MARKER")
                {
                    first_stdout_at = Some(at);
                }
                if stream == OutputStream::Stderr
                    && first_stderr_at.is_none()
                    && chunk.contains("FIRST_STDERR_MARKER")
                {
                    first_stderr_at = Some(at);
                }
            }
            (first_stdout_at, first_stderr_at)
        });

        let result = run_command(&spec, &sink).expect("run_command succeeds");
        let finished_at = Instant::now();
        drop(sink);
        let (first_stdout_at, first_stderr_at) = monitor.join().expect("monitor thread");
        (result, finished_at, first_stdout_at, first_stderr_at)
    });

    let (run_res, finished_at, first_stdout_at, first_stderr_at) = result;
    assert_eq!(run_res.exit_code, 0);
    assert_eq!(run_res.status, ExecutionStatus::Succeeded);
    assert!(
        run_res.duration >= Duration::from_millis(180),
        "expected monotonic elapsed >= 180ms, got {:?}",
        run_res.duration
    );

    let stdout_at = first_stdout_at.expect("FIRST_STDOUT_MARKER must arrive");
    let stderr_at = first_stderr_at.expect("FIRST_STDERR_MARKER must arrive");
    assert!(
        finished_at.saturating_duration_since(stdout_at) >= Duration::from_millis(100),
        "stdout chunk should arrive well before child exit"
    );
    assert!(
        finished_at.saturating_duration_since(stderr_at) >= Duration::from_millis(100),
        "stderr chunk should arrive well before child exit"
    );
}

#[test]
fn drains_large_stdout_and_stderr_without_deadlock() {
    let (sink, _rx) = RecordingSink::new();
    let spec = child_spec("flood_both_streams");

    let res = run_command(&spec, &sink).expect("large output should not deadlock");
    assert_eq!(res.exit_code, 0);

    let stdout_count = sink
        .stdout
        .lock()
        .expect("stdout lock")
        .iter()
        .filter(|&&b| b == b'#')
        .count();
    let stderr_count = sink
        .stderr
        .lock()
        .expect("stderr lock")
        .iter()
        .filter(|&&b| b == b'@')
        .count();

    assert_eq!(stdout_count, 256 * 1024);
    assert_eq!(stderr_count, 256 * 1024);
}

#[test]
fn reports_nonzero_exit_code_and_failure_status() {
    let (sink, _rx) = RecordingSink::new();
    let spec = child_spec("exit_42");

    let res = run_command(&spec, &sink).expect("nonzero exit is still Ok(RunResult)");
    assert_eq!(res.exit_code, 42);
    assert_eq!(res.status, ExecutionStatus::Failed);
    let excerpt = res
        .failure_excerpt
        .expect("failure excerpt should be present");
    assert!(excerpt.contains("ERR_EXIT_42"));

    let stderr = String::from_utf8_lossy(&sink.stderr.lock().expect("stderr lock")).into_owned();
    assert!(stderr.contains("ERR_EXIT_42"));
}

#[test]
fn captures_last_30_clean_lines_on_failure_and_omits_on_success() {
    let (ok_sink, _rx) = RecordingSink::new();
    let ok_res = run_command(&child_spec("stream_before_exit"), &ok_sink)
        .expect("stream_before_exit succeeds");
    assert_eq!(ok_res.exit_code, 0);
    assert_eq!(ok_res.failure_excerpt, None);

    let (fail_sink, _rx) = RecordingSink::new();
    let fail_res = run_command(&child_spec("fail_with_overflow_ansi"), &fail_sink)
        .expect("fail_with_overflow_ansi returns RunResult");
    assert_eq!(fail_res.exit_code, 1);
    assert_eq!(fail_res.status, ExecutionStatus::Failed);

    let excerpt = fail_res
        .failure_excerpt
        .expect("nonzero exit should retain failure excerpt");
    assert!(
        !excerpt.contains('\x1b'),
        "ANSI escape sequences must be stripped: {excerpt}"
    );
    let lines: Vec<&str> = excerpt.lines().collect();
    assert_eq!(lines.len(), FAILURE_EXCERPT_MAX_LINES);
    assert!(!lines.contains(&"out-line-1"));
    assert!(!lines.contains(&"err-line-1"));
    assert!(lines
        .iter()
        .all(|line| line.starts_with("out-line-") || line.starts_with("err-line-")));

    let (both_sink, _rx) = RecordingSink::new();
    let both_res = run_command(&child_spec("fail_with_both_streams_ansi"), &both_sink)
        .expect("fail_with_both_streams_ansi returns RunResult");
    assert_eq!(both_res.exit_code, 1);
    let both_excerpt = both_res
        .failure_excerpt
        .expect("nonzero exit should retain failure excerpt");
    assert!(!both_excerpt.contains('\x1b'));
    let both_lines: Vec<&str> = both_excerpt.lines().collect();
    assert!(both_lines.contains(&"both-out-1"));
    assert!(both_lines.contains(&"both-err-1"));
}

#[test]
fn honors_working_directory_override() {
    let (sink, _rx) = RecordingSink::new();
    let target_dir = env::temp_dir().canonicalize().expect("canonical temp dir");
    let spec = child_spec("cwd_check").cwd(&target_dir);

    let res = run_command(&spec, &sink).expect("cwd_check succeeds");
    assert_eq!(res.exit_code, 0);

    let stdout = String::from_utf8_lossy(&sink.stdout.lock().expect("stdout lock")).into_owned();
    let line = stdout
        .lines()
        .find(|l| l.starts_with("CWD="))
        .expect("CWD line present");
    let observed = std::path::Path::new(line.trim_start_matches("CWD="))
        .canonicalize()
        .expect("canonical observed cwd");
    assert_eq!(observed, target_dir);
}
