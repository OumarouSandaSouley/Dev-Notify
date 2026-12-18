//! Guarded-block installation into shell profiles.
//!
//! The managed block is delimited by [`START_MARKER`] and [`END_MARKER`]. An
//! existing block is replaced in place, so re-running `devnotify init --install`
//! is idempotent. The original profile is backed up before it is modified.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::rules::RuleSet;
use super::{scripts, InitError, Shell};

/// Opening line of the managed block.
pub const START_MARKER: &str = "# >>> devnotify >>>";
/// Closing line of the managed block.
pub const END_MARKER: &str = "# <<< devnotify <<<";
/// Opening line of the Command Prompt block. Avoids `>` so cmd does not treat it as a redirect.
pub const CMD_START_MARKER: &str = "rem === devnotify start ===";
/// Closing line of the Command Prompt block.
pub const CMD_END_MARKER: &str = "rem === devnotify end ===";
/// Hook script written next to the Command Prompt AutoRun file.
pub const CMD_HOOK_FILE: &str = "cmd-hook.cmd";

/// Marker pair embedded in the block for `shell`.
pub fn markers_for(shell: Shell) -> (&'static str, &'static str) {
    match shell {
        Shell::Cmd => (CMD_START_MARKER, CMD_END_MARKER),
        _ => (START_MARKER, END_MARKER),
    }
}

/// Result of installing the managed block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOutcome {
    /// Profile file that was written.
    pub path: PathBuf,
    /// Backup created before modification, when the file already existed.
    pub backup: Option<PathBuf>,
    /// `false` when the file already contained the exact block.
    pub changed: bool,
}

/// Installs the rendered block for `shell` into `profile`.
pub fn install(profile: &Path, shell: Shell, rules: &RuleSet) -> Result<InstallOutcome, InitError> {
    install_with_telegram(profile, shell, rules, false)
}

pub(super) fn install_with_telegram(
    profile: &Path,
    shell: Shell,
    rules: &RuleSet,
    telegram: bool,
) -> Result<InstallOutcome, InitError> {
    let existing = match fs::read_to_string(profile) {
        Ok(contents) => Some(contents),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            return Err(InitError::Io {
                action: "read",
                path: profile.to_path_buf(),
                source: error,
            })
        }
    };

    let newline =
        existing
            .as_deref()
            .map(detect_newline)
            .unwrap_or(if matches!(shell, Shell::Cmd) {
                "\r\n"
            } else {
                "\n"
            });
    let block = scripts::render_block_with_telegram(shell, rules, newline, telegram);
    let hook_changed = if matches!(shell, Shell::Cmd) {
        write_cmd_hook(profile, rules, newline, telegram)?
    } else {
        false
    };

    let (start, end) = markers_for(shell);
    // The Command Prompt file is owned entirely by devnotify. Replace it wholesale
    // so an older block that cmd mis-parsed cannot be appended to.
    let updated = if matches!(shell, Shell::Cmd) {
        block.clone()
    } else {
        match existing.as_deref() {
            None => block.clone(),
            Some(contents) => apply(contents, &block, newline, start, end)?,
        }
    };

    if existing.as_deref() == Some(updated.as_str()) {
        if matches!(shell, Shell::Cmd) {
            register_cmd_autorun(profile)?;
        }
        return Ok(InstallOutcome {
            path: profile.to_path_buf(),
            backup: None,
            changed: hook_changed,
        });
    }

    if let Some(parent) = profile.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| InitError::Io {
                action: "create",
                path: parent.to_path_buf(),
                source: error,
            })?;
        }
    }

    let backup = if existing.is_some() {
        let backup = unique_backup_path(profile);
        fs::copy(profile, &backup).map_err(|error| InitError::Io {
            action: "back up",
            path: backup.clone(),
            source: error,
        })?;
        Some(backup)
    } else {
        None
    };

    fs::write(profile, updated).map_err(|error| InitError::Io {
        action: "write",
        path: profile.to_path_buf(),
        source: error,
    })?;

    if matches!(shell, Shell::Cmd) {
        register_cmd_autorun(profile)?;
    }

    Ok(InstallOutcome {
        path: profile.to_path_buf(),
        backup,
        changed: true,
    })
}

