//! `devnotify init` — generate and install shell wrappers.
//!
//! Subcommand-scoped wrappers let `npm install` (and similar) call
//! `devnotify npm install` automatically, while bare `npm` keeps its normal
//! behavior.

mod config;
mod installer;
mod rules;
mod scripts;
mod wizard;

use std::env;
use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub use config::{
    apply_saved_switch, load_companion, notifications_enabled, save_companion, CatalogCommand,
    CommandGroup, CompanionUpdate,
};
pub use rules::RuleSet;

/// Available shells for interactive setup.
pub fn available_shell_choices() -> Vec<(Shell, &'static str)> {
    available_shells()
        .into_iter()
        .map(|shell| (shell, shell.label()))
        .collect()
}

/// Configuration directory used by DevNotify.
pub fn settings_directory() -> Option<PathBuf> {
    config::config_path()?.parent().map(Path::to_path_buf)
}

/// Install wrappers with the requested Telegram behavior in a shell profile.
pub fn install_telegram_wrappers(shell: Shell, telegram: bool) -> Result<PathBuf, InitError> {
    let (rules, _) = resolve_rules(&InitOptions::default())?;
    let profile = shell.profile()?;
    installer::install_with_telegram(&profile, shell, &rules, telegram)?;
    Ok(profile)
}

/// Shells accepted by `devnotify init <shell>`.
pub const SUPPORTED_SHELLS: &str = "bash, zsh, powershell, pwsh, cmd";

/// Target shell for wrapper generation and installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// PowerShell; prefers `pwsh` when it is installed, else Windows PowerShell 5.1.
    Powershell,
    /// PowerShell 7+ (`pwsh`) only.
    Pwsh,
    /// GNU bash.
    Bash,
    /// Z shell.
    Zsh,
    /// Windows Command Prompt (`cmd.exe`).
    Cmd,
}

impl Shell {
    /// Parses a user-supplied shell name, case-insensitively.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "powershell" | "windows-powershell" | "powershell.exe" => Some(Self::Powershell),
            "pwsh" | "pwsh.exe" => Some(Self::Pwsh),
            "bash" | "bash.exe" => Some(Self::Bash),
            "zsh" => Some(Self::Zsh),
            "cmd" | "cmd.exe" => Some(Self::Cmd),
            _ => None,
        }
    }

    /// Canonical name used in messages and docs.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Powershell | Self::Pwsh => "powershell",
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Cmd => "cmd",
        }
    }

    /// Stable token stored in the config file.
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::Powershell => "powershell",
            Self::Pwsh => "pwsh",
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Cmd => "cmd",
        }
    }

    /// Short label for the settings screen.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Powershell => "PowerShell",
            Self::Pwsh => "PowerShell 7",
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Cmd => "Command Prompt",
        }
    }

    /// Profile file this shell sources at startup.
    pub fn profile(self) -> Result<PathBuf, InitError> {
        match self {
            Self::Powershell | Self::Pwsh => powershell_profile(self),
            Self::Bash => posix_profile(".bashrc", false),
            Self::Zsh => posix_profile(".zshrc", true),
            Self::Cmd => cmd_autorun_path(),
        }
    }
}

impl fmt::Display for Shell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Parsed `devnotify init` options.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InitOptions {
    /// Explicit shell; `None` means detect or enter the wizard.
    pub shell: Option<Shell>,
    /// Install into the profile instead of printing the script.
    pub install: bool,
    /// Profile override (`--profile`).
    pub profile: Option<PathBuf>,
    /// `--wrap` replacements for the rule set, in order.
    pub wrap: Vec<String>,
    /// `init` was invoked with no arguments, so the wizard applies.
    pub bare: bool,
}

/// Parsed `devnotify init` request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitRequest {
    /// Print `init`-specific help and exit successfully.
    Help,
    /// Run the command with these options.
    Run(InitOptions),
}

