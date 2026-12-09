use std::process::Command;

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