/// Removes the managed block. A missing profile is left untouched.
pub(super) fn remove(profile: &Path, shell: Shell) -> Result<bool, InitError> {
    if matches!(shell, Shell::Cmd) {
        return remove_cmd(profile);
    }
    let contents = match fs::read_to_string(profile) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => {
            return Err(InitError::Io {
                action: "read",
                path: profile.to_path_buf(),
                source: error,
            })
        }
    };
    let (start, end) = markers_for(shell);
    let Some(start_at) = find_marker_line(&contents, start) else {
        return Ok(false);
    };
    let Some(end_at) = find_marker_line(&contents, end) else {
        return Err(InitError::Usage(
            "profile contains a malformed devnotify block (start marker without a matching \
             end marker); remove the block manually and retry"
                .to_owned(),
        ));
    };
    if end_at <= start_at {
        return Err(InitError::Usage(
            "profile contains a malformed devnotify block".to_owned(),
        ));
    }
    let after_end = contents[end_at..]
        .find('\n')
        .map(|offset| end_at + offset + 1)
        .unwrap_or(contents.len());
    let mut updated = String::new();
    updated.push_str(&contents[..start_at]);
    updated.push_str(&contents[after_end..]);
    fs::write(profile, updated).map_err(|error| InitError::Io {
        action: "write",
        path: profile.to_path_buf(),
        source: error,
    })?;
    Ok(true)
}

fn remove_cmd(profile: &Path) -> Result<bool, InitError> {
    let existed = profile.exists();
    if existed {
        fs::remove_file(profile).map_err(|error| InitError::Io {
            action: "remove",
            path: profile.to_path_buf(),
            source: error,
        })?;
    }
    let hook = profile.with_file_name(CMD_HOOK_FILE);
    if hook.exists() {
        fs::remove_file(&hook).map_err(|error| InitError::Io {
            action: "remove",
            path: hook,
            source: error,
        })?;
    }
    unregister_cmd_autorun(profile)?;
    Ok(existed)
}

fn unregister_cmd_autorun(path: &Path) -> Result<(), InitError> {
    if !cfg!(windows) {
        return Ok(());
    }
    let existing = query_cmd_autorun()?;
    let Some(updated) = strip_autorun(existing.as_deref(), path) else {
        return Ok(());
    };
    if updated.is_empty() {
        let output = std::process::Command::new("reg")
            .args([
                "delete",
                r"HKCU\Software\Microsoft\Command Processor",
                "/v",
                "AutoRun",
                "/f",
            ])
            .output()
            .map_err(|error| InitError::Io {
                action: "update Command Prompt AutoRun",
                path: path.to_path_buf(),
                source: error,
            })?;
        if output.status.success() {
            return Ok(());
        }
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(InitError::Usage(format!(
            "could not update Command Prompt AutoRun: {}",
            detail.trim()
        )));
    }
    let output = std::process::Command::new("reg")
        .args([
            "add",
            r"HKCU\Software\Microsoft\Command Processor",
            "/v",
            "AutoRun",
            "/t",
            "REG_SZ",
            "/d",
            &updated,
            "/f",
        ])
        .output()
        .map_err(|error| InitError::Io {
            action: "update Command Prompt AutoRun",
            path: path.to_path_buf(),
            source: error,
        })?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    Err(InitError::Usage(format!(
        "could not update Command Prompt AutoRun: {}",
        detail.trim()
    )))
}

fn strip_autorun(existing: Option<&str>, path: &Path) -> Option<String> {
    let existing = existing.map(str::trim).filter(|value| !value.is_empty())?;
    let path = path.display().to_string().to_ascii_lowercase();
    let kept: Vec<&str> = existing
        .split(" & ")
        .map(str::trim)
        .filter(|part| !part.is_empty() && !part.to_ascii_lowercase().contains(&path))
        .collect();
    if kept.len()
        == existing
            .split(" & ")
            .filter(|part| !part.trim().is_empty())
            .count()
    {
        return None;
    }
    Some(kept.join(" & "))
}

