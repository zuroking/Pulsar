//! Ports the engine depends on: time and real input.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::model::MouseButton;

/// How long before the deadline the default wait starts checking `stop`.
///
/// One 1 ms slice costs about a millisecond of wake-up overhead, so slicing
/// the whole wait would make short click intervals run measurably slow.
const STOP_CHECK_MARGIN: Duration = Duration::from_millis(3);
/// Granularity of the stop-flag checks near the deadline.
const STOP_CHECK_SLICE: Duration = Duration::from_millis(1);

/// A monotonic clock.
pub trait Clock {
    /// Monotonic time since an arbitrary epoch.
    fn now(&self) -> Duration;

    /// Block until `deadline`; returns immediately if it is already past.
    ///
    /// Implementations must not return before the deadline.
    fn sleep_until(&self, deadline: Duration);

    /// Sleep until `deadline`, returning early if `stop` is set.
    ///
    /// The default implementation sleeps the bulk of the wait in one call and
    /// checks `stop` every millisecond near the deadline. Platform clocks can
    /// override it with a truly interruptible wait. Returns `false` if `stop`
    /// was set before the deadline.
    fn sleep_until_interruptible(&self, deadline: Duration, stop: &AtomicBool) -> bool {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        let now = self.now();
        if deadline > now.saturating_add(STOP_CHECK_MARGIN) {
            self.sleep_until(deadline - STOP_CHECK_MARGIN);
        }
        while self.now() < deadline {
            if stop.load(Ordering::Relaxed) {
                return false;
            }
            let now = self.now();
            let remaining = deadline.saturating_sub(now);
            if remaining.is_zero() {
                break;
            }
            self.sleep_until(now + remaining.min(STOP_CHECK_SLICE));
        }
        !stop.load(Ordering::Relaxed)
    }
}

/// Receives the low-level mouse events the engine produces.
pub trait InputBackend {
    fn move_to(&mut self, x: i32, y: i32) -> Result<(), InputError>;
    fn button_down(&mut self, button: MouseButton) -> Result<(), InputError>;
    fn button_up(&mut self, button: MouseButton) -> Result<(), InputError>;
}

/// A failure while injecting input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InputError {
    /// The operating system rejected the event (for example an elevated
    /// window or an anti-cheat driver).
    #[error("the operating system rejected the input event")]
    Rejected,
    /// The operating system reported an error code.
    #[error("input injection failed with OS error {code}")]
    Os { code: u32 },
}
