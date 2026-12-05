//! Pulsar desktop application: Tauri shell, Windows adapters and web UI.

mod engine_host;
mod error;
mod hotkeys;
mod ipc;
mod platform;
mod tray;

use std::sync::Arc;

use tauri::{AppHandle, Manager};

use crate::engine_host::EngineHost;

pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .invoke_handler(tauri::generate_handler![
            ipc::get_status,
            ipc::start_run,
            ipc::stop_run,
            ipc::capture_cursor_position
        ])
        .setup(|app| {
            let host = Arc::new(EngineHost::spawn(app.handle().clone())?);
            hotkeys::spawn(Arc::clone(&host));
            tray::setup(app.handle(), Arc::clone(&host))?;
            app.manage(host);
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
        eprintln!("fatal: failed to run Pulsar: {error}");
        std::process::exit(1);
    }
}

/// Bring the main window to the front.
pub(crate) fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        eprintln!("warning: main window not found");
        return;
    };
    if let Err(error) = window.show() {
        eprintln!("warning: failed to show the main window: {error}");
    }
    if let Err(error) = window.unminimize() {
        eprintln!("warning: failed to unminimize the main window: {error}");
    }
    if let Err(error) = window.set_focus() {
        eprintln!("warning: failed to focus the main window: {error}");
    }
}
