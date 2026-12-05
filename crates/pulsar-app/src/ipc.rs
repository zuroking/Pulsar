//! Commands the frontend can invoke.

use std::sync::{Arc, PoisonError, RwLock};

use pulsar_core::model::Profile;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

use crate::engine_host::EngineHost;
use crate::hotkey_binding::HotkeyBinding;
use crate::hotkey_thread::HotkeyConfig;
use crate::platform::windows;
use crate::profiles::{self, ProfilesFile};
use crate::schedule::Scheduler;
use crate::settings::{self, AppSettings, Language};
use crate::tray;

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

#[tauri::command]
pub fn get_settings() -> Result<AppSettings, String> {
    settings::load().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn save_settings(
    settings: AppSettings,
    app: AppHandle,
    hotkeys: State<'_, Arc<RwLock<HotkeyConfig>>>,
) -> Result<(), String> {
    let previous_language = settings::load().ok().map(|current| current.language);
    settings::save(&settings).map_err(|error| error.to_string())?;

    *hotkeys.write().unwrap_or_else(PoisonError::into_inner) = HotkeyConfig {
        start_stop: settings.hotkey_start_stop.clone(),
        emergency_stop: settings.hotkey_emergency_stop.clone(),
    };

    if previous_language != Some(settings.language)
        && let Err(error) = tray::apply_language(&app, settings.language.unwrap_or(Language::En))
    {
        tracing::warn!("could not update the tray menu language: {error}");
    }

    if let Some(window) = app.get_webview_window("main") {
        window
            .set_always_on_top(settings.always_on_top)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn test_hotkey(
    binding: HotkeyBinding,
    is_start_stop: bool,
    hotkeys: State<'_, Arc<RwLock<HotkeyConfig>>>,
) -> Result<(), String> {
    let current = hotkeys
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let (own, other) = if is_start_stop {
        (&current.start_stop, &current.emergency_stop)
    } else {
        (&current.emergency_stop, &current.start_stop)
    };
    if binding == *other {
        return Err("conflicts with the other Pulsar hotkey".to_owned());
    }
    if binding == *own {
        // Already ours: a second registration would falsely report a conflict.
        return Ok(());
    }
    windows::try_hotkey(&binding).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_autostart(app: AppHandle) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;

    app.autolaunch()
        .is_enabled()
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;

    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|error| error.to_string())?;
    manager.is_enabled().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_profiles() -> Result<ProfilesFile, String> {
    profiles::load().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn save_profile(profile: Profile) -> Result<ProfilesFile, String> {
    profile.validate().map_err(|error| error.to_string())?;
    let mut file = profiles::load().map_err(|error| error.to_string())?;
    file.selected = Some(profile.id);
    file.upsert(profile);
    profiles::save(&file).map_err(|error| error.to_string())?;
    Ok(file)
}

#[tauri::command]
pub fn delete_profile(id: Uuid) -> Result<ProfilesFile, String> {
    let mut file = profiles::load().map_err(|error| error.to_string())?;
    file.remove(id);
    profiles::save(&file).map_err(|error| error.to_string())?;
    Ok(file)
}

#[tauri::command]
pub fn select_profile(id: Uuid) -> Result<(), String> {
    let mut file = profiles::load().map_err(|error| error.to_string())?;
    file.selected = Some(id);
    profiles::save(&file).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn schedule_run(
    start_at_ms: u64,
    duration_ms: Option<u64>,
    profile: Profile,
    scheduler: State<'_, Scheduler>,
) -> Result<(), String> {
    scheduler.arm(start_at_ms, duration_ms, profile)
}

#[tauri::command]
pub fn cancel_schedule(scheduler: State<'_, Scheduler>) -> Result<(), String> {
    scheduler.cancel()
}

#[tauri::command]
pub fn relaunch_as_admin(app: AppHandle, host: State<'_, Arc<EngineHost>>) -> Result<(), String> {
    // A held mouse button must be released before the process exits, and no
    // clicks may run while the UAC prompt is up.
    host.stop_and_wait(std::time::Duration::from_secs(1));
    windows::relaunch_as_admin().map_err(|error| error.to_string())?;
    app.exit(0);
    Ok(())
}
