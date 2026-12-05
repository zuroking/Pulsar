//! Ports the engine depends on: time and real input.

use std::time::Duration;

use crate::model::MouseButton;

/// A monotonic clock.
pub trait Clock {
    /// Monotonic time since an arbitrary epoch.
    fn now(&self) -> Duration;
    /// Block until `deadline`; returns immediately if it is already past.
    ///
    /// Implementations must not return before the deadline.
    fn sleep_until(&self, deadline: Duration);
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
