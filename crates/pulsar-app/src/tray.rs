//! Tray icon and its menu.

use std::sync::Arc;

use tauri::AppHandle;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use crate::engine_host::EngineHost;
use crate::settings::Language;
use crate::show_main_window;

const TRAY_ID: &str = "main";

/// Install the tray icon with its menu.
pub fn setup(app: &AppHandle, host: Arc<EngineHost>, language: Language) -> tauri::Result<()> {
    let menu = build_menu(app, language)?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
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

/// Rebuild the tray menu in `language`.
pub fn apply_language(app: &AppHandle, language: Language) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return Ok(());
    };
    tray.set_menu(Some(build_menu(app, language)?))
}

fn build_menu(app: &AppHandle, language: Language) -> tauri::Result<Menu<tauri::Wry>> {
    let (show, toggle, quit) = match language {
        Language::En => ("Show Pulsar", "Start / Stop", "Quit Pulsar"),
        Language::Ru => ("Показать Pulsar", "Старт / Стоп", "Выход"),
    };
    let show = MenuItem::with_id(app, "show", show, true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", toggle, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", quit, true, None::<&str>)?;
    Menu::with_items(app, &[&show, &toggle, &quit_item])
}

/// Stop any run first: a held mouse button must be released before exit.
fn quit(app: &AppHandle, host: &Arc<EngineHost>) {
    host.stop_and_wait(std::time::Duration::from_secs(1));
    app.exit(0);
}
