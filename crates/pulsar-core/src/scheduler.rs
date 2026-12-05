//! Deadline-based pacing with drift correction.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::ports::Clock;

/// Schedules waits at absolute deadlines so lateness never accumulates.
#[derive(Debug)]
pub struct DeadlineScheduler {
    anchor: Duration,
    planned: Duration,
    max_lateness: Duration,
    total_lateness: Duration,
    waits: u64,
}

impl DeadlineScheduler {
    pub fn new(start: Duration) -> Self {
        Self {
            anchor: start,
            planned: Duration::ZERO,
            max_lateness: Duration::ZERO,
            total_lateness: Duration::ZERO,
            waits: 0,
        }
    }

    /// Wait for `delay` measured from the previous deadline.
    ///
    /// Returns `false` if `stop` was set before the deadline. If the caller is
    /// more than one full delay behind (the system stalled), the anchor resets
    /// to now instead of bursting to catch up.
    pub fn wait<C: Clock>(&mut self, clock: &C, delay: Duration, stop: &AtomicBool) -> bool {
        let before = clock.now();
        self.anchor = self.anchor.saturating_add(delay);
        let now = clock.now();
        // Re-anchor only for real delays: a zero delay has nothing to burst,
        // and resetting the anchor there would discard drift correction.
        if !delay.is_zero() && self.anchor.saturating_add(delay) < now {
            self.anchor = now;
        }
        let completed = clock.sleep_until_interruptible(self.anchor, stop);
        // A completed wait counts as fully planned (its overshoot shows up as
        // drift); a wait cut short by stop counts only the time it consumed.
        let counted = if completed {
            delay
        } else {
            clock.now().saturating_sub(before).min(delay)
        };
        self.planned = self.planned.saturating_add(counted);
        let lateness = clock.now().saturating_sub(self.anchor);
        self.max_lateness = self.max_lateness.max(lateness);
        self.total_lateness = self.total_lateness.saturating_add(lateness);
        self.waits += 1;
        completed
    }

    /// Account for scheduled work that does not go through [`Self::wait`]
    /// (for example the time a mouse button is held down).
    pub fn record_planned(&mut self, amount: Duration) {
        self.planned = self.planned.saturating_add(amount);
    }

    /// Total delay of all completed waits.
    pub fn planned(&self) -> Duration {
        self.planned
    }

    /// Worst lateness observed across all waits.
    pub fn max_lateness(&self) -> Duration {
        self.max_lateness
    }

    /// Mean lateness across all waits (zero if none).
    pub fn mean_lateness(&self) -> Duration {
        if self.waits == 0 {
            return Duration::ZERO;
        }
        self.total_lateness / u32::try_from(self.waits).unwrap_or(u32::MAX)
    }
}
