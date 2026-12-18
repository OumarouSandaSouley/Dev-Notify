//! Telegram Bot API alert delivery.

use std::time::Duration;

use reqwest::blocking::Client;
use serde_json::{json, Value};

use crate::{AlertPayload, DeliveryResult, NotifierPlugin};

/// Sends alerts to one Telegram chat using a bot.
pub struct TelegramNotifier {
    client: Client,
    token: String,
    chat_id: String,
}

impl TelegramNotifier {
    /// Creates a notifier for the given bot and destination chat.
    pub fn new(token: String, chat_id: String) -> Result<Self, String> {
        if token.trim().is_empty() || chat_id.trim().is_empty() {
            return Err("Telegram bot token and chat ID are required".to_owned());
        }
        let client = Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| "could not initialize Telegram HTTP client".to_owned())?;
        Ok(Self {
            client,
            token,
            chat_id,
        })
    }
}

fn format_alert(alert: &AlertPayload) -> String {
    let status = if alert.status.is_success() {
        "Succeeded"
    } else {
        "Failed"
    };
    let mut message = format!(
        "DevNotify: {status}\n{}\nExit: {} | Duration: {:.1}s",
        alert.command,
        alert.exit_code,
        alert.duration.as_secs_f64()
    );
    if let Some(excerpt) = &alert.failure_excerpt {
        message.push('\n');
        message.push_str(excerpt);
    }
    // Telegram accepts at most 4096 characters per text message.
    message.chars().take(4096).collect()
}

impl NotifierPlugin for TelegramNotifier {
    fn deliver(&self, alert: &AlertPayload) -> DeliveryResult {
        let url = format!("https://api.telegram.org/bot{}/sendMessage", self.token);
        let response = self
            .client
            .post(url)
            .json(&json!({ "chat_id": self.chat_id, "text": format_alert(alert) }))
            .send()
            .map_err(|_| "Telegram request failed (network or timeout)".to_owned())?;
        let status = response.status();
        let body: Value = response
            .json()
            .map_err(|_| "invalid Telegram response".to_owned())?;
        if status.is_success() && body["ok"] == true {
            Ok(())
        } else {
            Err(format!(
                "Telegram rejected the message (HTTP {})",
                status.as_u16()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ExecutionStatus;

    #[test]
    fn formats_and_limits_message() {
        let alert = AlertPayload {
            command: "cargo test".to_owned(),
            exit_code: 1,
            status: ExecutionStatus::Failed,
            duration: Duration::from_secs(2),
            failure_excerpt: Some("é".repeat(5000)),
        };
        let message = format_alert(&alert);
        assert!(message.starts_with("DevNotify: Failed\ncargo test\nExit: 1"));
        assert_eq!(message.chars().count(), 4096);
    }

    #[test]
    fn requires_token_and_chat_id() {
        assert!(TelegramNotifier::new(String::new(), "123".to_owned()).is_err());
        assert!(TelegramNotifier::new("token".to_owned(), String::new()).is_err());
    }
}