fn detect_newline(contents: &str) -> &'static str {
    if contents.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn write_cmd_hook(
    profile: &Path,
    rules: &RuleSet,
    newline: &str,
    telegram: bool,
) -> Result<bool, InitError> {
    let path = profile.with_file_name(CMD_HOOK_FILE);
    let body = scripts::render_cmd_hook_with_telegram(rules, newline, telegram);
    let current = fs::read_to_string(&path).ok();
    if current.as_deref() == Some(body.as_str()) {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| InitError::Io {
                action: "create",
                path: parent.to_path_buf(),
                source: error,
            })?;
        }
    }
    fs::write(&path, body).map_err(|error| InitError::Io {
        action: "write",
        path,
        source: error,
    })?;
    Ok(true)
}

fn register_cmd_autorun(path: &Path) -> Result<(), InitError> {
    if !cfg!(windows) {
        return Err(InitError::Usage(
            "Command Prompt (cmd) is only supported on Windows".to_owned(),
        ));
    }
    let call = format!("call \"{}\"", path.display());
    let existing = query_cmd_autorun()?;
    let Some(updated) = merge_autorun(existing.as_deref(), path, &call) else {
        return Ok(());
    };
    let output = std::process::Command::new("reg")
        .args([
            "add",
            r"HKCU\Software\Microsoft\Command Processor",
            "/v",
            "AutoRun",
            "/t",
            "REG_SZ",
            "/d",
            &updated,
            "/f",
        ])
        .output()
        .map_err(|error| InitError::Io {
            action: "update Command Prompt AutoRun",
            path: path.to_path_buf(),
            source: error,
        })?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    Err(InitError::Usage(format!(
        "could not update Command Prompt AutoRun: {}",
        detail.trim()
    )))
}

fn query_cmd_autorun() -> Result<Option<String>, InitError> {
    let output = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Command Processor",
            "/v",
            "AutoRun",
        ])
        .output()
        .map_err(|error| InitError::Io {
            action: "read Command Prompt AutoRun",
            path: PathBuf::from("HKCU\\Software\\Microsoft\\Command Processor"),
            source: error,
        })?;
    if !output.status.success() {
        return Ok(None);
    }
    Ok(parse_autorun_query(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

fn parse_autorun_query(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("AutoRun") else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(value) = rest
            .strip_prefix("REG_EXPAND_SZ")
            .or_else(|| rest.strip_prefix("REG_SZ"))
        else {
            continue;
        };
        let value = value.trim_start();
        if value.is_empty() {
            return None;
        }
        return Some(value.to_owned());
    }
    None
}

fn merge_autorun(existing: Option<&str>, path: &Path, call: &str) -> Option<String> {
    let Some(existing) = existing.map(str::trim).filter(|value| !value.is_empty()) else {
        return Some(call.to_owned());
    };
    let path = path.display().to_string().to_ascii_lowercase();
    if existing.to_ascii_lowercase().contains(&path) {
        return None;
    }
    Some(format!("{existing} & {call}"))
}

fn apply(
    contents: &str,
    block: &str,
    newline: &str,
    start_marker: &str,
    end_marker: &str,
) -> Result<String, InitError> {
    let start = find_marker_line(contents, start_marker);
    let end = find_marker_line(contents, end_marker);

    match (start, end) {
        (None, None) => Ok(append_block(contents, block, newline)),
        (Some(start), Some(end)) if end > start => {
            let after_end = contents[end..]
                .find('\n')
                .map(|offset| end + offset + 1)
                .unwrap_or(contents.len());
            let mut updated = String::with_capacity(contents.len() + block.len());
            updated.push_str(&contents[..start]);
            updated.push_str(block);
            updated.push_str(&contents[after_end..]);
            Ok(updated)
        }
        _ => Err(InitError::Usage(
            "profile contains a malformed devnotify block (start marker without a matching \
             end marker); remove the block manually and retry"
                .to_owned(),
        )),
    }
}

fn find_marker_line(contents: &str, marker: &str) -> Option<usize> {
    let mut offset = 0;
    for line in contents.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed == marker {
            return Some(offset);
        }
        offset += line.len();
    }
    None
}