/// Parses `init` arguments (everything after the `init` token).
pub fn parse_args(args: &[String]) -> Result<InitRequest, String> {
    let mut options = InitOptions {
        bare: args.is_empty(),
        ..InitOptions::default()
    };
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => return Ok(InitRequest::Help),
            "--install" | "--yes" => options.install = true,
            "--profile" => {
                let Some(value) = args.get(index + 1) else {
                    return Err("--profile requires a path".to_owned());
                };
                if value.trim().is_empty() {
                    return Err("--profile requires a path".to_owned());
                }
                options.profile = Some(expand_tilde(value));
                index += 1;
            }
            "--wrap" => {
                let Some(value) = args.get(index + 1) else {
                    return Err("--wrap requires a rule".to_owned());
                };
                options.wrap.push(value.clone());
                index += 1;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown init option: '{other}'"));
            }
            other => {
                if options.shell.is_some() {
                    return Err(format!("unexpected init argument: '{other}'"));
                }
                options.shell = Some(Shell::parse(other).ok_or_else(|| {
                    format!("unsupported shell '{other}' (supported: {SUPPORTED_SHELLS})")
                })?);
            }
        }
        index += 1;
    }

    Ok(InitRequest::Run(options))
}

/// Help text for `devnotify init --help`.
#[must_use]
pub fn format_help() -> String {
    format!(
        "devnotify init — install subcommand-scoped shell wrappers.\n\n\
         Usage:\n  devnotify init                              Interactive wizard\n  \
         devnotify init <shell>                      Print the wrapper script\n  \
         devnotify init <shell> --install            Install into the shell profile\n  \
         devnotify init <shell> --profile <path>     Install into a specific file\n  \
         devnotify init <shell> --wrap '<r1,r2>'     Replace the rule set\n\n\
         Shells: {SUPPORTED_SHELLS}\n\n\
         Rules are argv prefixes ('npm install' also wraps 'npm install express').\n\
         A trailing '*' is accepted as an explicit 'any arguments after' marker.\n\n\
         Rule precedence: --wrap > config file > built-in defaults.\n\
         Config file: {} or DEVNOTIFY_CONFIG=<path>\n\
         Bypass: DEVNOTIFY_DISABLED=1|true|yes, or 'command <cmd>' / \
         'Get-Command <cmd> -CommandType Application'.\n\n\
         Examples:\n  devnotify init powershell --install\n  \
         devnotify init bash --wrap 'npm install' --wrap 'make *' --install\n  \
         eval \"$(devnotify init zsh)\"",
        config::config_path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "<unavailable>".to_owned()),
    )
}

