//! Pulsar desktop application: Tauri shell, Windows adapters and web UI.

mod engine_host;
mod error;
mod hotkey_binding;
mod hotkey_thread;
mod ipc;
mod logging;
mod platform;
mod profiles;
mod schedule;
mod settings;
mod storage;
mod tray;

use std::sync::{Arc, RwLock};

use tauri::{AppHandle, Manager};

use crate::engine_host::EngineHost;
use crate::hotkey_thread::HotkeyConfig;
use crate::schedule::Scheduler;
use crate::settings::{AppSettings, Language};

pub fn run() {
    let _log_guard = logging::init();
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .invoke_handler(tauri::generate_handler![
            ipc::get_status,
            ipc::start_run,
            ipc::stop_run,
            ipc::capture_cursor_position,
            ipc::get_settings,
            ipc::save_settings,
            ipc::test_hotkey,
            ipc::get_autostart,
            ipc::set_autostart,
            ipc::list_profiles,
            ipc::save_profile,
            ipc::delete_profile,
            ipc::select_profile,
            ipc::schedule_run,
            ipc::cancel_schedule,
            ipc::relaunch_as_admin
        ])
        .setup(|app| {
            let settings = match settings::load() {
                Ok(settings) => settings,
                Err(error) => {
                    tracing::error!("could not load settings, using defaults: {error}");
                    AppSettings::default()
                }
            };
            let hotkey_config = Arc::new(RwLock::new(HotkeyConfig {
                start_stop: settings.hotkey_start_stop.clone(),
                emergency_stop: settings.hotkey_emergency_stop.clone(),
            }));
            let host = Arc::new(EngineHost::spawn(app.handle().clone())?);
            hotkey_thread::spawn(Arc::clone(&host), Arc::clone(&hotkey_config));
            let scheduler = Scheduler::spawn(Arc::clone(&host), app.handle().clone());
            tray::setup(
                app.handle(),
                Arc::clone(&host),
                settings.language.unwrap_or(Language::En),
            )?;
            if settings.always_on_top
                && let Some(window) = app.get_webview_window("main")
            {
                window.set_always_on_top(true)?;
            }
            app.manage(host);
            app.manage(scheduler);
            app.manage(hotkey_config);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!());
    if let Err(error) = result {
        tracing::error!("failed to run Pulsar: {error}");
        std::process::exit(1);
    }
}

/// Bring the main window to the front.
pub(crate) fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        tracing::warn!("main window not found");
        return;
    };
    if let Err(error) = window.show() {
        tracing::warn!("failed to show the main window: {error}");
    }
    if let Err(error) = window.unminimize() {
        tracing::warn!("failed to unminimize the main window: {error}");
    }
    if let Err(error) = window.set_focus() {
        tracing::warn!("failed to focus the main window: {error}");
    }
}
