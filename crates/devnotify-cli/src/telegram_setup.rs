//! Interactive Telegram setup and local settings.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use dialoguer::{Confirm, Input, MultiSelect, Password, Select};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::init::{self, Shell};

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    bot_token: String,
    chat_id: String,
    #[serde(default)]
    shells: Vec<String>,
}

fn path() -> Result<PathBuf, String> {
    init::settings_directory()
        .map(|dir| dir.join("telegram.toml"))
        .ok_or_else(|| "could not resolve the settings directory".to_owned())
}

fn load() -> Result<Option<Settings>, String> {
    let contents = match fs::read_to_string(path()?) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not read Telegram settings: {error}")),
    };
    toml::from_str(&contents)
        .map(Some)
        .map_err(|_| "invalid Telegram settings file".to_owned())
}

fn save(settings: &Settings) -> Result<(), String> {
    let path = path()?;
    let dir = path.parent().ok_or("invalid settings path")?;
    fs::create_dir_all(dir)
        .map_err(|error| format!("could not create settings directory: {error}"))?;
    let contents = toml::to_string(settings).map_err(|_| "could not encode Telegram settings")?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|error| format!("could not save Telegram settings: {error}"))?;
    file.write_all(contents.as_bytes())
        .map_err(|error| format!("could not save Telegram settings: {error}"))
}

fn chats_from_updates(updates: &[Value]) -> Vec<(String, String)> {
    let mut chats = Vec::new();
    for update in updates {
        let chat = [
            "message",
            "channel_post",
            "edited_message",
            "edited_channel_post",
        ]
        .iter()
        .find_map(|kind| update.get(kind)?.get("chat"));
        let Some(chat) = chat else { continue };
        let Some(id) = chat["id"].as_i64().map(|id| id.to_string()) else {
            continue;
        };
        if chats.iter().any(|(existing, _)| existing == &id) {
            continue;
        }
        let name = chat["title"]
            .as_str()
            .or_else(|| chat["first_name"].as_str())
            .or_else(|| chat["username"].as_str())
            .unwrap_or("Telegram chat");
        chats.push((id, name.to_owned()));
    }
    chats
}

fn fetch_chats(token: &str) -> Result<Vec<(String, String)>, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|_| "could not initialize Telegram client".to_owned())?;
    let response = client
        .get(format!("https://api.telegram.org/bot{token}/getUpdates"))
        .send()
        .map_err(|_| "could not contact Telegram".to_owned())?;
    if response.status().as_u16() == 409 {
        return Err("Telegram updates are already in use (possibly by a webhook)".to_owned());
    }
    let body: Value = response
        .json()
        .map_err(|_| "invalid Telegram response".to_owned())?;
    if body["ok"] != true {
        return Err("Telegram could not retrieve updates; check the bot token".to_owned());
    }
    let updates = body["result"]
        .as_array()
        .ok_or("invalid Telegram updates")?;
    Ok(chats_from_updates(updates))
}

fn select_chat(token: &str, existing: &str, out: &mut dyn Write) -> Result<String, String> {
    if !existing.is_empty()
        && Confirm::new()
            .with_prompt("Keep the saved Telegram chat ID?")
            .default(true)
            .interact()
            .map_err(|_| "could not read selection".to_owned())?
    {
        return Ok(existing.to_owned());
    }
    loop {
        let _ = writeln!(
            out,
            "Send /start or a message to your bot in Telegram, then press Enter to fetch chats."
        );
        let _: String = Input::new()
            .allow_empty(true)
            .interact_text()
            .map_err(|_| "could not read input".to_owned())?;
        match fetch_chats(token) {
            Ok(chats) if !chats.is_empty() => {
                let mut labels: Vec<_> = chats
                    .iter()
                    .map(|(id, name)| format!("{name} ({id})"))
                    .collect();
                labels.push("Enter chat ID manually".to_owned());
                let index = Select::new()
                    .with_prompt("Choose the destination chat")
                    .items(&labels)
                    .interact()
                    .map_err(|_| "could not select chat".to_owned())?;
                if let Some((id, _)) = chats.get(index) {
                    return Ok(id.clone());
                }
            }
            result => {
                let message = match result {
                    Err(error) => error,
                    Ok(_) => "No chats found yet".to_owned(),
                };
                let _ = writeln!(out, "{message}.");
                let choice = Select::new()
                    .with_prompt("How to continue?")
                    .items(&["Retry fetching", "Enter chat ID manually"])
                    .interact()
                    .map_err(|_| "could not read selection".to_owned())?;
                if choice == 0 {
                    continue;
                }
            }
        }
        let id: String = Input::new()
            .with_prompt("Telegram chat ID")
            .interact_text()
            .map_err(|_| "could not read chat ID".to_owned())?;
        return Ok(id.trim().to_owned());
    }
}