/// Executes a parsed `init` request.
pub fn run(
    options: InitOptions,
    interactive: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitCode {
    match execute(options, interactive, out, err) {
        Ok(code) => code,
        Err(error) => {
            let _ = writeln!(err, "devnotify: {error}");
            ExitCode::from(error.exit_code())
        }
    }
}

fn execute(
    options: InitOptions,
    interactive: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, InitError> {
    if options.bare {
        let detected = options.shell.or_else(detect_shell);
        return wizard::run(detected, &options, interactive, out, err);
    }

    let shell = match options.shell.or_else(detect_shell) {
        Some(shell) => shell,
        None => {
            return Err(InitError::Usage(format!(
                "could not detect a shell; pass one explicitly: {SUPPORTED_SHELLS}"
            )));
        }
    };

    let (rules, config_path) = resolve_rules(&options)?;

    if options.install {
        let profile = match options.profile.clone() {
            Some(profile) => profile,
            None => shell.profile()?,
        };
        let outcome = installer::install(&profile, shell, &rules)?;
        let message = if outcome.changed {
            format!(
                "devnotify: installed wrapper block in {}",
                outcome.path.display()
            )
        } else {
            format!(
                "devnotify: wrapper block in {} is already up to date",
                outcome.path.display()
            )
        };
        writeln!(out, "{message}").map_err(|error| InitError::Io {
            action: "write",
            path: outcome.path.clone(),
            source: error,
        })?;
        if let Some(backup) = outcome.backup {
            let _ = writeln!(out, "devnotify: backup saved to {}", backup.display());
        }
        let _ = writeln!(
            out,
            "devnotify: restart {shell} or source {} to activate.",
            outcome.path.display()
        );
        return Ok(ExitCode::SUCCESS);
    }

    let block = scripts::render_block(shell, &rules, "\n");
    out.write_all(block.as_bytes())
        .map_err(|error| InitError::Io {
            action: "write",
            path: PathBuf::from("<stdout>"),
            source: error,
        })?;

    if rules.is_empty() {
        let _ = writeln!(
            err,
            "devnotify: warning: no wrapper rules configured; nothing will be wrapped"
        );
    }
    if let Some(path) = config_path.filter(|path| path.exists()) {
        let _ = writeln!(err, "devnotify: using rules from {}", path.display());
    }

    Ok(ExitCode::SUCCESS)
}

fn resolve_rules(options: &InitOptions) -> Result<(RuleSet, Option<PathBuf>), InitError> {
    if !options.wrap.is_empty() {
        let entries: Vec<&str> = options
            .wrap
            .iter()
            .flat_map(|entry| entry.split(','))
            .map(str::trim)
            .collect();
        let rules = RuleSet::from_strs(entries)
            .map_err(|error| InitError::Usage(format!("invalid --wrap rule: {error}")))?;
        return Ok((rules, None));
    }

    config::load_rules()
}

/// Shells this machine can actually run, in a stable order.
#[must_use]
pub fn available_shells() -> Vec<Shell> {
    [
        Shell::Powershell,
        Shell::Pwsh,
        Shell::Cmd,
        Shell::Bash,
        Shell::Zsh,
    ]
    .into_iter()
    .filter(|shell| shell_is_available(*shell))
    .collect()
}

/// Installs wrappers for `enabled` shells and removes them from the others.
///
/// Returns one message per shell that could not be updated. The config file
/// is already the source of truth when this is called.
/// `true` when this shell's profile already contains the managed wrapper block.
#[must_use]
pub fn shell_has_wrapper(shell: Shell) -> bool {
    let Ok(path) = shell.profile() else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let (start, _) = installer::markers_for(shell);
    text.lines()
        .any(|line| line.trim_end_matches('\r') == start)
}

pub fn apply_shell_selection(enabled: &[String], rules: &RuleSet) -> Vec<String> {
    let mut errors = Vec::new();
    for shell in available_shells() {
        let turn_on = enabled.iter().any(|token| token == shell.token());
        let profile = match shell.profile() {
            Ok(path) => path,
            Err(error) => {
                if turn_on {
                    errors.push(format!("{}: {error}", shell.label()));
                }
                continue;
            }
        };
        let result = if turn_on {
            installer::install(&profile, shell, rules).map(|_| ())
        } else {
            installer::remove(&profile, shell).map(|_| ())
        };
        if let Err(error) = result {
            errors.push(format!("{}: {error}", shell.label()));
        }
    }
    errors
}

/// `true` when this machine can run `shell`.
pub(super) fn shell_is_available(shell: Shell) -> bool {
    match shell {
        Shell::Bash => command_on_path("bash") || env_shell_contains("bash"),
        Shell::Zsh => command_on_path("zsh") || env_shell_contains("zsh"),
        Shell::Powershell => command_on_path("powershell"),
        Shell::Pwsh => command_on_path("pwsh"),
        Shell::Cmd => cfg!(windows) && (command_on_path("cmd") || env::var_os("ComSpec").is_some()),
    }
}

fn command_on_path(name: &str) -> bool {
    find_on_path(name).is_some()
}

fn env_shell_contains(needle: &str) -> bool {
    env::var_os("SHELL").is_some_and(|value| {
        Path::new(&value)
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase().contains(needle))
            .unwrap_or(false)
    })
}

fn detect_shell() -> Option<Shell> {
    if let Some(shell) = env::var_os("SHELL") {
        let name = Path::new(&shell)
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if name.contains("zsh") {
            return Some(Shell::Zsh);
        }
        if name.contains("bash") {
            return Some(Shell::Bash);
        }
    }

    if cfg!(windows) {
        Some(Shell::Powershell)
    } else {
        None
    }
}

fn powershell_profile(shell: Shell) -> Result<PathBuf, InitError> {
    let prefer_pwsh = matches!(shell, Shell::Pwsh);
    let candidates: &[&str] = if prefer_pwsh {
        &["pwsh", "pwsh.exe"]
    } else {
        &["pwsh", "pwsh.exe", "powershell.exe", "powershell"]
    };

    let executable = candidates.iter().find_map(|name| find_on_path(name));

    if let Some(executable) = &executable {
        if let Ok(output) = Command::new(executable)
            .args(["-NoProfile", "-NonInteractive", "-Command", "$PROFILE"])
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Ok(PathBuf::from(trimmed));
            }
        }
    }

    if prefer_pwsh && executable.is_none() {
        return Err(InitError::Usage(
            "could not find 'pwsh' on PATH; install PowerShell 7+ or pass --profile <path>"
                .to_owned(),
        ));
    }

    fallback_powershell_profile(prefer_pwsh)
}

