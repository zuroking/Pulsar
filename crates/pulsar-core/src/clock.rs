//! Clock implementations: real time and a deterministic virtual clock.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::ports::Clock;

/// Granularity of the stop-flag checks while waiting.
const STOP_CHECK_SLICE: Duration = Duration::from_millis(1);

/// Sleep until `deadline` in small slices so `stop` is noticed within about
/// a millisecond. Returns `false` if `stop` was set before the deadline.
pub fn sleep_until_interruptible<C: Clock + ?Sized>(
    clock: &C,
    deadline: Duration,
    stop: &AtomicBool,
) -> bool {
    while clock.now() < deadline {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        let now = clock.now();
        let remaining = deadline.saturating_sub(now);
        if remaining.is_zero() {
            break;
        }
        clock.sleep_until(now + remaining.min(STOP_CHECK_SLICE));
    }
    !stop.load(Ordering::Relaxed)
}

/// Wall-clock-backed monotonic clock.
#[derive(Debug)]
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn sleep_until(&self, deadline: Duration) {
        let now = self.now();
        if deadline > now {
            std::thread::sleep(deadline - now);
        }
    }
}

/// Deterministic clock for tests: `sleep_until` jumps time forward instead
/// of blocking.
///
/// Zero-length waits do not advance time, so a run whose steps have no
/// positive delay would not progress in virtual time; give time-based repeats
/// a positive delay when testing them.
#[derive(Debug, Default)]
pub struct VirtualClock {
    now: Cell<Duration>,
}

impl VirtualClock {
    pub fn new() -> Self {
        Self::default()
    }

    /// Jump forward by `by` without sleeping.
    pub fn advance(&self, by: Duration) {
        self.now.set(self.now.get() + by);
    }
}

impl Clock for VirtualClock {
    fn now(&self) -> Duration {
        self.now.get()
    }

    fn sleep_until(&self, deadline: Duration) {
        if deadline > self.now.get() {
            self.now.set(deadline);
        }
    }
}
