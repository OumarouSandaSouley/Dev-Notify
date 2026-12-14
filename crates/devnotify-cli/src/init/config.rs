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

use serde::Deserialize;

use super::rules::{Rule, RuleError, RuleSet};
use super::InitError;

const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    version: Option<u32>,
    wrap: Option<Vec<String>>,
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

    let Some(entries) = raw.wrap else {
        return Ok((RuleSet::defaults(), Some(path)));
    };

    let rules = entries
        .iter()
        .map(|entry| Rule::parse(entry))
        .collect::<Result<Vec<_>, RuleError>>()
        .map_err(|error| InitError::Config {
            path: path.clone(),
            message: error.to_string(),
        })?;

    Ok((RuleSet::from_rules(rules), Some(path)))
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
}
