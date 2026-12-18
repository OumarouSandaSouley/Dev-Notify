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

    let ui_help = Command::new(bin)
        .args(["ui", "--help"])
        .output()
        .expect("run devnotify ui --help");
    assert!(ui_help.status.success());
    assert!(String::from_utf8_lossy(&ui_help.stdout).contains("keyboard-navigable inbox"));
}

#[test]
fn devnotify_ui_requires_an_interactive_terminal() {
    let bin = env!("CARGO_BIN_EXE_devnotify");
    let output = Command::new(bin)
        .arg("ui")
        .output()
        .expect("run devnotify ui without a terminal");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("requires an interactive terminal"));
}

#[test]
fn devnotify_binary_streams_output_and_propagates_exit_codes() {
    let bin = env!("CARGO_BIN_EXE_devnotify");
    let self_exe = env::current_exe().expect("current_exe");
    let db_path = env::temp_dir().join(format!("devnotify-cli-test-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&db_path);

    let empty_hist = Command::new(bin)
        .env("DEVNOTIFY_HISTORY_DB", &db_path)
        .arg("history")
        .output()
        .expect("run empty history");
    assert!(empty_hist.status.success());
    assert!(String::from_utf8_lossy(&empty_hist.stdout).contains("No saved executions yet."));

    let ok_out = Command::new(bin)
        .env("DEVNOTIFY_HISTORY_DB", &db_path)
        .env(CHILD_ENV, "ok")
        .args([
            "--no-desktop",
            "--no-sound",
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
        .env("DEVNOTIFY_HISTORY_DB", &db_path)
        .env(CHILD_ENV, "fail_7")
        .args([
            "--no-desktop",
            "--no-sound",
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

    let hist = Command::new(bin)
        .env("DEVNOTIFY_HISTORY_DB", &db_path)
        .arg("history")
        .output()
        .expect("run populated history");
    assert!(hist.status.success());
    let hist_out = String::from_utf8_lossy(&hist.stdout);
    assert!(hist_out.contains("FAIL"));
    assert!(hist_out.contains("exit=7"));
    assert!(hist_out.contains("OK"));

    let _ = std::fs::remove_file(&db_path);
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

#[test]
fn telegram_configuration_error_preserves_command_exit_code() {
    let output = Command::new(env!("CARGO_BIN_EXE_devnotify"))
        .env_remove("DEVNOTIFY_TELEGRAM_BOT_TOKEN")
        .env_remove("DEVNOTIFY_TELEGRAM_CHAT_ID")
        .env(
            "DEVNOTIFY_CONFIG",
            env::temp_dir()
                .join(format!("devnotify-no-settings-{}", std::process::id()))
                .join("config.toml"),
        )
        .env(CHILD_ENV, "fail_7")
        .args([
            "--no-desktop",
            "--no-sound",
            "--telegram",
            "--",
            &env::current_exe().unwrap().to_string_lossy(),
            "--exact",
            "child_helper",
            "--nocapture",
        ])
        .output()
        .expect("run command with Telegram unconfigured");
    assert_eq!(output.status.code(), Some(7));
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("Telegram bot token and chat ID are required"));
}
