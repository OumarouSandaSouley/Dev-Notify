use std::env;
use std::io::{self, Write};
use std::process::Command;

const CHILD_ENV: &str = "DEVNOTIFY_CLI_TEST_MODE";

#[test]
fn child_helper() {
    let Ok(mode) = env::var(CHILD_ENV) else {
        return;
    };

    match mode.as_str() {
        "ok" => {
            println!("CLI_STDOUT_OK");
            eprintln!("CLI_STDERR_OK");
            let _ = io::stdout().flush();
            let _ = io::stderr().flush();
        }
        "fail_7" => {
            eprintln!("CLI_STDERR_FAIL");
            let _ = io::stderr().flush();
            std::process::exit(7);
        }
        other => panic!("unknown child mode: {other}"),
    }
}

#[test]
fn devnotify_binary_prints_version_and_help() {
    let bin = env!("CARGO_BIN_EXE_devnotify");

    let version = Command::new(bin)
        .arg("--version")
        .output()
        .expect("run devnotify --version");
    assert!(version.status.success());
    let stdout = String::from_utf8_lossy(&version.stdout);
    assert!(stdout.contains("devnotify"));

    let help = Command::new(bin)
        .arg("--help")
        .output()
        .expect("run devnotify --help");
    assert!(help.status.success());
    let help_out = String::from_utf8_lossy(&help.stdout);
    assert!(help_out.contains("Usage:"));
}

#[test]
fn devnotify_binary_streams_output_and_propagates_exit_codes() {
    let bin = env!("CARGO_BIN_EXE_devnotify");
    let self_exe = env::current_exe().expect("current_exe");

    let ok_out = Command::new(bin)
        .env(CHILD_ENV, "ok")
        .args([
            "--",
            &self_exe.to_string_lossy(),
            "--exact",
            "child_helper",
            "--nocapture",
        ])
        .output()
        .expect("run wrapped ok child");
    assert_eq!(ok_out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&ok_out.stdout).contains("CLI_STDOUT_OK"));
    assert!(String::from_utf8_lossy(&ok_out.stderr).contains("CLI_STDERR_OK"));

    let fail_out = Command::new(bin)
        .env(CHILD_ENV, "fail_7")
        .args([
            "--",
            &self_exe.to_string_lossy(),
            "--exact",
            "child_helper",
            "--nocapture",
        ])
        .output()
        .expect("run wrapped failing child");
    assert_eq!(fail_out.status.code(), Some(7));
    assert!(String::from_utf8_lossy(&fail_out.stderr).contains("CLI_STDERR_FAIL"));
}

#[test]
fn devnotify_binary_reports_missing_executable() {
    let bin = env!("CARGO_BIN_EXE_devnotify");
    let out = Command::new(bin)
        .arg("devnotify_nonexistent_binary_12345")
        .output()
        .expect("run missing executable");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("devnotify:"));
}
