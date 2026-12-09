//! Cross-platform native desktop notifications and alert delivery orchestration.

use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use crate::audio::{AudioBackend, ChimeKind, RodioAudioBackend};
use crate::runner::RunResult;
use crate::{ExecutionStatus, NotifyConfig};

const BUNDLED_SUCCESS_ICON_PNG: &[u8] = include_bytes!("../../../assets/success.png");
const BUNDLED_FAILURE_ICON_PNG: &[u8] = include_bytes!("../../../assets/failure.png");

#[cfg(target_os = "windows")]
const WINDOWS_APP_ID: &str = "dev.devnotify.cli";

/// Completion event metadata used to format and dispatch alerts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionEvent {
    /// Human-readable command label.
    pub command: String,
    /// Process exit code.
    pub exit_code: i32,
    /// Normalized success or failure classification.
    pub status: ExecutionStatus,
    /// Monotonic runtime of the command.
    pub duration: Duration,
    /// Optional ANSI-stripped failure excerpt from the last output lines.
    pub failure_excerpt: Option<String>,
}

impl CompletionEvent {
    /// Builds a [`CompletionEvent`] from a completed [`RunResult`].
    #[must_use]
    pub fn from_run_result(command: impl Into<String>, result: &RunResult) -> Self {
        Self {
            command: command.into(),
            exit_code: result.exit_code,
            status: result.status,
            duration: result.duration,
            failure_excerpt: result.failure_excerpt.clone(),
        }
    }
}

/// Platform-neutral desktop notification payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopNotification {
    /// Primary notification title.
    pub title: String,
    /// Secondary subtitle / summary line.
    pub subtitle: Option<String>,
    /// Notification body text.
    pub body: String,
    /// Whether the event represents a successful completion.
    pub is_success: bool,
    /// Optional local filesystem path to an icon image.
    pub image_path: Option<PathBuf>,
}

/// Pluggable desktop notification backend.
pub trait NotificationBackend: Send + Sync {
    /// Displays a desktop notification, returning an error message on failure.
    fn send(&self, notification: &DesktopNotification) -> Result<(), String>;
}

/// Cross-platform native desktop notification backend powered by `notify-rust`.
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeNotificationBackend;

impl NotificationBackend for NativeNotificationBackend {
    fn send(&self, notification: &DesktopNotification) -> Result<(), String> {
        send_platform_notification(notification)
    }
}

#[cfg(target_os = "windows")]
fn send_platform_notification(notification: &DesktopNotification) -> Result<(), String> {
    use tauri_winrt_notification::{Duration as WinDuration, IconCrop, Toast};

    let app_id = if windows_shortcut_installed() {
        WINDOWS_APP_ID
    } else {
        Toast::POWERSHELL_APP_ID
    };

    let mut toast = Toast::new(app_id)
        .title(&notification.title)
        .text1(notification.subtitle.as_deref().unwrap_or(""))
        .text2(&notification.body)
        .duration(WinDuration::Short)
        .sound(None);

    if let Some(path) = &notification.image_path {
        toast = toast.icon(path, IconCrop::Square, "devnotify");
    }

    toast
        .show()
        .map_err(|err| format!("failed to show desktop notification: {err}"))
}

#[cfg(not(target_os = "windows"))]
fn send_platform_notification(notification: &DesktopNotification) -> Result<(), String> {
    let mut msg = notify_rust::Notification::new();
    msg.summary(&notification.title)
        .body(&notification.body)
        .appname("devnotify");

    if let Some(subtitle) = &notification.subtitle {
        msg.subtitle(subtitle);
    }

    if let Some(path) = &notification.image_path {
        let path_str = path.to_string_lossy();
        msg.image_path(&path_str);
        #[cfg(all(unix, not(target_os = "macos")))]
        msg.icon(&path_str);
    }

    msg.show()
        .map(|_| ())
        .map_err(|err| format!("failed to show desktop notification: {err}"))
}

/// Best-effort outcome of delivering completion alerts.
///
/// Delivery errors never mutate or fail the underlying command result.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeliveryReport {
    /// Error encountered while showing the desktop notification, if any.
    pub desktop_error: Option<String>,
    /// Error encountered while playing the audio chime, if any.
    pub audio_error: Option<String>,
}

impl DeliveryReport {
    /// Returns `true` if either desktop or audio delivery reported an error.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.desktop_error.is_some() || self.audio_error.is_some()
    }

    /// Returns human-readable warning messages for any failed delivery channels.
    #[must_use]
    pub fn warnings(&self) -> Vec<&str> {
        let mut list = Vec::new();
        if let Some(err) = &self.desktop_error {
            list.push(err.as_str());
        }
        if let Some(err) = &self.audio_error {
            list.push(err.as_str());
        }
        list
    }
}

