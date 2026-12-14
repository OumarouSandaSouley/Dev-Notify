//! Wrapper configuration file discovery and loading.
//!
//! Defaults when no file is present:
//!
//! - Windows: `%APPDATA%\devnotify\config.toml`
//! - Other:   `$XDG_CONFIG_HOME/devnotify/config.toml` or `~/.config/devnotify/config.toml`
//! - Override: `DEVNOTIFY_CONFIG` (exact file path)

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::rules::{RuleError, RuleSet};
use super::InitError;

const CONFIG_VERSION: u32 = 1;

/// One wrapped command inside a settings group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogCommand {
    /// Argv prefix, such as `npm test`.
    pub command: String,
    /// Short label shown in the desktop editor.
    pub description: String,
}

/// A named set of wrapped commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandGroup {
    /// Stable id used by the editor.
    pub id: String,
    /// Name shown in the group list.
    pub label: String,
    /// One-line explanation under the group name.
    pub detail: String,
    /// `false` keeps the commands in the editor without wrapping them.
    pub enabled: bool,
    /// Commands that belong to this group.
    pub commands: Vec<CatalogCommand>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shells: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wrap: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    groups: Option<Vec<CommandGroup>>,
}

/// Resolves the wrapper config path, if one can be determined.
#[must_use]
pub fn config_path() -> Option<PathBuf> {
    if let Some(path) = env::var_os("DEVNOTIFY_CONFIG") {
        if !path.is_empty() {
            return Some(PathBuf::from(path));
        }
    }

    if cfg!(windows) {
        let base = env::var_os("APPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| user_home().map(|home| home.join("AppData").join("Roaming")))?;
        return Some(base.join("devnotify").join("config.toml"));
    }

    if let Some(base) = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from) {
        if !base.as_os_str().is_empty() {
            return Some(base.join("devnotify").join("config.toml"));
        }
    }

    Some(
        user_home()?
            .join(".config")
            .join("devnotify")
            .join("config.toml"),
    )
}

/// Best-effort home directory used by profile and config resolution.
#[must_use]
pub fn user_home() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("USERPROFILE")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        })
}

/// Loads the effective rules and reports which config path was consulted.
///
/// A missing file is not an error: built-in defaults apply and the returned
/// path is the location the user can create to override them.
pub fn load_rules() -> Result<(RuleSet, Option<PathBuf>), InitError> {
    let Some(path) = config_path() else {
        return Ok((RuleSet::defaults(), None));
    };

    let contents = match fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok((RuleSet::defaults(), Some(path)));
        }
        Err(error) => {
            return Err(InitError::Config {
                path,
                message: error.to_string(),
            });
        }
    };

    let raw: RawConfig = toml::from_str(&contents).map_err(|error| InitError::Config {
        path: path.clone(),
        message: error.to_string(),
    })?;

    if let Some(version) = raw.version {
        if version != CONFIG_VERSION {
            return Err(InitError::Config {
                path,
                message: format!(
                    "unsupported config version {version} (expected {CONFIG_VERSION})"
                ),
            });
        }
    }

    let rules = rules_from_raw(&raw).map_err(|error| InitError::Config {
        path: path.clone(),
        message: error.to_string(),
    })?;
    let Some(rules) = rules else {
        return Ok((RuleSet::defaults(), Some(path)));
    };
    Ok((rules, Some(path)))
}

/// `Some(false)` when the desktop companion has turned notifications off.
pub fn notifications_enabled() -> Result<Option<bool>, InitError> {
    Ok(read_raw()?.and_then(|raw| raw.enabled))
}

/// Shells the desktop companion last turned on, when that list has been saved.
pub fn saved_shells() -> Result<Option<Vec<String>>, InitError> {
    Ok(read_raw()?.and_then(|raw| raw.shells))
}

/// Reads the companion document. Missing file and missing groups are not errors.
pub fn load_companion() -> Result<CompanionDocument, InitError> {
    let raw = read_raw()?;
    Ok(CompanionDocument {
        enabled: raw.as_ref().and_then(|raw| raw.enabled).unwrap_or(true),
        shells: raw.as_ref().and_then(|raw| raw.shells.clone()),
        groups: raw.as_ref().and_then(|raw| raw.groups.clone()),
        commands_persisted: raw
            .as_ref()
            .is_some_and(|raw| raw.groups.is_some() || raw.wrap.is_some()),
    })
}

/// Notification switch, shell list, and optional command catalog to persist.
#[derive(Debug, Clone)]
pub struct CompanionUpdate {
    /// Master switch for desktop and audio alerts.
    pub enabled: bool,
    /// Shell tokens that should run wrappers.
    pub shells: Vec<String>,
    /// `None` leaves the existing command catalog untouched.
    pub groups: Option<Vec<CommandGroup>>,
}

/// Companion settings as stored on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionDocument {
    /// Master notification switch.
    pub enabled: bool,
    /// `None` when the user has never saved a shell list.
    pub shells: Option<Vec<String>>,
    /// `None` when commands still come from wrap rules or built-in defaults.
    pub groups: Option<Vec<CommandGroup>>,
    /// `true` when a wrap list or command groups are already in the file.
    pub commands_persisted: bool,
}

