//! Test doubles for the engine.

use crate::model::MouseButton;
use crate::ports::{InputBackend, InputError};

/// One recorded input event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordedEvent {
    Move { x: i32, y: i32 },
    Down(MouseButton),
    Up(MouseButton),
}

/// An [`InputBackend`] that records events instead of touching the OS.
#[derive(Debug, Default)]
pub struct RecordingBackend {
    events: Vec<RecordedEvent>,
}

impl RecordingBackend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn events(&self) -> &[RecordedEvent] {
        &self.events
    }
}

impl InputBackend for RecordingBackend {
    fn move_to(&mut self, x: i32, y: i32) -> Result<(), InputError> {
        self.events.push(RecordedEvent::Move { x, y });
        Ok(())
    }

    fn button_down(&mut self, button: MouseButton) -> Result<(), InputError> {
        self.events.push(RecordedEvent::Down(button));
        Ok(())
    }

    fn button_up(&mut self, button: MouseButton) -> Result<(), InputError> {
        self.events.push(RecordedEvent::Up(button));
        Ok(())
    }
}