/// Formats a [`DesktopNotification`] from a [`CompletionEvent`] and [`NotifyConfig`].
#[must_use]
pub fn build_desktop_notification(
    event: &CompletionEvent,
    config: &NotifyConfig,
    image_path: Option<PathBuf>,
) -> DesktopNotification {
    let is_success = event.status.is_success();
    let title = if is_success {
        config.success_title.clone()
    } else {
        config.failure_title.clone()
    };

    let elapsed = format_duration(event.duration);
    let subtitle = if is_success {
        Some(format!("Finished in {elapsed}"))
    } else {
        Some(format!("Failed in {elapsed} (exit {})", event.exit_code))
    };

    let command_summary = truncate_text(&event.command, 160);
    let body = if !is_success {
        match last_non_empty_line(event.failure_excerpt.as_deref()) {
            Some(line) => format!("{command_summary}\n{}", truncate_text(line, 180)),
            None => command_summary,
        }
    } else {
        command_summary
    };

    DesktopNotification {
        title,
        subtitle,
        body,
        is_success,
        image_path,
    }
}

/// Dispatches native desktop notifications and discreet audio for `event` using
/// the default OS backends. Delivery failures are captured in [`DeliveryReport`]
/// and never fail the command.
#[must_use]
pub fn deliver_native_alert(event: &CompletionEvent, config: &NotifyConfig) -> DeliveryReport {
    deliver_alert_with(
        event,
        config,
        &NativeNotificationBackend,
        &RodioAudioBackend,
        ensure_cached_icon(event.status.is_success()),
    )
}

/// Dispatches desktop and audio alerts through the supplied backends.
#[must_use]
pub fn deliver_alert_with(
    event: &CompletionEvent,
    config: &NotifyConfig,
    desktop: &dyn NotificationBackend,
    audio: &dyn AudioBackend,
    icon_path: Option<PathBuf>,
) -> DeliveryReport {
    let notification = config
        .desktop
        .then(|| build_desktop_notification(event, config, icon_path));
    let chime = config.sound.then_some(if event.status.is_success() {
        ChimeKind::Success
    } else {
        ChimeKind::Failure
    });

    thread::scope(|scope| {
        let desktop_handle = notification
            .as_ref()
            .map(|payload| scope.spawn(move || desktop.send(payload)));
        let audio_handle = chime.map(|kind| scope.spawn(move || audio.play(kind)));

        let desktop_error = join_delivery(desktop_handle, "desktop notification thread panicked");
        let audio_error = join_delivery(audio_handle, "audio playback thread panicked");

        DeliveryReport {
            desktop_error,
            audio_error,
        }
    })
}

fn join_delivery(
    handle: Option<thread::ScopedJoinHandle<'_, Result<(), String>>>,
    panic_msg: &str,
) -> Option<String> {
    let handle = handle?;
    match handle.join() {
        Ok(Ok(())) => None,
        Ok(Err(err)) => Some(err),
        Err(_) => Some(panic_msg.to_owned()),
    }
}

fn format_duration(duration: Duration) -> String {
    let secs = duration.as_secs_f64();
    if secs < 1.0 {
        format!("{}ms", duration.as_millis())
    } else if secs < 60.0 {
        format!("{secs:.1}s")
    } else {
        let mins = duration.as_secs() / 60;
        let rem = duration.as_secs() % 60;
        format!("{mins}m {rem}s")
    }
}

fn last_non_empty_line(excerpt: Option<&str>) -> Option<&str> {
    excerpt?
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}

pub(crate) fn ensure_cached_icon(is_success: bool) -> Option<PathBuf> {
    let (file_name, bytes) = if is_success {
        ("success.png", BUNDLED_SUCCESS_ICON_PNG)
    } else {
        ("failure.png", BUNDLED_FAILURE_ICON_PNG)
    };
    let dir = std::env::temp_dir().join("devnotify");
    let icon_path = dir.join(file_name);
    if fs::metadata(&icon_path)
        .map(|m| m.len() == bytes.len() as u64)
        .unwrap_or(false)
    {
        return Some(icon_path);
    }
    fs::create_dir_all(&dir).ok()?;
    fs::write(&icon_path, bytes).ok()?;
    Some(icon_path)
}

