---
title: devnotify-core::rules
status: implemented
crate: devnotify-core
module: rules
source:
  - crates/devnotify-core/src/rules.rs
tests:
  - crates/devnotify-core/src/rules.rs
related:
  - OUM-16
last_updated: 2026-12-10
---

# devnotify-core::rules

## Responsibility

Applies noise-suppression policy to a `CompletionEvent` and optionally delivers
alerts when the decision allows it. It does not build payloads or play audio
directly; it composes `notify`, `audio`, and `focus`.

## Public API

| Item | Kind | Contract |
|---|---|---|
| `SuppressionReason` | enum | `QuickSuccess { duration, threshold }` or `TerminalFocused` |
| `AlertDecision` | enum | `Notify` or `Suppress(reason)` |
| `AlertDecision::should_notify` | const fn | `true` only for `Notify` |
| `AlertDecision::suppression_reason` | const fn | Reason when suppressed |
| `evaluate_alert_policy` | fn | Pure decision with injectable focus |
| `deliver_native_alert_with_policy` | fn | OS focus + native backends |
| `deliver_alert_with_policy` | fn | Fully injectable delivery |

## Decision order

```text
if suppress_quick_success && success && duration < min_duration:
    Suppress(QuickSuccess)
else if suppress_when_focused && focus == Focused:
    Suppress(TerminalFocused)
else:
    Notify
```

- Strict `<` on duration; equality notifies.
- Failures bypass the duration rule.
- `Unknown` focus is not suppression.
- When both apply, `QuickSuccess` is returned because it is checked first.

## Delivery

`deliver_alert_with_policy`:

1. Evaluates the policy.
2. On suppression, returns `(decision, DeliveryReport::default())` without
   touching any backend.
3. On notify, calls `notify::deliver_alert_with` and returns its report.

`deliver_native_alert_with_policy` wires `OsFocusDetector`,
`NativeNotificationBackend`, `RodioAudioBackend`, and the cached icon.

## Defaults

Both rules are disabled in `NotifyConfig::default()`. The focus detector is not
called at all unless `suppress_when_focused` is true, which a test asserts by
counting calls.

## Tests

- Default config delivers and never calls the focus detector.
- 2999 ms suppressed, 3000 ms and 3001 ms notified (3s threshold).
- A 50 ms failure is not duration-suppressed.
- Focused terminal suppresses both channels; unfocused and unknown deliver.
- Suppressed runs send nothing and report no errors.

## Related docs

- [Alert policy feature](../../features/alert-policy.md)
- [Focus module](focus.md)
- [Notify module](notify.md)
- [Configuration](../../features/configuration.md)