fn append_block(contents: &str, block: &str, newline: &str) -> String {
    let mut updated = String::with_capacity(contents.len() + block.len() + 2);
    updated.push_str(contents);

    if !contents.is_empty() {
        if !contents.ends_with('\n') {
            updated.push_str(newline);
        }
        let double = format!("{newline}{newline}");
        if !contents.ends_with(&double) {
            updated.push_str(newline);
        }
    }

    updated.push_str(block);
    updated
}

fn unique_backup_path(profile: &Path) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let name = profile
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "profile".to_owned());

    let mut attempt = 0u32;
    loop {
        let suffix = if attempt == 0 {
            format!(".devnotify-backup-{stamp}")
        } else {
            format!(".devnotify-backup-{stamp}-{attempt}")
        };
        let candidate = profile.with_file_name(format!("{name}{suffix}"));
        if !candidate.exists() {
            return candidate;
        }
        attempt += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "devnotify-init-installer-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn install_creates_file_and_is_idempotent() {
        let dir = temp_dir();
        let profile = dir.join("profile.sh");

        let first = install(&profile, Shell::Bash, &RuleSet::defaults()).expect("install");
        assert!(first.changed);
        assert!(first.backup.is_none());
        let contents = fs::read_to_string(&profile).expect("read profile");
        assert!(contents.contains(START_MARKER));

        let second = install(&profile, Shell::Bash, &RuleSet::defaults()).expect("reinstall");
        assert!(!second.changed);
        assert!(second.backup.is_none());
        assert_eq!(
            contents,
            fs::read_to_string(&profile).expect("read profile")
        );

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn install_replaces_block_and_keeps_surrounding_text() {
        let dir = temp_dir();
        let profile = dir.join("profile.sh");
        fs::write(
            &profile,
            "before\n# >>> devnotify >>>\nstale\n# <<< devnotify <<<\nafter\n",
        )
        .expect("write profile");

        let outcome = install(&profile, Shell::Bash, &RuleSet::defaults()).expect("install");
        assert!(outcome.changed);
        assert!(outcome.backup.is_some());

        let contents = fs::read_to_string(&profile).expect("read profile");
        assert!(contents.starts_with("before\n"));
        assert!(contents.ends_with("after\n"));
        assert!(!contents.contains("stale"));
        assert_eq!(
            contents.matches(START_MARKER).count(),
            1,
            "block must appear once"
        );

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn install_rejects_unbalanced_markers() {
        let dir = temp_dir();
        let profile = dir.join("profile.sh");
        fs::write(&profile, "# >>> devnotify >>>\nbroken\n").expect("write profile");

        let error = install(&profile, Shell::Bash, &RuleSet::defaults()).expect_err("must fail");
        assert!(matches!(error, InitError::Usage(_)));

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn install_preserves_crlf_profiles() {
        let dir = temp_dir();
        let profile = dir.join("profile.ps1");
        fs::write(&profile, "before\r\n").expect("write profile");

        install(&profile, Shell::Pwsh, &RuleSet::defaults()).expect("install");
        let contents = fs::read_to_string(&profile).expect("read profile");
        assert!(contents.starts_with("before\r\n\r\n"));
        assert!(contents.contains("\r\n# <<< devnotify <<<\r\n"));

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn autorun_merge_appends_without_replacing_other_commands() {
        let path = Path::new(r"C:\devnotify\cmd-autorun.cmd");
        let call = format!("call \"{}\"", path.display());
        assert_eq!(
            merge_autorun(None, path, &call).as_deref(),
            Some(call.as_str())
        );
        assert_eq!(merge_autorun(Some(&call), path, &call), None);
        let merged = merge_autorun(Some("doskey foo=bar"), path, &call).expect("append");
        assert_eq!(merged, format!("doskey foo=bar & {call}"));
        let query = "    AutoRun    REG_SZ    doskey foo=bar\r\n";
        assert_eq!(
            parse_autorun_query(query).as_deref(),
            Some("doskey foo=bar")
        );
    }
}