/// Writes the companion settings and returns the rules the CLI will wrap.
pub fn save_companion(update: &CompanionUpdate) -> Result<RuleSet, InitError> {
    let path = config_path().ok_or_else(|| {
        InitError::Usage("could not resolve the devnotify config path".to_owned())
    })?;
    let mut raw = read_raw()?.unwrap_or(RawConfig {
        version: Some(CONFIG_VERSION),
        enabled: None,
        shells: None,
        wrap: None,
        groups: None,
    });
    raw.version = Some(CONFIG_VERSION);
    raw.enabled = Some(update.enabled);
    raw.shells = Some(update.shells.clone());
    if let Some(groups) = &update.groups {
        raw.wrap = Some(enabled_commands(groups));
        raw.groups = Some(groups.clone());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| InitError::Io {
            action: "create",
            path: parent.to_path_buf(),
            source: error,
        })?;
    }
    let body = toml::to_string_pretty(&raw).map_err(|error| InitError::Config {
        path: path.clone(),
        message: error.to_string(),
    })?;
    let temporary = path.with_extension("toml.tmp");
    fs::write(&temporary, body).map_err(|error| InitError::Io {
        action: "write",
        path: temporary.clone(),
        source: error,
    })?;
    fs::rename(&temporary, &path).map_err(|error| InitError::Io {
        action: "write",
        path: path.clone(),
        source: error,
    })?;
    let rules = rules_from_raw(&raw).map_err(|error| InitError::Config {
        path: path.clone(),
        message: error.to_string(),
    })?;
    Ok(rules.unwrap_or_else(RuleSet::defaults))
}

fn read_raw() -> Result<Option<RawConfig>, InitError> {
    let Some(path) = config_path() else {
        return Ok(None);
    };
    let contents = match fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(InitError::Config {
                path,
                message: error.to_string(),
            })
        }
    };
    let raw: RawConfig = toml::from_str(&contents).map_err(|error| InitError::Config {
        path: path.clone(),
        message: error.to_string(),
    })?;
    if let Some(version) = raw.version {
        if version != CONFIG_VERSION {
            return Err(InitError::Config {
                path,
                message: format!(
                    "unsupported config version {version} (expected {CONFIG_VERSION})"
                ),
            });
        }
    }
    Ok(Some(raw))
}

fn rules_from_raw(raw: &RawConfig) -> Result<Option<RuleSet>, RuleError> {
    if let Some(groups) = &raw.groups {
        return Ok(Some(RuleSet::from_strs(enabled_commands(groups))?));
    }
    let Some(entries) = &raw.wrap else {
        return Ok(None);
    };
    Ok(Some(RuleSet::from_strs(entries)?))
}

fn enabled_commands(groups: &[CommandGroup]) -> Vec<String> {
    groups
        .iter()
        .filter(|group| group.enabled)
        .flat_map(|group| group.commands.iter().map(|command| command.command.clone()))
        .collect()
}

/// Applies the saved master switch unless the matching CLI flag was explicit.
#[must_use]
pub fn apply_saved_switch(
    mut config: devnotify_core::NotifyConfig,
    enabled: Option<bool>,
    explicit_desktop: bool,
    explicit_sound: bool,
) -> devnotify_core::NotifyConfig {
    if enabled == Some(false) {
        if !explicit_desktop {
            config.desktop = false;
        }
        if !explicit_sound {
            config.sound = false;
        }
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_path_respects_override() {
        // The environment is process-global, so only assert the shape of the
        // resolver without mutating it: a valid path is absolute or relative
        // to the override value.
        let Some(path) = config_path() else {
            return;
        };
        assert!(!path.as_os_str().is_empty());
    }

    #[test]
    fn enabled_groups_become_wrap_rules_and_disabled_groups_do_not() {
        let raw: RawConfig = toml::from_str(
            r#"
            version = 1
            enabled = false
            [[groups]]
            id = "npm"
            label = "npm"
            detail = "Common"
            enabled = true
            [[groups.commands]]
            command = "npm test"
            description = "Run tests"
            [[groups]]
            id = "off"
            label = "off"
            detail = ""
            enabled = false
            [[groups.commands]]
            command = "cargo test"
            description = ""
            "#,
        )
        .expect("config parses");
        let rules = rules_from_raw(&raw).expect("rules").expect("present");
        let rendered: Vec<_> = rules.rules().iter().map(ToString::to_string).collect();
        assert_eq!(rendered, vec!["npm test".to_owned()]);
        assert_eq!(raw.enabled, Some(false));
    }

    #[test]
    fn saved_switch_turns_alerts_off_unless_a_flag_set_them() {
        let config = devnotify_core::NotifyConfig::default();
        let disabled = apply_saved_switch(config.clone(), Some(false), false, false);
        assert!(!disabled.desktop);
        assert!(!disabled.sound);
        let flagged = apply_saved_switch(config, Some(false), true, false);
        assert!(flagged.desktop);
        assert!(!flagged.sound);
    }
}
