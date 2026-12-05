//! Pulsar desktop application: Tauri shell, Windows adapters and web UI.

use tauri::Manager;

pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            focus_main_window(app);
        }))
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("fatal: failed to run Pulsar: {error}");
        std::process::exit(1);
    }
}

/// Bring the running window to the front when a second instance starts.
fn focus_main_window(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        eprintln!("warning: main window not found while handling a second instance");
        return;
    };
    if let Err(error) = window.unminimize() {
        eprintln!("warning: failed to unminimize the main window: {error}");
    }
    if let Err(error) = window.set_focus() {
        eprintln!("warning: failed to focus the main window: {error}");
    }
}
