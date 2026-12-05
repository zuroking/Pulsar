//! Commands the frontend can invoke.

use std::sync::Arc;

use pulsar_core::model::Profile;
use serde::Serialize;
use tauri::State;

use crate::engine_host::EngineHost;
use crate::platform::windows;

/// Current engine status.
#[derive(Clone, Serialize)]
pub struct Status {
    pub running: bool,
}

/// Cursor position in virtual-screen pixels.
#[derive(Clone, Copy, Serialize)]
pub struct CursorPosition {
    pub x: i32,
    pub y: i32,
}

#[tauri::command]
pub fn get_status(host: State<'_, Arc<EngineHost>>) -> Status {
    Status {
        running: host.is_running(),
    }
}

#[tauri::command]
pub fn start_run(profile: Profile, host: State<'_, Arc<EngineHost>>) -> Result<(), String> {
    host.start(profile).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn stop_run(host: State<'_, Arc<EngineHost>>) {
    host.stop();
}

#[tauri::command]
pub fn capture_cursor_position() -> Result<CursorPosition, String> {
    windows::cursor_position()
        .map(|(x, y)| CursorPosition { x, y })
        .map_err(|error| error.to_string())
}
