---
title: Audio alerts
status: implemented
surface: cli
source:
  - crates/devnotify-core/src/audio.rs
  - crates/devnotify-core/src/notify.rs
tests:
  - crates/devnotify-core/src/audio.rs
  - crates/devnotify-core/src/notify.rs
related:
  - OUM-14
  - OUM-21
last_updated: 2026-12-10
---

# Audio alerts

## Purpose

Play a short, discreet chime on command completion so you can look away from the
terminal without missing the result.

## Behavior

- Success and failure use different chimes.
- Chimes are synthesized in memory at 48 kHz mono `f32`; no audio files are read.
- Playback uses `rodio` with the default output device, in-process.
- Desktop and audio delivery run in parallel.
- `--no-sound` skips the audio channel.
- Playback errors (no device, backend failure) are reported as warnings and never
  fail the command.

## Chime design

| Kind | Notes | Character |
|---|---|---|
| Success | E5 `659.25 Hz`, then B5 `987.77 Hz` | Bright ascending perfect fifth |
| Failure | E4 `329.63 Hz`, then C4 `261.63 Hz` | Calm descending major third |

Shared synthesis parameters:

| Parameter | Value |
|---|---|
| Sample rate | `48_000 Hz` |
| Channels | Mono |
| Peak gain | `0.22` |
| Attack | 8 ms raised-cosine (click-free) |
| Harmonic | Second harmonic at `0.16` amplitude, faster decay |
| Tail fade | 8 ms linear fade to zero |

The success chime is roughly 350 ms; the failure chime is roughly 380 ms,
including the overlap of the two tones.

## Invariants asserted by tests

- Buffer is non-empty and longer than a quarter second.
- Every sample is finite and within `[-1.0, 1.0]`.
- First sample is near zero and last sample is near zero.
- Peak is audible (`> 0.05`) but discreet (`<= 0.22 * 1.25`).
- Success and failure buffers are not equal.

## Limitations

- No volume control or device selection.
- No fallback to a system sound; failure to open the default sink is only a warning.
- Playback blocks the audio thread until the chime ends, which is fine because it
  is scoped and runs in parallel with the toast.
- WAV files in `assets/` are not used.

## Related docs

- [Audio module](../modules/core/audio.md)
- [Desktop notifications](desktop-notifications.md)
- [Notify module](../modules/core/notify.md)
