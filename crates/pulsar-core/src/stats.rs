//! Click statistics: running aggregates plus a bounded live window.
//!
//! Aggregates are maintained incrementally so a multi-hour run uses O(1)
//! memory beyond the rolling window kept for the live graph.

use std::collections::VecDeque;
use std::time::Duration;

/// How much click history the collector keeps for the live graph.
pub const LIVE_WINDOW: Duration = Duration::from_secs(60);

/// Aggregate statistics of one run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StatsSummary {
    pub clicks: u64,
    pub mean_interval: Option<Duration>,
    pub min_interval: Option<Duration>,
    pub max_interval: Option<Duration>,
    pub mean_cps: Option<f64>,
}

/// Collects click timestamps and derives interval statistics.
#[derive(Debug, Default)]
pub struct StatsCollector {
    clicks: u64,
    last: Option<Duration>,
    min_interval: Option<Duration>,
    max_interval: Option<Duration>,
    total_interval: Duration,
    intervals: u64,
    window: VecDeque<Duration>,
}

impl StatsCollector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one completed click at `at`. Timestamps must be monotonic.
    pub fn record_click(&mut self, at: Duration) {
        if let Some(last) = self.last {
            let interval = at.saturating_sub(last);
            self.min_interval = Some(self.min_interval.map_or(interval, |min| min.min(interval)));
            self.max_interval = Some(self.max_interval.map_or(interval, |max| max.max(interval)));
            self.total_interval = self.total_interval.saturating_add(interval);
            self.intervals += 1;
        }
        self.last = Some(at);
        self.clicks += 1;

        self.window.push_back(at);
        let cutoff = at.saturating_sub(LIVE_WINDOW);
        while self.window.front().is_some_and(|oldest| *oldest < cutoff) {
            self.window.pop_front();
        }
    }

    pub fn clicks(&self) -> u64 {
        self.clicks
    }

    /// Timestamps currently retained for the live graph (at most 60 s).
    pub fn retained(&self) -> usize {
        self.window.len()
    }

    /// Clicks per second over the last `span` ending at `now`.
    ///
    /// `span` must not exceed [`LIVE_WINDOW`], or the result underestimates.
    pub fn cps_in_window(&self, now: Duration, span: Duration) -> f64 {
        if span.is_zero() {
            return 0.0;
        }
        let cutoff = now.saturating_sub(span);
        let in_window = self
            .window
            .iter()
            .rev()
            .take_while(|at| **at > cutoff)
            .count();
        in_window as f64 / span.as_secs_f64()
    }

    /// Interval statistics; `None` fields until there are two clicks.
    pub fn summary(&self) -> StatsSummary {
        let mean_interval = if self.intervals == 0 {
            None
        } else {
            Some(self.total_interval / u32::try_from(self.intervals).unwrap_or(u32::MAX))
        };
        StatsSummary {
            clicks: self.clicks,
            mean_interval,
            min_interval: self.min_interval,
            max_interval: self.max_interval,
            mean_cps: mean_interval
                .filter(|mean| !mean.is_zero())
                .map(|mean| 1.0 / mean.as_secs_f64()),
        }
    }
}
