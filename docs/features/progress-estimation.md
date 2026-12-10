---
title: Progress estimation
status: library-only
surface: library
source:
  - crates/devnotify-core/src/estimate.rs
  - crates/devnotify-core/src/storage.rs
tests:
  - crates/devnotify-core/src/estimate.rs
related:
  - OUM-18
last_updated: 2026-12-10
---

# Progress estimation

## Purpose

Estimate how far along an in-flight command is, based on how long the same
command took before, and flag when it is running unusually slow.

## Current state

Implemented and unit-tested in `devnotify-core`, but **not wired into the CLI**.
Nothing calls `compute_baseline` or `estimate_progress` outside tests. There is no
progress display, no ETA in notifications, and no slowdown alert.

## Baseline

`compute_baseline(records)` turns historical `ExecutionRecord`s into a
`DurationBaseline`:

| Field | Definition |
|---|---|
| `sample_count` | Number of records |
| `median_ms` | Middle value, or average of the two middle values |
| `mean_ms` | Arithmetic mean, truncated to `u64` |
| `p90_ms` | Value at index `(n - 1) * 90 / 100` after sorting |

Return value:

- `None` when the slice is empty.
- No filtering by command is done inside the function; callers are expected to
  pass records for the command they care about (`recent_for_command`).

## Estimate

`estimate_progress(elapsed, baseline)` returns `ProgressEstimate`:

| Field | Definition |
|---|---|
| `elapsed_ms` | Elapsed time in milliseconds |
| `expected_ms` | Baseline median |
| `percent` | `min(elapsed * 100 / median, 99)` |
| `is_slowdown` | `elapsed_ms > max(p90_ms, median_ms * 1.5)` |

Rules:

- `None` when baseline is `None` or `median_ms == 0`.
- `percent` never reaches `100` while the process is still running.
- Slowdown uses the stricter of the 90th percentile and 1.5× the median.

## Example

Baseline from `[1000, 2000, 3000, 10000]` ms:

```text
sample_count = 4
median_ms    = 2500
mean_ms      = 4000
p90_ms       = 3000
```

Slowdown threshold: `max(3000, 2500 * 1.5) = 3750 ms`.

| Elapsed | percent | Slow? |
|---|---|---|
| 500 ms | 20 | No |
| 2000 ms | 80 | No |
| 3750 ms | 99 | No (strict `>`) |
| 4000 ms | 99 | Yes |

## Gaps

- No wiring into the runner tick loop or notifications.
- No smoothing, weighting, or recency window; all supplied records count equally.
- No per-working-directory baselines.
- `p90_ms` is a nearest-rank approximation, not interpolated.
- No tests for overflow at `u64::MAX` boundaries.

## Related docs

- [Estimate module](../modules/core/estimate.md)
- [Storage module](../modules/core/storage.md)
- [Execution history](execution-history.md)
