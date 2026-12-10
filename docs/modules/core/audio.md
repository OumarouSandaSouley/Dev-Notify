---
title: devnotify-core::audio
status: implemented
crate: devnotify-core
module: audio
source:
  - crates/devnotify-core/src/audio.rs
tests:
  - crates/devnotify-core/src/audio.rs
related:
  - OUM-14
  - OUM-21
last_updated: 2026-12-10
---

# devnotify-core::audio

## Responsibility

Synthesizes and plays the two completion chimes. It does not decide whether sound
is enabled; `notify.rs` and the policy layer own that.

## Public API

| Item | Kind | Contract |
|---|---|---|
| `ChimeKind` | enum | `Success`, `Failure` |
| `AudioBackend` | trait | `play(&self, kind) -> Result<(), String>` |
| `RodioAudioBackend` | struct | Default in-process playback |
| `synthesize_chime` | fn | Returns mono `f32` samples at 48 kHz |
| `chime_sample_rate` | const fn | Returns `48_000` |

## Synthesis

Each chime is a mix of two `ToneSpec`s:

| Kind | Tone 1 | Tone 2 |
|---|---|---|
| Success | 659.25 Hz (E5), 170 ms, decay 16 | 987.77 Hz (B5), starts 85 ms, 265 ms, decay 12 |
| Failure | 329.63 Hz (E4), 180 ms, decay 14 | 261.63 Hz (C4), starts 95 ms, 285 ms, decay 11 |

Per sample:

```text
attack  = min(t / 0.008, 1)
smooth  = 0.5 - 0.5 * cos(pi * attack)
env     = smooth * exp(-decay * t)
sample += env * (sin(2πft) + 0.16 * sin(2π(2f)t) * exp(-1.8 * decay * t))
```

After mixing:

- 8 ms linear tail fade to zero.
- Global gain `0.22`, clamped to `[-1, 1]`.
- Buffer length is the maximum `start + duration` across tones, rounded up.

## Playback

`RodioAudioBackend::play`:

1. Opens the default output sink (`DeviceSinkBuilder::open_default_sink`).
2. Disables rodio logging on drop.
3. Creates a `Player` on the sink mixer.
4. Appends a one-channel `SamplesBuffer` at 48 kHz.
5. Blocks until playback ends.

Any failure opening the device becomes an error string such as
`failed to open audio output: …`; it never panics.

## Threading and lifetime

Playback is synchronous and blocking. `notify.rs` calls it from a scoped thread so
desktop delivery is not delayed.

## Tests

- Non-empty, longer than 250 ms.
- All samples finite and in range.
- Starts and ends near zero (click-free).
- Discreet peak above `0.05` and at most `0.275`.
- Success and failure buffers differ.

Real audio output is not tested.

## Related docs

- [Audio alerts feature](../../features/audio-alerts.md)
- [Notify module](notify.md)
- [Assets](../../architecture/assets.md)
