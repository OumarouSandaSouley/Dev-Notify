---
title: Failure excerpt
status: implemented
surface: cli+library
source:
  - crates/devnotify-core/src/excerpt.rs
  - crates/devnotify-core/src/runner.rs
  - crates/devnotify-core/src/notify.rs
tests:
  - crates/devnotify-core/src/excerpt.rs
  - crates/devnotify-core/tests/runner.rs
related:
  - OUM-13
last_updated: 2026-12-10
---

# Failure excerpt

## Purpose

When a command fails, keep the last few clean output lines so the notification
and the history record say *why* it failed, not just that it did.

## Behavior

- The runner tees both stdout and stderr into a `FailureExcerptBuffer` as chunks
  arrive.
- The buffer retains at most **30 completed lines across both streams combined**
  (`FAILURE_EXCERPT_MAX_LINES`).
- ANSI escape sequences are stripped while parsing, not after joining, so
  split escape sequences across chunks are handled.
- Carriage-return progress overwrites are collapsed to the final text of the line.
- On completion, only a **non-zero exit code** yields an excerpt.
- If no line was recorded, the result is `None`.
- The trailing partial line is flushed before joining.
- Lines are joined with `\n`; output is UTF-8 lossy for invalid bytes.

## Supported control sequences

| Sequence | Handling |
|---|---|
| CSI (`ESC [ … final`) | Dropped |
| OSC (`ESC ] … BEL` or `ESC \`) | Dropped |
| Charset/intermediate escapes (`ESC ( B`, `ESC ( 0`) | Dropped |
| `\r\n` | Treated as a line break |
| Bare `\r` | Starts a replacement line; earlier text is discarded when more text arrives |
| `\n` | Completes the current line |

## Limits

- One unterminated line is capped at 64 KiB to bound memory.
- Only the last 30 lines survive; earlier lines are evicted in FIFO order.
- Ordering is the order in which lines **complete**, not the original byte
  interleaving across streams.
- No timestamps or stream labels are attached to excerpt lines.

## Consumers

| Consumer | Use |
|---|---|
| Notification body | Last non-empty excerpt line, truncated to 180 chars |
| SQLite history | Full excerpt stored in `failure_excerpt` |
| `devnotify history` | Not displayed today |

## Examples

Raw output:

```text
\x1b[31merror:\x1b[0m build failed
progress 10%\rprogress 100%
```

Stored excerpt:

```text
error: build failed
progress 100%
```

## Related docs

- [Excerpt module](../modules/core/excerpt.md)
- [Runner module](../modules/core/runner.md)
- [Desktop notifications](desktop-notifications.md)
- [Execution history](execution-history.md)
