---
title: Desktop notifications
status: implemented
surface: cli
source:
  - crates/devnotify-core/src/notify.rs
  - crates/devnotify-core/src/lib.rs
tests:
  - crates/devnotify-core/src/notify.rs
related:
  - OUM-14
  - OUM-21
last_updated: 2026-12-10
---

# Desktop notifications

## Purpose

Show a native OS toast when a wrapped command finishes, with a clear success or
failure signal and the most useful failure line.

## Payload

`build_desktop_notification` derives the payload from `CompletionEvent` and
`NotifyConfig`:

| Part | Success | Failure |
|---|---|---|
| Title | `success_title` (`"Command succeeded"`) | `failure_title` (`"Command failed"`) |
| Subtitle | `Finished in <duration>` | `Failed in <duration> (exit <code>)` |
| Body | Command label, truncated to 160 chars | Command label, then the last non-empty excerpt line truncated to 180 chars |
| Icon | `success.png` | `failure.png` |

If a failed run has no excerpt, the body is just the command label.

Duration formatting:

| Range | Format |
|---|---|
| `< 1s` | `123ms` |
| `< 60s` | `1.2s` (one decimal) |
| `>= 60s` | `2m 5s` |

The command label is argv joined by spaces; long labels end with `...`.

## Platform backends

### Windows

Uses `tauri-winrt-notification`:

- Toast duration: short.
- Sound: none from the toast; audio is handled separately.
- App ID: `dev.devnotify.cli` when the Start Menu shortcut exists, otherwise the
  PowerShell app ID.
- Icon: attached with square crop and the name `devnotify`.

The shortcut check is:

```text
%APPDATA%\Microsoft\Windows\Start Menu\Programs\devnotify.lnk
```

Without it, Windows labels the toast with the PowerShell identity. See
[Assets](../architecture/assets.md).

### macOS and Linux

Uses `notify-rust`:

- `summary` = title, `body` = body, `appname` = `devnotify`.
- `subtitle` set when present.
- Image path set when the icon cache is available.
- On Linux (not macOS) the image is also set as the icon.

## Delivery model

- Desktop and audio run in parallel scoped threads.
- Each channel returns `Result<(), String>`; errors are collected in
  `DeliveryReport`.
- A channel panic becomes an error string.
- Errors never fail the command; the CLI prints each as a warning.
- `--no-desktop` skips the desktop channel entirely.

## Icon cache

Embedded PNGs are written to:

```text
<temp>/devnotify/success.png
<temp>/devnotify/failure.png
```

The file is rewritten when its size differs from the embedded bytes. Failure to
create or write the cache is ignored and the notification is sent without an
image.

## Not supported

- Click actions, buttons, or callbacks.
- Notification categories or grouping.
- Rate limiting or deduplication.
- User-configurable icons (branding assets are intentionally fixed).
- A CLI flag to install the Windows shortcut.

## Related docs

- [Notify module](../modules/core/notify.md)
- [Audio alerts](audio-alerts.md)
- [Alert policy](alert-policy.md)
- [Assets](../architecture/assets.md)
