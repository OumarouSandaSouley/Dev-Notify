//! Opinionated alert suppression rules (quick successes and focused terminals).

use std::path::PathBuf;
use std::time::Duration;

use crate::audio::{AudioBackend, RodioAudioBackend};
use crate::focus::{FocusDetector, OsFocusDetector, TerminalFocus};
use crate::notify::{
    deliver_alert_with, ensure_cached_icon, CompletionEvent, DeliveryReport,
    NativeNotificationBackend, NotificationBackend,
};
use crate::NotifyConfig;

/// Reason an alert was suppressed by [`evaluate_alert_policy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuppressionReason {
    /// Successful command completed faster than `threshold`.
    QuickSuccess {
        /// Measured command runtime.
        duration: Duration,
        /// Configured minimum duration threshold.
        threshold: Duration,
    },
    /// Terminal hosting the command currently holds OS focus.
    TerminalFocused,
}

/// Outcome of applying noise-suppression rules to a [`CompletionEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertDecision {
    /// Deliver configured desktop and audio notifications.
    Notify,
    /// Suppress desktop and audio notifications for the given reason.
    Suppress(SuppressionReason),
}

impl AlertDecision {
    /// Returns `true` when alerts should be delivered.
    #[must_use]
    pub const fn should_notify(self) -> bool {
        matches!(self, Self::Notify)
    }

    /// Returns the suppression reason when suppressed.
    #[must_use]
    pub const fn suppression_reason(self) -> Option<SuppressionReason> {
        match self {
            Self::Notify => None,
            Self::Suppress(reason) => Some(reason),
        }
    }
}

/// Evaluates whether desktop and audio alerts should fire for `event`.
#[must_use]
pub fn evaluate_alert_policy(
    event: &CompletionEvent,
    config: &NotifyConfig,
    focus: &dyn FocusDetector,
) -> AlertDecision {
    if config.suppress_quick_success
        && event.status.is_success()
        && event.duration < config.min_duration
    {
        return AlertDecision::Suppress(SuppressionReason::QuickSuccess {
            duration: event.duration,
            threshold: config.min_duration,
        });
    }

    if config.suppress_when_focused && focus.terminal_focus() == TerminalFocus::Focused {
        return AlertDecision::Suppress(SuppressionReason::TerminalFocused);
    }

    AlertDecision::Notify
}

/// Applies noise-suppression policy using OS backends and delivers alerts only
/// when [`evaluate_alert_policy`] returns [`AlertDecision::Notify`].
#[must_use]
pub fn deliver_native_alert_with_policy(
    event: &CompletionEvent,
    config: &NotifyConfig,
) -> (AlertDecision, DeliveryReport) {
    deliver_alert_with_policy(
        event,
        config,
        &OsFocusDetector,
        &NativeNotificationBackend,
        &RodioAudioBackend,
        ensure_cached_icon(event.status.is_success()),
    )
}

