use std::time::Duration;

use devnotify_core::{deliver_native_alert, CompletionEvent, ExecutionStatus, NotifyConfig};

fn main() {
    let mode = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "success".to_owned());
    let (exit_code, excerpt) = match mode.as_str() {
        "failure" | "fail" => (1, Some("error[E0382]: use of moved value".to_owned())),
        _ => (0, None),
    };

    let event = CompletionEvent {
        command: "cargo test --workspace".to_owned(),
        exit_code,
        status: ExecutionStatus::from_exit_code(exit_code),
        duration: Duration::from_millis(4200),
        failure_excerpt: excerpt,
    };

    let report = deliver_native_alert(&event, &NotifyConfig::default());
    if report.has_errors() {
        for warning in report.warnings() {
            eprintln!("delivery warning: {warning}");
        }
    } else {
        println!("Delivered native notification + {mode} chime cleanly.");
    }
}