#[cfg(target_os = "windows")]
fn windows_shortcut_installed() -> bool {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|app_data| {
            app_data
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("devnotify.lnk")
                .exists()
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    struct MockDesktop {
        sent: Mutex<Vec<DesktopNotification>>,
        fail_with: Option<&'static str>,
    }

    impl NotificationBackend for MockDesktop {
        fn send(&self, notification: &DesktopNotification) -> Result<(), String> {
            self.sent
                .lock()
                .expect("sent lock")
                .push(notification.clone());
            match self.fail_with {
                Some(err) => Err(err.to_owned()),
                None => Ok(()),
            }
        }
    }

    struct MockAudio {
        played: Mutex<Vec<ChimeKind>>,
        fail_with: Option<&'static str>,
    }

    impl AudioBackend for MockAudio {
        fn play(&self, kind: ChimeKind) -> Result<(), String> {
            self.played.lock().expect("played lock").push(kind);
            match self.fail_with {
                Some(err) => Err(err.to_owned()),
                None => Ok(()),
            }
        }
    }

    fn sample_event(exit_code: i32, excerpt: Option<&str>) -> CompletionEvent {
        CompletionEvent {
            command: "cargo test --workspace".to_owned(),
            exit_code,
            status: ExecutionStatus::from_exit_code(exit_code),
            duration: Duration::from_millis(2450),
            failure_excerpt: excerpt.map(str::to_owned),
        }
    }

    #[test]
    fn delivers_success_notification_and_chime() {
        let desktop = MockDesktop {
            sent: Mutex::new(Vec::new()),
            fail_with: None,
        };
        let audio = MockAudio {
            played: Mutex::new(Vec::new()),
            fail_with: None,
        };
        let config = NotifyConfig::default();
        let event = sample_event(0, None);

        let report = deliver_alert_with(&event, &config, &desktop, &audio, None);
        assert!(!report.has_errors());

        let sent = desktop.sent.lock().expect("sent lock");
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].title, "Command succeeded");
        assert_eq!(sent[0].subtitle.as_deref(), Some("Finished in 2.5s"));
        assert_eq!(sent[0].body, "cargo test --workspace");
        assert!(sent[0].is_success);

        let played = audio.played.lock().expect("played lock");
        assert_eq!(played.as_slice(), &[ChimeKind::Success]);
    }

    #[test]
    fn delivers_failure_notification_with_last_excerpt_line() {
        let desktop = MockDesktop {
            sent: Mutex::new(Vec::new()),
            fail_with: None,
        };
        let audio = MockAudio {
            played: Mutex::new(Vec::new()),
            fail_with: None,
        };
        let config = NotifyConfig::default();
        let event = sample_event(1, Some("compiling...\nerror[E0382]: use of moved value\n"));

        let report = deliver_alert_with(&event, &config, &desktop, &audio, None);
        assert!(!report.has_errors());

        let sent = desktop.sent.lock().expect("sent lock");
        assert_eq!(sent[0].title, "Command failed");
        assert_eq!(sent[0].subtitle.as_deref(), Some("Failed in 2.5s (exit 1)"));
        assert_eq!(
            sent[0].body,
            "cargo test --workspace\nerror[E0382]: use of moved value"
        );
        assert!(!sent[0].is_success);

        let played = audio.played.lock().expect("played lock");
        assert_eq!(played.as_slice(), &[ChimeKind::Failure]);
    }

    #[test]
    fn delivery_failures_are_isolated_and_non_fatal() {
        let desktop = MockDesktop {
            sent: Mutex::new(Vec::new()),
            fail_with: Some("dbus unavailable"),
        };
        let audio = MockAudio {
            played: Mutex::new(Vec::new()),
            fail_with: Some("no audio device"),
        };
        let config = NotifyConfig::default();
        let event = sample_event(0, None);

        let report = deliver_alert_with(&event, &config, &desktop, &audio, None);
        assert!(report.has_errors());
        assert_eq!(report.desktop_error.as_deref(), Some("dbus unavailable"));
        assert_eq!(report.audio_error.as_deref(), Some("no audio device"));
        assert_eq!(report.warnings().len(), 2);
        assert_eq!(desktop.sent.lock().expect("sent lock").len(), 1);
        assert_eq!(audio.played.lock().expect("played lock").len(), 1);
    }

    #[test]
    fn respects_disabled_desktop_and_sound_flags() {
        let desktop = MockDesktop {
            sent: Mutex::new(Vec::new()),
            fail_with: Some("should not run"),
        };
        let audio = MockAudio {
            played: Mutex::new(Vec::new()),
            fail_with: Some("should not run"),
        };
        let config = NotifyConfig {
            desktop: false,
            sound: false,
            ..NotifyConfig::default()
        };

        let report = deliver_alert_with(&sample_event(0, None), &config, &desktop, &audio, None);
        assert!(!report.has_errors());
        assert!(desktop.sent.lock().expect("sent lock").is_empty());
        assert!(audio.played.lock().expect("played lock").is_empty());
    }
}
