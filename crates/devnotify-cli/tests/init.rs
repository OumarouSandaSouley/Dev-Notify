use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "devnotify-init-{prefix}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(dir: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_devnotify"))
        .env("DEVNOTIFY_CONFIG", dir.path("config.toml"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("run devnotify")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn write_config(path: &Path, contents: &str) {
    fs::write(path, contents).expect("write config");
}

#[test]
fn init_prints_a_scoped_wrapper_block() {
    let dir = TempDir::new("print");
    let output = run(&dir, &["init", "bash"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("# >>> devnotify >>>"));
    assert!(text.contains("# <<< devnotify <<<"));
    assert!(text.contains("_devnotify_wrapper_enabled() {"));
    assert!(text.contains("command devnotify npm \"$@\""));
    assert!(text.contains("command npm \"$@\""));
    assert!(text.contains("'install'"));

    let output = run(&dir, &["init", "powershell"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("function global:npm {"));
    assert!(text.contains("& $devnotify.Source 'npm' @args"));
}

#[test]
fn init_install_is_idempotent_and_backs_up_once() {
    let dir = TempDir::new("install");
    let profile = dir.path("profile.sh");
    fs::write(&profile, "existing line\n").expect("seed profile");

    let first = run(
        &dir,
        &["init", "bash", "--profile", path(&profile), "--install"],
    );
    assert!(first.status.success(), "stderr: {}", stderr(&first));
    assert!(stdout(&first).contains("installed wrapper block"));
    let after_first = fs::read_to_string(&profile).expect("read profile");
    assert!(after_first.starts_with("existing line\n"));
    assert!(after_first.contains("# >>> devnotify >>>"));

    let backups = backup_count(&dir);
    assert_eq!(backups, 1, "first install must create one backup");

    let second = run(
        &dir,
        &["init", "bash", "--profile", path(&profile), "--install"],
    );
    assert!(second.status.success(), "stderr: {}", stderr(&second));
    assert!(stdout(&second).contains("already up to date"));
    assert_eq!(
        after_first,
        fs::read_to_string(&profile).expect("read profile"),
        "reinstall must be byte-identical"
    );
    assert_eq!(backup_count(&dir), 1, "idempotent install adds no backup");
}

#[test]
fn init_preserves_crlf_profiles() {
    let dir = TempDir::new("crlf");
    let profile = dir.path("profile.ps1");
    fs::write(&profile, "existing\r\n").expect("seed profile");

    let output = run(
        &dir,
        &[
            "init",
            "powershell",
            "--profile",
            path(&profile),
            "--install",
        ],
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let contents = fs::read_to_string(&profile).expect("read profile");
    assert!(contents.starts_with("existing\r\n\r\n"));
    assert!(contents.contains("\r\n# <<< devnotify <<<\r\n"));
}

#[test]
fn init_config_file_replaces_defaults() {
    let dir = TempDir::new("config");
    write_config(
        &dir.path("config.toml"),
        "version = 1\nwrap = [\"pnpm dlx\", \"bun install\"]\n",
    );

    let output = run(&dir, &["init", "bash"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("command devnotify pnpm"));
    assert!(text.contains("command devnotify bun"));
    assert!(!text.contains("command devnotify npm"));
    assert!(stderr(&output).contains("using rules from"));
}

#[test]
fn init_wrap_flag_replaces_config_file() {
    let dir = TempDir::new("wrap");
    write_config(
        &dir.path("config.toml"),
        "version = 1\nwrap = [\"pnpm dlx\"]\n",
    );

    let output = run(
        &dir,
        &[
            "init",
            "bash",
            "--wrap",
            "go build,bun install",
            "--wrap",
            "deno task",
        ],
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("command devnotify go"));
    assert!(text.contains("command devnotify bun"));
    assert!(text.contains("command devnotify deno"));
    assert!(!text.contains("command devnotify pnpm"));
}

#[test]
fn init_reports_invalid_config_and_shells() {
    let dir = TempDir::new("errors");
    write_config(
        &dir.path("config.toml"),
        "version = 1\nwrap = [\"npm * install\"]\n",
    );

    let bad_rule = run(&dir, &["init", "bash"]);
    assert_eq!(bad_rule.status.code(), Some(2));
    assert!(stderr(&bad_rule).contains("invalid config file"));

    write_config(&dir.path("config.toml"), "version = 7\nwrap = [\"npm\"]\n");
    let bad_version = run(&dir, &["init", "bash"]);
    assert_eq!(bad_version.status.code(), Some(2));
    assert!(stderr(&bad_version).contains("unsupported config version"));

    let bad_shell = run(&dir, &["init", "fish"]);
    assert_eq!(bad_shell.status.code(), Some(2));
    assert!(stderr(&bad_shell).contains("unsupported shell"));

    let unknown_flag = run(&dir, &["init", "bash", "--bogus"]);
    assert_eq!(unknown_flag.status.code(), Some(2));
    assert!(stderr(&unknown_flag).contains("unknown init option"));
}

#[test]
fn init_help_and_bare_non_interactive() {
    let dir = TempDir::new("help");
    let help = run(&dir, &["init", "--help"]);
    assert!(help.status.success());
    assert!(stdout(&help).contains("devnotify init"));
    assert!(stdout(&help).contains("--wrap"));

    let bare = run(&dir, &["init"]);
    assert_eq!(bare.status.code(), Some(2));
    assert!(stderr(&bare).contains("interactive terminal"));
}

#[test]
fn init_installs_into_an_explicit_profile() {
    let dir = TempDir::new("pwsh");
    let profile = dir.path("p.ps1");
    let output = run(
        &dir,
        &["init", "pwsh", "--profile", path(&profile), "--install"],
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(profile.exists());
    assert!(fs::read_to_string(&profile)
        .expect("read profile")
        .contains("function global:npm {"));
}

fn backup_count(dir: &TempDir) -> usize {
    fs::read_dir(&dir.0)
        .expect("read dir")
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .contains(".devnotify-backup-")
        })
        .count()
}

fn path(value: &Path) -> &str {
    value.to_str().expect("utf-8 path")
}