fn fallback_powershell_profile(pwsh: bool) -> Result<PathBuf, InitError> {
    let home = config::user_home().ok_or_else(|| {
        InitError::Usage("could not resolve a home directory; pass --profile <path>".to_owned())
    })?;

    if cfg!(windows) {
        let folder = if pwsh {
            "PowerShell"
        } else {
            "WindowsPowerShell"
        };
        Ok(home
            .join("Documents")
            .join(folder)
            .join("Microsoft.PowerShell_profile.ps1"))
    } else if pwsh {
        Ok(home
            .join(".config")
            .join("powershell")
            .join("Microsoft.PowerShell_profile.ps1"))
    } else {
        Err(InitError::Usage(
            "PowerShell was not found; use 'pwsh' or pass --profile <path>".to_owned(),
        ))
    }
}

fn cmd_autorun_path() -> Result<PathBuf, InitError> {
    if !cfg!(windows) {
        return Err(InitError::Usage(
            "Command Prompt (cmd) is only supported on Windows".to_owned(),
        ));
    }
    let config = config::config_path().ok_or_else(|| {
        InitError::Usage(
            "could not resolve %APPDATA%; Command Prompt setup needs that folder".to_owned(),
        )
    })?;
    let dir = config.parent().ok_or_else(|| {
        InitError::Usage("could not resolve the devnotify config folder".to_owned())
    })?;
    Ok(dir.join("cmd-autorun.cmd"))
}

fn posix_profile(file_name: &str, use_zdotdir: bool) -> Result<PathBuf, InitError> {
    if use_zdotdir {
        if let Some(dir) = env::var_os("ZDOTDIR").filter(|value| !value.is_empty()) {
            return Ok(PathBuf::from(dir).join(file_name));
        }
    }

    let home = config::user_home().ok_or_else(|| {
        InitError::Usage("could not resolve a home directory; pass --profile <path>".to_owned())
    })?;
    Ok(home.join(file_name))
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    let extensions: Vec<String> = if cfg!(windows) {
        env::var_os("PATHEXT")
            .map(|value| {
                value
                    .to_string_lossy()
                    .split(';')
                    .filter(|ext| !ext.is_empty())
                    .map(|ext| ext.to_ascii_lowercase())
                    .collect()
            })
            .unwrap_or_else(|| {
                vec![
                    ".com".to_owned(),
                    ".exe".to_owned(),
                    ".bat".to_owned(),
                    ".cmd".to_owned(),
                ]
            })
    } else {
        vec![String::new()]
    };

    for dir in env::split_paths(&path) {
        for extension in &extensions {
            let candidate = dir.join(format!("{name}{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn expand_tilde(value: &str) -> PathBuf {
    let trimmed = value.trim();
    for prefix in ["~/", "~\\"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            if let Some(home) = config::user_home() {
                return home.join(rest);
            }
        }
    }
    if trimmed == "~" {
        if let Some(home) = config::user_home() {
            return home;
        }
    }
    PathBuf::from(trimmed)
}

/// Errors produced by `devnotify init`.
#[derive(Debug)]
pub enum InitError {
    /// Invalid usage or configuration; exit code `2`.
    Usage(String),
    /// Config file could not be read or parsed; exit code `2`.
    Config {
        /// Path that was consulted.
        path: PathBuf,
        /// Human-readable failure.
        message: String,
    },
    /// Filesystem failure; exit code `1`.
    Io {
        /// Verb describing the failed operation.
        action: &'static str,
        /// Path involved.
        path: PathBuf,
        /// Underlying I/O error.
        source: io::Error,
    },
}

impl InitError {
    /// Process exit code for this error.
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) | Self::Config { .. } => 2,
            Self::Io { .. } => 1,
        }
    }
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => f.write_str(message),
            Self::Config { path, message } => {
                write!(f, "invalid config file {}: {message}", path.display())
            }
            Self::Io {
                action,
                path,
                source,
            } => write!(f, "failed to {action} {}: {source}", path.display()),
        }
    }
}

