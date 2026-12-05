//! Global hotkeys: the start/stop toggle and the emergency stop.
//!
//! The emergency stop is registered only while a run is active, so an idle
//! Pulsar never swallows Escape from other applications.

use std::sync::{Arc, PoisonError, RwLock};
use std::thread;

use crate::engine_host::EngineHost;
use crate::hotkey_binding::HotkeyBinding;
use crate::platform::windows;

/// Poll cadence for syncing hotkey registration. Also the idle wake rate of
/// the message loop.
const HOTKEY_TICK_MS: u32 = 20;
/// Ticks to wait before retrying a failed registration (about one second).
const RETRY_TICKS: u32 = 50;

/// The hotkeys currently configured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyConfig {
    pub start_stop: HotkeyBinding,
    pub emergency_stop: HotkeyBinding,
}

/// Spawn the hotkey thread. It owns the app's hotkey message loop and keeps
/// the registrations in sync with `config`.
pub fn spawn(host: Arc<EngineHost>, config: Arc<RwLock<HotkeyConfig>>) {
    thread::spawn(move || {
        let mut registered_start_stop: Option<HotkeyBinding> = None;
        let mut registered_emergency: Option<HotkeyBinding> = None;
        let mut retry_in: u32 = 0;
        let mut failure_reported = false;
        loop {
            let desired = config
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let running = host.is_running();

            let mut results = Vec::new();
            if retry_in == 0 {
                results.push(sync_hotkey(
                    windows::HOTKEY_START_STOP,
                    &desired.start_stop,
                    &mut registered_start_stop,
                ));
                if running {
                    results.push(sync_hotkey(
                        windows::HOTKEY_EMERGENCY_STOP,
                        &desired.emergency_stop,
                        &mut registered_emergency,
                    ));
                } else if registered_emergency.take().is_some() {
                    let _ = windows::unregister_hotkey(windows::HOTKEY_EMERGENCY_STOP);
                }
            } else {
                retry_in -= 1;
            }

            let failed = results.iter().find_map(|result| result.as_ref().err());
            match failed {
                Some(error) => {
                    if !failure_reported {
                        failure_reported = true;
                        tracing::warn!("could not register a global hotkey: {error}");
                    }
                    retry_in = RETRY_TICKS;
                }
                None => failure_reported = false,
            }

            match windows::wait_for_hotkey(HOTKEY_TICK_MS) {
                Some(windows::HOTKEY_START_STOP) => host.toggle(),
                Some(windows::HOTKEY_EMERGENCY_STOP) => host.stop(),
                _ => {}
            }
        }
    });
}

/// Make the registration for `id` match `desired`.
fn sync_hotkey(
    id: i32,
    desired: &HotkeyBinding,
    registered: &mut Option<HotkeyBinding>,
) -> Result<(), pulsar_core::ports::InputError> {
    if registered.as_ref() == Some(desired) {
        return Ok(());
    }
    if registered.take().is_some() {
        let _ = windows::unregister_hotkey(id);
    }
    match windows::register_hotkey(id, desired) {
        Ok(()) => {
            *registered = Some(desired.clone());
            Ok(())
        }
        Err(error) => Err(error),
    }
}
