//! Rolling command duration baselines, slowdown detection, and progress estimates.

use std::time::Duration;

use crate::storage::ExecutionRecord;

/// Rolling duration statistics computed from historical runs of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DurationBaseline {
    /// Number of historical samples used.
    pub sample_count: usize,
    /// Median duration in milliseconds.
    pub median_ms: u64,
    /// Mean duration in milliseconds.
    pub mean_ms: u64,
    /// 90th-percentile duration in milliseconds.
    pub p90_ms: u64,
}

/// Progress estimate for an in-flight command based on a [`DurationBaseline`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressEstimate {
    /// Elapsed runtime so far in milliseconds.
    pub elapsed_ms: u64,
    /// Expected baseline duration (median) in milliseconds.
    pub expected_ms: u64,
    /// Estimated completion percentage (`0..=99`; never `100` while still running).
    pub percent: u8,
    /// `true` when elapsed runtime exceeds `p90_ms` (or `1.5x` median).
    pub is_slowdown: bool,
}

/// Computes a rolling [`DurationBaseline`] from recent executions.
///
/// Returns `None` when `records` is empty so callers never fabricate estimates
/// without history.
#[must_use]
pub fn compute_baseline(records: &[ExecutionRecord]) -> Option<DurationBaseline> {
    if records.is_empty() {
        return None;
    }

    let mut durations: Vec<u64> = records.iter().map(|r| r.duration_ms).collect();
    durations.sort_unstable();

    let count = durations.len();
    let sum: u128 = durations.iter().map(|&d| u128::from(d)).sum();
    let mean_ms = u64::try_from(sum / count as u128).unwrap_or(u64::MAX);

    let median_ms = if count % 2 == 1 {
        durations[count / 2]
    } else {
        let mid = count / 2;
        durations[mid - 1].saturating_add(durations[mid]) / 2
    };

    let p90_idx = ((count - 1) * 90) / 100;
    let p90_ms = durations[p90_idx];

    Some(DurationBaseline {
        sample_count: count,
        median_ms,
        mean_ms,
        p90_ms,
    })
}

/// Estimates in-flight progress against an optional [`DurationBaseline`].
///
/// Returns `None` when `baseline` is `None` or `expected_ms == 0`.
/// Clamps `percent` to `0..=99` so elapsed time alone never implies completion.
#[must_use]
pub fn estimate_progress(
    elapsed: Duration,
    baseline: Option<&DurationBaseline>,
) -> Option<ProgressEstimate> {
    let baseline = baseline?;
    if baseline.median_ms == 0 {
        return None;
    }

    let elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    let raw_pct = (u128::from(elapsed_ms) * 100) / u128::from(baseline.median_ms);
    let percent = u8::try_from(raw_pct.min(99)).unwrap_or(99);

    let slowdown_threshold = baseline
        .p90_ms
        .max(baseline.median_ms.saturating_mul(3) / 2);
    let is_slowdown = elapsed_ms > slowdown_threshold;

    Some(ProgressEstimate {
        elapsed_ms,
        expected_ms: baseline.median_ms,
        percent,
        is_slowdown,
    })
}

#[cfg(test)]
mod tests {
    use ulid::Ulid;

    use crate::ExecutionStatus;

    use super::*;

    fn record_with_ms(duration_ms: u64) -> ExecutionRecord {
        ExecutionRecord {
            id: Ulid::generate(),
            command: "cargo test".to_owned(),
            cwd: ".".to_owned(),
            status: ExecutionStatus::Succeeded,
            exit_code: 0,
            duration_ms,
            failure_excerpt: None,
            started_at_ms: 1000,
            finished_at_ms: 1000 + duration_ms as i64,
        }
    }

    #[test]
    fn returns_none_without_history() {
        assert_eq!(compute_baseline(&[]), None);
        assert_eq!(estimate_progress(Duration::from_secs(5), None), None);
    }

    #[test]
    fn computes_median_mean_and_p90_from_history() {
        let records = vec![
            record_with_ms(1000),
            record_with_ms(2000),
            record_with_ms(3000),
            record_with_ms(10_000),
        ];
        let baseline = compute_baseline(&records).expect("baseline present");
        assert_eq!(baseline.sample_count, 4);
        assert_eq!(baseline.median_ms, 2500);
        assert_eq!(baseline.mean_ms, 4000);
        assert_eq!(baseline.p90_ms, 3000);
    }

    #[test]
    fn caps_progress_at_99_and_detects_slowdown() {
        let records = vec![
            record_with_ms(1000),
            record_with_ms(1000),
            record_with_ms(1000),
        ];
        let baseline = compute_baseline(&records).expect("baseline present");

        let mid = estimate_progress(Duration::from_millis(500), Some(&baseline))
            .expect("estimate present");
        assert_eq!(mid.percent, 50);
        assert!(!mid.is_slowdown);

        let over = estimate_progress(Duration::from_millis(2000), Some(&baseline))
            .expect("estimate present");
        assert_eq!(over.percent, 99);
        assert!(over.is_slowdown);
    }
}
