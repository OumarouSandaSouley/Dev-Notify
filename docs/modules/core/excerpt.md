---
title: devnotify-core::excerpt
status: implemented
crate: devnotify-core
module: excerpt
source:
  - crates/devnotify-core/src/excerpt.rs
tests:
  - crates/devnotify-core/src/excerpt.rs
  - crates/devnotify-core/tests/runner.rs
related:
  - OUM-13
last_updated: 2026-12-10
---

# devnotify-core::excerpt

## Responsibility

Retains the most recent clean output lines from a running command so a failure can
be summarized. It handles ANSI stripping, carriage-return overwrites, stream
interleaving, and memory bounds. It does not decide when to display the excerpt.

## Public API

| Item | Kind | Contract |
|---|---|---|
| `FAILURE_EXCERPT_MAX_LINES` | const | `30` |
| `FailureExcerptBuffer` | struct | Thread-safe ring buffer |
| `FailureExcerptBuffer::new` | fn | 30-line capacity |
| `FailureExcerptBuffer::with_max_lines` | fn | Custom capacity |
| `push_chunk` | fn | Feed bytes from a stream |
| `into_excerpt` | fn | Consume and return `Option<String>` |
| `OutputSink for FailureExcerptBuffer` | impl | Lets it be used directly as a sink |

## Behavior

- Two independent line parsers, one per stream, keep partial lines separate.
- Completed lines enter a single shared `VecDeque`; the combined cap is 30.
- `into_excerpt(exit_code)` returns `None` for `exit_code == 0`.
- On non-zero exit it flushes pending partial lines from both parsers, then joins
  retained lines with `\n`. It returns `None` if no line exists.
- The buffer is consumed by `into_excerpt`; subsequent pushes are impossible.

## ANSI state machine

States: `Ground`, `Escape`, `EscapeIntermediate`, `Csi`, `Osc`, `OscEscape`.

- CSI and OSC payloads are discarded until their terminators.
- OSC terminates on `BEL` or `ESC \`.
- `\n` inside CSI/OSC is treated as a line break and re-dispatched.
- Parsing is byte-oriented; multi-byte UTF-8 is preserved. `0x9B` is not treated
  as a CSI introducer; only `ESC [` starts CSI.

## Memory bounds

| Bound | Value |
|---|---|
| Retained lines | 30 (default) |
| Single pending line | 64 KiB |
| Joined excerpt | ~30 × 64 KiB worst case |

Data beyond the pending-line cap is dropped, not truncated with a marker.

## Carriage returns

- A bare `\r` sets `cr_pending`; no line break is emitted.
- The next printable byte clears the current line, implementing progress
  overwrites.
- `\r\n` is treated as a normal newline.
- A trailing `\r` that is never followed by text leaves the line intact.

## Tests

- CSI, OSC hyperlink, and charset sequences, including split chunks.
- `\r` progress overwrite and trailing partial line.
- UTF-8 containing `0x9B` in a continuation byte.
- 50 lines → last 30 retained, across alternating streams.
- Per-stream partial lines do not garble each other.
- Zero exit returns `None` even with output.

## Related docs

- [Failure excerpt feature](../../features/failure-excerpt.md)
- [Runner module](runner.md)
- [Notify module](notify.md)
