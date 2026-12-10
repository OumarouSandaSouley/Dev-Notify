---
title: Assets
status: partial
source:
  - assets/
  - crates/devnotify-core/src/notify.rs
  - crates/devnotify-core/src/audio.rs
tests:
  - crates/devnotify-core/src/notify.rs
  - crates/devnotify-core/src/audio.rs
related:
  - OUM-14
  - OUM-21
last_updated: 2026-12-10
---

# Assets

Everything in `assets/` is compiled into or referenced by the project. Some files
are inherited from an earlier implementation and are currently unused.

| File | Used by | Status |
|---|---|---|
| `success.png` | `notify.rs` via `include_bytes!`, written to temp and attached to notifications | Active |
| `failure.png` | `notify.rs` via `include_bytes!`, written to temp and attached to notifications | Active |
| `icon.png` | README logo; not referenced by Rust code | Reference only |
| `icon.ico` | Intended for the Windows shortcut icon | Unused by the CLI |
| `success.wav` | Not referenced by Rust code; chimes are synthesized | Unused |
| `failure.wav` | Not referenced by Rust code; chimes are synthesized | Unused |
| `install-shortcut.ps1` | Standalone helper that creates a Start Menu shortcut with an AppUserModelID | Manual only |

## Icons

`notify.rs` embeds `success.png` and `failure.png` at compile time and caches them
under the OS temp directory:

```text
<temp>/devnotify/success.png
<temp>/devnotify/failure.png
```

The cached file is rewritten when its size does not match the embedded bytes.
If the directory or file cannot be written, notifications are sent without an
image; this is not an error.

## Audio files

`success.wav` and `failure.wav` are leftovers. `audio.rs` synthesizes both chimes
at 48 kHz in memory and plays them with `rodio`. Do not wire the WAV files back in
without updating the audio spec and tests.

## Windows shortcut helper

`install-shortcut.ps1` creates a `.lnk` with the `dev.devnotify.cli`
AppUserModelID so Windows attributes toasts to devnotify. The CLI detects the
shortcut by checking:

```text
%APPDATA%\Microsoft\Windows\Start Menu\Programs\devnotify.lnk
```

If present, toasts use `dev.devnotify.cli`; otherwise they use the PowerShell app
ID. There is no `devnotify --install-shortcut` flag in the Rust CLI yet.

The script is parameterized: `-ShortcutPath`, `-TargetPath`, `-IconPath`, and
`-AppId`. It must be run manually.

## Adding an asset

1. Confirm it is loaded with `include_bytes!` or referenced by a build script.
2. Document it in this table with its consumer.
3. Add or update a test if the asset affects behavior.
4. Remove obsolete files rather than leaving them undocumented.
