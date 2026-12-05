//! Global hotkeys: F6 toggles a run, Esc stops one.
//!
//! Esc is registered only while a run is active, so an idle Pulsar never
//! swallows Escape from other applications.

use std::sync::Arc;
use std::thread;

use crate::engine_host::EngineHost;
use crate::platform::windows;

/// Poll cadence for syncing the emergency-stop registration. Also the idle
/// wakeup rate of the message loop.
const HOTKEY_TICK_MS: u32 = 20;

/// Spawn the hotkey thread. It owns the app's hotkey message loop.
pub fn spawn(host: Arc<EngineHost>) {
    thread::spawn(move || {
        if let Err(error) = windows::register_start_stop() {
            eprintln!("warning: could not register the F6 hotkey: {error}");
        }
        let mut stop_registered = false;
        let mut failure_reported = false;
        loop {
            let running = host.is_running();
            if running && !stop_registered {
                stop_registered = windows::register_emergency_stop().is_ok();
                if !stop_registered && !failure_reported {
                    failure_reported = true;
                    eprintln!(
                        "warning: could not register the Esc emergency stop; \
                         another application may own it"
                    );
                }
            } else if !running && stop_registered {
                let _ = windows::unregister_emergency_stop();
                stop_registered = false;
                failure_reported = false;
            }
            match windows::wait_for_hotkey(HOTKEY_TICK_MS) {
                Some(windows::HOTKEY_START_STOP) => host.toggle(),
                Some(windows::HOTKEY_EMERGENCY_STOP) => host.stop(),
                _ => {}
            }
        }
    });
}
