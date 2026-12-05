//! Click plan model: profiles, steps and validation.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Upper bound for any delay or hold length: 24 hours.
pub const MAX_DELAY_MS: u64 = 24 * 60 * 60 * 1000;

/// The mouse button a step operates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Where a step clicks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum Position {
    /// Click wherever the cursor currently is.
    Cursor,
    /// Move to virtual-screen coordinates first (negative values allowed).
    Fixed { x: i32, y: i32 },
}

/// What a step does with the mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ClickAction {
    Click,
    DoubleClick,
    Hold { duration_ms: u64 },
}

/// One step of a click sequence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub position: Position,
    pub button: MouseButton,
    pub action: ClickAction,
    /// Wait before executing the step.
    pub delay_before_ms: u64,
    /// Extra wait after executing the step.
    pub delay_after_ms: u64,
}

impl Step {
    /// A step with no delays.
    pub fn new(position: Position, button: MouseButton, action: ClickAction) -> Self {
        Self {
            position,
            button,
            action,
            delay_before_ms: 0,
            delay_after_ms: 0,
        }
    }
}

/// How long a profile keeps running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum RepeatMode {
    Forever,
    Cycles { count: u32 },
    Duration { ms: u64 },
}

/// A complete click configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: Uuid,
    pub name: String,
    pub steps: Vec<Step>,
    pub repeat: RepeatMode,
    /// 0..=100, applied independently to every delay.
    pub jitter_percent: u8,
    /// Total click cap for the whole run, if any.
    pub click_limit: Option<u64>,
}

/// A profile that would not behave as configured.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProfileError {
    #[error("a profile needs at least one step")]
    EmptySteps,
    #[error("jitter must be between 0 and 100 percent, got {0}")]
    JitterOutOfRange(u8),
    #[error("delay of {0} ms exceeds the 24 hour maximum")]
    DelayTooLong(u64),
    #[error("click limit must be greater than zero")]
    ZeroClickLimit,
    #[error("repeat cycles must be greater than zero")]
    ZeroCycles,
}

impl Profile {
    /// A profile with a fresh ID and no jitter or click limit.
    pub fn new(name: impl Into<String>, steps: Vec<Step>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            steps,
            repeat: RepeatMode::Forever,
            jitter_percent: 0,
            click_limit: None,
        }
    }

    /// Check that the profile can run as written.
    pub fn validate(&self) -> Result<(), ProfileError> {
        if self.steps.is_empty() {
            return Err(ProfileError::EmptySteps);
        }
        if self.jitter_percent > 100 {
            return Err(ProfileError::JitterOutOfRange(self.jitter_percent));
        }
        if self.click_limit == Some(0) {
            return Err(ProfileError::ZeroClickLimit);
        }
        if matches!(self.repeat, RepeatMode::Cycles { count: 0 }) {
            return Err(ProfileError::ZeroCycles);
        }
        for step in &self.steps {
            for delay in [step.delay_before_ms, step.delay_after_ms] {
                if delay > MAX_DELAY_MS {
                    return Err(ProfileError::DelayTooLong(delay));
                }
            }
            if let ClickAction::Hold { duration_ms } = step.action
                && duration_ms > MAX_DELAY_MS
            {
                return Err(ProfileError::DelayTooLong(duration_ms));
            }
        }
        Ok(())
    }
}
