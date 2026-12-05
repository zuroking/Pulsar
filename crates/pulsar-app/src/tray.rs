//! Tray icon and its menu.

use std::sync::Arc;

use tauri::AppHandle;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use crate::engine_host::EngineHost;
use crate::show_main_window;

/// Install the tray icon with its menu.
pub fn setup(app: &AppHandle, host: Arc<EngineHost>) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show Pulsar", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Start / Stop", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit Pulsar", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &toggle, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Pulsar")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "toggle" => host.toggle(),
            "quit" => quit(app, &host),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            let left_click = matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            );
            if left_click {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Stop any run first: a held mouse button must be released before exit.
fn quit(app: &AppHandle, host: &Arc<EngineHost>) {
    host.stop();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
    while host.is_running() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.exit(0);
}