/// Environment variables override saved settings when present.
pub fn credentials() -> Result<(String, String), String> {
    let settings = load()?.unwrap_or_default();
    Ok((
        env::var("DEVNOTIFY_TELEGRAM_BOT_TOKEN").unwrap_or(settings.bot_token),
        env::var("DEVNOTIFY_TELEGRAM_CHAT_ID").unwrap_or(settings.chat_id),
    ))
}

fn configure(out: &mut dyn Write) -> Result<(), String> {
    let mut settings = load()?.unwrap_or_default();
    let token = Password::new()
        .with_prompt("Telegram bot token (leave empty to keep existing)")
        .allow_empty_password(true)
        .interact()
        .map_err(|_| "could not read bot token".to_owned())?;
    if !token.trim().is_empty() {
        settings.bot_token = token.trim().to_owned();
    }
    if settings.bot_token.is_empty() {
        return Err("bot token is required".to_owned());
    }
    settings.chat_id = select_chat(&settings.bot_token, &settings.chat_id, out)?;
    if settings.bot_token.is_empty() || settings.chat_id.is_empty() {
        return Err("bot token and chat ID are required".to_owned());
    }

    let shells = init::available_shell_choices();
    let labels: Vec<_> = shells.iter().map(|(_, label)| *label).collect();
    let defaults: Vec<_> = shells
        .iter()
        .map(|(shell, _)| settings.shells.iter().any(|name| name == shell.token()))
        .collect();
    let selected = if shells.is_empty() {
        Vec::new()
    } else {
        MultiSelect::new()
            .with_prompt("Shells to enable Telegram for wrapped commands (space to select)")
            .items(&labels)
            .defaults(&defaults)
            .interact()
            .map_err(|_| "could not select shells".to_owned())?
    };
    let chosen: Vec<Shell> = selected.iter().map(|index| shells[*index].0).collect();
    let previous: Vec<Shell> = settings
        .shells
        .iter()
        .filter_map(|name| Shell::parse(name))
        .collect();
    let confirmed = Confirm::new()
        .with_prompt("Save settings and update the selected shell profiles? cmd uses AutoRun")
        .default(false)
        .interact()
        .map_err(|_| "could not confirm setup".to_owned())?;
    if !confirmed {
        return Ok(());
    }
    // Keep previously enabled shells recorded until their profile has been updated.
    save(&settings)?;
    for shell in previous
        .iter()
        .copied()
        .filter(|shell| !chosen.contains(shell))
    {
        let profile =
            init::install_telegram_wrappers(shell, false).map_err(|error| error.to_string())?;
        settings.shells.retain(|name| name != shell.token());
        save(&settings)?;
        let _ = writeln!(out, "Telegram disabled in {}", profile.display());
    }
    for shell in chosen {
        let profile =
            init::install_telegram_wrappers(shell, true).map_err(|error| error.to_string())?;
        if !settings.shells.iter().any(|name| name == shell.token()) {
            settings.shells.push(shell.token().to_owned());
        }
        save(&settings)?;
        let _ = writeln!(out, "Telegram enabled in {}", profile.display());
    }
    let _ = writeln!(
        out,
        "Settings saved to {}. Open a new shell to use the wrappers.",
        path()?.display()
    );
    Ok(())
}

pub fn run(interactive: bool, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode {
    if !interactive {
        let _ = writeln!(
            err,
            "devnotify: setup telegram requires an interactive terminal"
        );
        return ExitCode::from(2);
    }
    match configure(out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(err, "devnotify: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extracts_unique_chats_from_updates() {
        let updates = vec![
            json!({"message": {"chat": {"id": 123, "first_name": "Alice"}}}),
            json!({"message": {"chat": {"id": 123, "first_name": "Alice"}}}),
            json!({"channel_post": {"chat": {"id": -456, "title": "Builds"}}}),
            json!({"update_id": 4}),
        ];
        assert_eq!(
            chats_from_updates(&updates),
            vec![
                ("123".to_owned(), "Alice".to_owned()),
                ("-456".to_owned(), "Builds".to_owned()),
            ]
        );
    }
}