impl std::error::Error for InitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(items: &[&str]) -> Result<InitRequest, String> {
        let args: Vec<String> = items.iter().map(|item| (*item).to_owned()).collect();
        parse_args(&args)
    }

    #[test]
    fn parses_shell_flags_and_wrap_rules() {
        assert_eq!(
            parse(&[]).unwrap(),
            InitRequest::Run(InitOptions {
                bare: true,
                ..InitOptions::default()
            })
        );
        assert_eq!(parse(&["--help"]).unwrap(), InitRequest::Help);
        assert_eq!(
            parse(&["pwsh", "--install", "--profile", "custom.ps1"]).unwrap(),
            InitRequest::Run(InitOptions {
                shell: Some(Shell::Pwsh),
                install: true,
                profile: Some(PathBuf::from("custom.ps1")),
                ..InitOptions::default()
            })
        );
        assert_eq!(
            parse(&["bash", "--wrap", "npm install", "--wrap", "make *"]).unwrap(),
            InitRequest::Run(InitOptions {
                shell: Some(Shell::Bash),
                wrap: vec!["npm install".to_owned(), "make *".to_owned()],
                ..InitOptions::default()
            })
        );
    }

    #[test]
    fn rejects_invalid_init_arguments() {
        assert!(parse(&["fish"]).is_err());
        assert!(parse(&["bash", "extra"]).is_err());
        assert!(parse(&["--profile"]).is_err());
        assert!(parse(&["--wrap"]).is_err());
        assert!(parse(&["--unknown"]).is_err());
    }

    #[test]
    fn shell_parser_accepts_aliases_case_insensitively() {
        assert_eq!(Shell::parse("PowerShell"), Some(Shell::Powershell));
        assert_eq!(Shell::parse("powershell.exe"), Some(Shell::Powershell));
        assert_eq!(Shell::parse("pwsh"), Some(Shell::Pwsh));
        assert_eq!(Shell::parse("BASH"), Some(Shell::Bash));
        assert_eq!(Shell::parse("zsh"), Some(Shell::Zsh));
        assert_eq!(Shell::parse("cmd.exe"), Some(Shell::Cmd));
        assert_eq!(Shell::parse("fish"), None);
    }

    #[test]
    fn wrap_override_replaces_config_rules() {
        let options = InitOptions {
            wrap: vec!["npm install".to_owned()],
            ..InitOptions::default()
        };
        let (rules, path) = resolve_rules(&options).expect("resolve");
        assert_eq!(path, None);
        assert_eq!(rules.rules().len(), 1);
        assert_eq!(rules.rules()[0].to_string(), "npm install");
    }

    #[test]
    fn wrap_accepts_comma_separated_lists() {
        let options = InitOptions {
            wrap: vec!["npm install, cargo build".to_owned(), "make *".to_owned()],
            ..InitOptions::default()
        };
        let (rules, path) = resolve_rules(&options).expect("resolve");
        assert_eq!(path, None);
        let rendered: Vec<String> = rules.rules().iter().map(ToString::to_string).collect();
        assert_eq!(rendered, ["cargo build", "make", "npm install"]);
    }
}