/// Applies noise-suppression policy with pluggable focus and delivery backends.
#[must_use]
pub fn deliver_alert_with_policy(
    event: &CompletionEvent,
    config: &NotifyConfig,
    focus: &dyn FocusDetector,
    desktop: &dyn NotificationBackend,
    audio: &dyn AudioBackend,
    icon_path: Option<PathBuf>,
) -> (AlertDecision, DeliveryReport) {
    let decision = evaluate_alert_policy(event, config, focus);
    if !decision.should_notify() {
        return (decision, DeliveryReport::default());
    }

    let report = deliver_alert_with(event, config, desktop, audio, icon_path);
    (decision, report)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use crate::audio::ChimeKind;
    use crate::notify::DesktopNotification;
    use crate::ExecutionStatus;

    use super::*;

    struct MockFocus {
        state: TerminalFocus,
        calls: AtomicUsize,
    }

    impl MockFocus {
        fn new(state: TerminalFocus) -> Self {
            Self {
                state,
                calls: AtomicUsize::new(0),
            }
        }
    }

    impl FocusDetector for MockFocus {
        fn terminal_focus(&self) -> TerminalFocus {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.state
        }
    }

    struct RecordingDesktop(Mutex<Vec<DesktopNotification>>);

    impl NotificationBackend for RecordingDesktop {
        fn send(&self, notification: &DesktopNotification) -> Result<(), String> {
            self.0
                .lock()
                .expect("desktop lock")
                .push(notification.clone());
            Ok(())
        }
    }

    struct RecordingAudio(Mutex<Vec<ChimeKind>>);

    impl AudioBackend for RecordingAudio {
        fn play(&self, kind: ChimeKind) -> Result<(), String> {
            self.0.lock().expect("audio lock").push(kind);
            Ok(())
        }
    }

    fn make_event(exit_code: i32, duration: Duration) -> CompletionEvent {
        CompletionEvent {
            command: "cargo test".to_owned(),
            exit_code,
            status: ExecutionStatus::from_exit_code(exit_code),
            duration,
            failure_excerpt: None,
        }
    }

    #[test]
    fn default_config_disables_both_suppression_rules() {
        let config = NotifyConfig::default();
        assert!(!config.suppress_quick_success);
        assert!(!config.suppress_when_focused);

        let focus = MockFocus::new(TerminalFocus::Focused);
        let fast_ok = make_event(0, Duration::from_millis(150));

        let desktop = RecordingDesktop(Mutex::new(Vec::new()));
        let audio = RecordingAudio(Mutex::new(Vec::new()));

        let (decision, report) =
            deliver_alert_with_policy(&fast_ok, &config, &focus, &desktop, &audio, None);
        assert_eq!(decision, AlertDecision::Notify);
        assert!(!report.has_errors());
        assert_eq!(focus.calls.load(Ordering::SeqCst), 0);
        assert_eq!(desktop.0.lock().expect("desktop lock").len(), 1);
        assert_eq!(audio.0.lock().expect("audio lock").len(), 1);
    }

    #[test]
    fn quick_success_duration_boundary_under_3s() {
        let config = NotifyConfig {
            suppress_quick_success: true,
            ..NotifyConfig::default()
        };
        let focus = MockFocus::new(TerminalFocus::Unfocused);

        // Strictly under 3s -> suppressed
        let under = make_event(0, Duration::from_millis(2999));
        let decision = evaluate_alert_policy(&under, &config, &focus);
        assert_eq!(
            decision,
            AlertDecision::Suppress(SuppressionReason::QuickSuccess {
                duration: Duration::from_millis(2999),
                threshold: Duration::from_secs(3),
            })
        );

        // Exactly 3s -> notified
        let at_boundary = make_event(0, Duration::from_millis(3000));
        assert_eq!(
            evaluate_alert_policy(&at_boundary, &config, &focus),
            AlertDecision::Notify
        );

        // Over 3s -> notified
        let over = make_event(0, Duration::from_millis(3001));
        assert_eq!(
            evaluate_alert_policy(&over, &config, &focus),
            AlertDecision::Notify
        );
    }

    #[test]
    fn fast_failures_are_not_suppressed_by_duration() {
        let config = NotifyConfig {
            suppress_quick_success: true,
            ..NotifyConfig::default()
        };
        let focus = MockFocus::new(TerminalFocus::Unfocused);
        let desktop = RecordingDesktop(Mutex::new(Vec::new()));
        let audio = RecordingAudio(Mutex::new(Vec::new()));

        let fast_fail = make_event(1, Duration::from_millis(50));
        let (decision, report) =
            deliver_alert_with_policy(&fast_fail, &config, &focus, &desktop, &audio, None);
        assert_eq!(decision, AlertDecision::Notify);
        assert!(!report.has_errors());
        assert_eq!(desktop.0.lock().expect("desktop lock").len(), 1);
        assert_eq!(
            audio.0.lock().expect("audio lock").as_slice(),
            &[ChimeKind::Failure]
        );
    }

    #[test]
    fn focus_suppression_blocks_both_desktop_and_audio_when_focused() {
        let config = NotifyConfig {
            suppress_when_focused: true,
            ..NotifyConfig::default()
        };

        let focused = MockFocus::new(TerminalFocus::Focused);
        let desktop = RecordingDesktop(Mutex::new(Vec::new()));
        let audio = RecordingAudio(Mutex::new(Vec::new()));

        let long_ok = make_event(0, Duration::from_secs(10));
        let (decision_ok, _) =
            deliver_alert_with_policy(&long_ok, &config, &focused, &desktop, &audio, None);
        assert_eq!(
            decision_ok,
            AlertDecision::Suppress(SuppressionReason::TerminalFocused)
        );

        let fast_fail = make_event(1, Duration::from_millis(100));
        let (decision_fail, _) =
            deliver_alert_with_policy(&fast_fail, &config, &focused, &desktop, &audio, None);
        assert_eq!(
            decision_fail,
            AlertDecision::Suppress(SuppressionReason::TerminalFocused)
        );

        assert!(desktop.0.lock().expect("desktop lock").is_empty());
        assert!(audio.0.lock().expect("audio lock").is_empty());

        // Unfocused and Unknown both allow delivery.
        let unfocused = MockFocus::new(TerminalFocus::Unfocused);
        let (decision_unfocused, _) =
            deliver_alert_with_policy(&long_ok, &config, &unfocused, &desktop, &audio, None);
        assert_eq!(decision_unfocused, AlertDecision::Notify);

        let unknown = MockFocus::new(TerminalFocus::Unknown);
        let (decision_unknown, _) =
            deliver_alert_with_policy(&fast_fail, &config, &unknown, &desktop, &audio, None);
        assert_eq!(decision_unknown, AlertDecision::Notify);

        assert_eq!(desktop.0.lock().expect("desktop lock").len(), 2);
        assert_eq!(audio.0.lock().expect("audio lock").len(), 2);
    }
}
