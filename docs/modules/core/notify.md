---
title: devnotify-core::notify
status: implemented
crate: devnotify-core
module: notify
source:
  - crates/devnotify-core/src/notify.rs
tests:
  - crates/devnotify-core/src/notify.rs
related:
  - OUM-14
  - OUM-21
last_updated: 2026-12-10
---

# devnotify-core::notify

## Responsibility

Builds the platform-neutral notification payload, sends it through the native
backend, and coordinates parallel desktop + audio delivery. Policy decisions live
in `rules.rs`, not here.

## Public API

| Item | Kind | Contract |
|---|---|---|
| `CompletionEvent` | struct | Command, exit code, status, duration, optional excerpt |
| `CompletionEvent::from_run_result` | fn | Clone-free conversion from `RunResult` |
| `DesktopNotification` | struct | Title, subtitle, body, success flag, optional image |
| `NotificationBackend` | trait | `send(&DesktopNotification) -> Result<(), String>` |
| `NativeNotificationBackend` | struct | OS toast implementation |
| `DeliveryReport` | struct | `desktop_error`, `audio_error`, `has_errors`, `warnings` |
| `build_desktop_notification` | fn | Pure payload construction |
| `deliver_native_alert` | fn | Native backend + rodio, no policy |
| `deliver_alert_with` | fn | Injectable backends, no policy |

`ensure_cached_icon` is crate-visible and writes the embedded PNGs to temp.

## Payload rules

- Title: `success_title` or `failure_title`.
- Subtitle: `Finished in …` or `Failed in … (exit N)`.
- Body: command label capped at 160 chars; on failure append the last non-empty
  excerpt line capped at 180 chars.
- Truncation appends `...` only when characters were dropped.
- Duration: `<1s` → ms, `<60s` → one decimal, otherwise `Nm Ss`.
- `is_success` mirrors `ExecutionStatus`.
- `image_path` is passed in by the caller.

## Delivery model

```text
deliver_alert_with(event, config, desktop, audio, icon)
  ├─ build payload if config.desktop
  ├─ choose ChimeKind if config.sound
  └─ thread::scope
       ├─ desktop.send(payload)
       └─ audio.play(kind)
```

- Both channels run concurrently.
- A disabled channel is not spawned.
- A panic becomes `"… thread panicked"`.
- Errors are isolated per channel and never propagated as failure.

## Platform backends

| Target | Crate | Behavior |
|---|---|---|
| Windows | `tauri-winrt-notification` | Short toast, no toast sound, app ID and icon as described in the feature doc |
| macOS/Linux | `notify-rust` | Summary/body/appname, optional subtitle and image |

On Windows the app ID is `dev.devnotify.cli` only when the Start Menu shortcut
exists; otherwise the PowerShell app ID is used.

## Icon cache

- Embeds `crates/devnotify-core/assets/success.png` and `failure.png`.
- Writes to `<temp>/devnotify/<name>` when the size differs.
- Returns `None` on any filesystem failure; notification still proceeds.

## Tests

With mock backends:

- Success notification fields and success chime.
- Failure body includes last excerpt line and failure chime.
- Desktop and audio failures are captured independently and non-fatally.
- Disabled flags skip both channels.

Native delivery is not tested.

## Related docs

- [Desktop notifications](../../features/desktop-notifications.md)
- [Audio alerts](../../features/audio-alerts.md)
- [Rules module](rules.md)
- [Assets](../../architecture/assets.md)
