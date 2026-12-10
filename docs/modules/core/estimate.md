---
title: devnotify-core::estimate
status: library-only
crate: devnotify-core
module: estimate
source:
  - crates/devnotify-core/src/estimate.rs
tests:
  - crates/devnotify-core/src/estimate.rs
related:
  - OUM-18
last_updated: 2026-12-10
---

# devnotify-core::estimate

## Responsibility

Computes rolling duration statistics from history and estimates progress for an
in-flight run. No production code calls it today.

## Public API

| Item | Kind | Contract |
|---|---|---|
| `DurationBaseline` | struct | `sample_count`, `median_ms`, `mean_ms`, `p90_ms` |
| `ProgressEstimate` | struct | `elapsed_ms`, `expected_ms`, `percent`, `is_slowdown` |
| `compute_baseline` | fn | `Option<DurationBaseline>`; `None` for empty input |
| `estimate_progress` | fn | `Option<ProgressEstimate>`; `None` without baseline or zero median |

## Algorithms

### Baseline

Given durations `d` sorted ascending and `n = d.len()`:

```text
mean   = floor(sum(d) / n)
median = d[n/2]                         if n is odd
       = (d[n/2 - 1] + d[n/2]) / 2     if n is even
p90    = d[(n - 1) * 90 / 100]          (nearest rank, integer math)
```

Sum is accumulated in `u128`; mean conversion saturates at `u64::MAX`.

### Progress

```text
expected_ms = baseline.median_ms
percent     = min(floor(elapsed_ms * 100 / expected_ms), 99)
threshold   = max(baseline.p90_ms, floor(baseline.median_ms * 1.5))
is_slowdown = elapsed_ms > threshold
```

- Percent multiplication uses `u128` to avoid overflow.
- `percent` is a `u8`; it never reaches 100 for a running process.
- `is_slowdown` uses strict `>`.

## Callers

None in `devnotify-core` or `devnotify-cli` outside tests. There is no ticker,
no ETA display, and no slowdown alert. Reaching this module requires a new
integration point in the runner/CLI.

## Tests

- `None` for empty history and missing baseline.
- Median, mean, and p90 for `[1000, 2000, 3000, 10000]`.
- 50% at half the median, capped at 99% when over.
- Slowdown detected past the threshold.

## Limitations

- No recency weighting or sliding window; callers choose the sample set.
- No per-command grouping; `compute_baseline` accepts a slice as-is.
- `p90` uses nearest rank, not interpolation.
- No integer overflow tests at extreme durations.

## Related docs

- [Progress estimation feature](../../features/progress-estimation.md)
- [Storage module](storage.md)
- [Runner module](runner.md)
