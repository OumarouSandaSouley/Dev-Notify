use std::sync::Mutex;
use std::time::Duration;

use devnotify_core::{
    AlertPayload, CompletionEvent, DeliveryResult, ExecutionStatus, NotifierPlugin,
};

struct TestPlugin {
    received: Mutex<Vec<AlertPayload>>,
    fail: bool,
}

impl NotifierPlugin for TestPlugin {
    fn deliver(&self, alert: &AlertPayload) -> DeliveryResult {
        self.received.lock().unwrap().push(alert.clone());
        if self.fail {
            Err("delivery failed".to_owned())
        } else {
            Ok(())
        }
    }
}

fn sample_alert() -> AlertPayload {
    let event = CompletionEvent {
        command: "cargo test".to_owned(),
        exit_code: 1,
        status: ExecutionStatus::Failed,
        duration: Duration::from_secs(4),
        failure_excerpt: Some("test failed".to_owned()),
    };
    let alert = AlertPayload::from(&event);
    assert_eq!(alert.command, event.command);
    assert_eq!(alert.exit_code, event.exit_code);
    assert_eq!(alert.status, event.status);
    assert_eq!(alert.duration, event.duration);
    assert_eq!(alert.failure_excerpt, event.failure_excerpt);
    alert
}

#[test]
fn plugin_receives_alert_and_reports_success() {
    let plugin = TestPlugin {
        received: Mutex::new(Vec::new()),
        fail: false,
    };
    let alert = sample_alert();
    let notifier: &dyn NotifierPlugin = &plugin;
    assert_eq!(notifier.deliver(&alert), Ok(()));
    assert_eq!(*plugin.received.lock().unwrap(), vec![alert]);
}

#[test]
fn plugin_reports_delivery_failure() {
    let plugin = TestPlugin {
        received: Mutex::new(Vec::new()),
        fail: true,
    };
    let alert = sample_alert();
    assert_eq!(plugin.deliver(&alert), Err("delivery failed".to_owned()));
    assert_eq!(*plugin.received.lock().unwrap(), vec![alert]);
}
