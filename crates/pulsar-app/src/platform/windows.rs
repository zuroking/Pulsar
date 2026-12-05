//! Windows input and hotkey adapter.
//!
//! All `unsafe` Win32 calls of the application live here, each with a
//! `// SAFETY:` comment.

use std::cell::Cell;
use std::mem;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, HWND, POINT, WAIT_FAILED};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, INFINITE,
    ResetEvent, SetEvent, SetWaitableTimer, TIMER_ALL_ACCESS, WaitForMultipleObjects,
    WaitForSingleObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_MOUSE, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
    MOD_WIN, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, RegisterHotKey, SendInput,
    UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
    PM_REMOVE, PeekMessageW, QS_HOTKEY, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_SHOWNOACTIVATE, ShowWindow, WM_HOTKEY,
};

use pulsar_core::model::MouseButton;
use pulsar_core::ports::{Clock, InputBackend, InputError};

use crate::hotkey_binding::HotkeyBinding;

/// Hotkey id for F6 (start/stop toggle).
pub const HOTKEY_START_STOP: i32 = 1;
/// Hotkey id for Esc (emergency stop).
pub const HOTKEY_EMERGENCY_STOP: i32 = 2;
/// Hotkey id used for conflict checks.
const HOTKEY_TEST: i32 = 3;

/// Raises the system timer resolution to 1 ms while it is alive.
///
/// Without it, `Sleep` rounds up to the default ~15.6 ms tick, which breaks
/// both the click pacing and the < 5 ms stop latency.
#[derive(Debug)]
pub struct HighResolutionTimer;

impl HighResolutionTimer {
    pub fn acquire() -> Self {
        // SAFETY: timeBeginPeriod has no preconditions; the matching
        // timeEndPeriod is called on drop.
        unsafe {
            timeBeginPeriod(1);
        }
        Self
    }
}

impl Drop for HighResolutionTimer {
    fn drop(&mut self) {
        // SAFETY: matches the timeBeginPeriod(1) in acquire().
        unsafe {
            timeEndPeriod(1);
        }
    }
}

/// Monotonic clock backed by a high-resolution waitable timer.
///
/// `std::thread::sleep` rounds every wait up to the system tick (~0.5 ms
/// average even at 1 ms resolution), which is several percent at 100 CPS;
/// the waitable timer is accurate to well under 100 µs. Interruptible waits
/// also watch the stop event, so a stop wakes the clock immediately. If the
/// timer cannot be created, it falls back to `sleep` (with
/// [`HighResolutionTimer`] held).
#[derive(Debug)]
pub struct WindowsClock {
    start: Instant,
    timer: Option<HANDLE>,
    stop_event: Arc<StopEvent>,
    /// Exponentially averaged wake-up latency of the timer wait.
    wake_latency: Cell<Duration>,
}

/// Manual-reset event used to wake the engine clock when a run must stop.
#[derive(Debug)]
pub struct StopEvent(HANDLE);

// SAFETY: Win32 event handles are process-wide kernel objects; waiting on and
// signaling them from other threads is explicitly supported.
unsafe impl Send for StopEvent {}
unsafe impl Sync for StopEvent {}

impl StopEvent {
    pub fn create() -> Result<Self, InputError> {
        // SAFETY: plain Win32 event creation without attributes or name.
        unsafe { CreateEventW(None, true, false, None) }
            .map(Self)
            .map_err(|_| os_error())
    }

    /// Set the event, waking every wait on it.
    pub fn signal(&self) {
        // SAFETY: the handle is valid for the lifetime of self.
        unsafe {
            let _ = SetEvent(self.0);
        }
    }

    /// Clear the event before a new run starts.
    pub fn reset(&self) {
        // SAFETY: the handle is valid for the lifetime of self.
        unsafe {
            let _ = ResetEvent(self.0);
        }
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }
}

impl Drop for StopEvent {
    fn drop(&mut self) {
        // SAFETY: the handle was created in create() and is closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl WindowsClock {
    /// `stop_event` is the manual-reset event set by the engine host on stop.
    pub fn new(stop_event: Arc<StopEvent>) -> Self {
        let timer = create_waitable_timer();
        if timer.is_none() {
            tracing::warn!("waitable timer unavailable, falling back to Sleep");
        }
        Self {
            start: Instant::now(),
            timer,
            stop_event,
            wake_latency: Cell::new(Duration::ZERO),
        }
    }

    /// Feed one observed wake-up back into the latency estimate.
    fn observe_wake(&self, started: Duration, armed: Duration) {
        let waited = self.now().saturating_sub(started);
        let latency = waited.saturating_sub(armed);
        let current = self.wake_latency.get();
        let next = (current.as_nanos() * 7 + latency.as_nanos()) / 8;
        let clamped = u64::try_from(next.min(2_000_000)).unwrap_or(2_000_000);
        self.wake_latency.set(Duration::from_nanos(clamped));
    }
}

fn create_waitable_timer() -> Option<HANDLE> {
    // SAFETY: plain Win32 timer creation; a successful handle is owned by
    // WindowsClock and closed in its Drop.
    unsafe {
        match CreateWaitableTimerExW(
            None,
            None,
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        ) {
            Ok(timer) => Some(timer),
            Err(error) => {
                tracing::warn!(
                    "high-resolution timer unavailable ({error}), retrying without the flag"
                );
                CreateWaitableTimerExW(None, None, 0, TIMER_ALL_ACCESS.0).ok()
            }
        }
    }
}

impl Drop for WindowsClock {
    fn drop(&mut self) {
        if let Some(timer) = self.timer {
            // SAFETY: the handle was created in new() and is closed once.
            unsafe {
                let _ = CloseHandle(timer);
            }
        }
    }
}

impl Clock for WindowsClock {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn sleep_until(&self, deadline: Duration) {
        loop {
            let now = self.now();
            if now >= deadline {
                return;
            }
            let remaining = deadline - now;
            let armed = remaining.saturating_sub(self.wake_latency.get());
            let Some(timer) = self.timer else {
                std::thread::sleep(remaining);
                return;
            };
            let started = self.now();
            if !arm_timer(timer, armed) {
                std::thread::sleep(remaining);
                return;
            }
            // SAFETY: the timer is valid and was just armed.
            let result = unsafe { WaitForSingleObject(timer, INFINITE) };
            if result == WAIT_FAILED {
                std::thread::sleep(remaining);
                return;
            }
            self.observe_wake(started, armed);
        }
    }

    fn sleep_until_interruptible(&self, deadline: Duration, stop: &AtomicBool) -> bool {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        loop {
            let now = self.now();
            if now >= deadline {
                return true;
            }
            let remaining = deadline - now;
            let armed = remaining.saturating_sub(self.wake_latency.get());
            let Some(timer) = self.timer else {
                // No waitable timer: slice the wait so a stop is still
                // noticed within a few milliseconds.
                if stop.load(Ordering::Relaxed) {
                    return false;
                }
                std::thread::sleep(remaining.min(Duration::from_millis(1)));
                continue;
            };
            let started = self.now();
            if !arm_timer(timer, armed) {
                std::thread::sleep(remaining);
                return !stop.load(Ordering::Relaxed);
            }
            // SAFETY: both handles are valid for the duration of the wait;
            // the stop event is owned by the engine host.
            let handles = [timer, self.stop_event.handle()];
            let result = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
            match result.0 {
                // The timer fired.
                0 => self.observe_wake(started, armed),
                // The stop event was signaled.
                1 => return !stop.load(Ordering::Relaxed),
                // WAIT_FAILED (or an impossible timeout): end the run rather
                // than pretend the deadline was reached.
                _ => return false,
            }
        }
    }
}

/// Arm a waitable timer for `remaining` from now.
fn arm_timer(timer: HANDLE, remaining: Duration) -> bool {
    // Relative due time in 100 ns units: negative means relative.
    let due = -i64::try_from(remaining.as_nanos() / 100)
        .unwrap_or(i64::MAX)
        .max(1);
    // SAFETY: `timer` is a valid waitable-timer handle and `due` lives on the
    // stack for the duration of the call.
    unsafe { SetWaitableTimer(timer, &due, 0, None, None, false).is_ok() }
}

/// Sends mouse input through `SendInput`.
#[derive(Debug, Default)]
pub struct WindowsInput;

impl WindowsInput {
    pub fn new() -> Self {
        Self
    }
}

impl InputBackend for WindowsInput {
    fn move_to(&mut self, x: i32, y: i32) -> Result<(), InputError> {
        let (nx, ny) = normalize_to_virtual_screen(x, y);
        send(mouse_input(
            nx,
            ny,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        ))
    }

    fn button_down(&mut self, button: MouseButton) -> Result<(), InputError> {
        send(mouse_input(0, 0, button_flags(button, true)))
    }

    fn button_up(&mut self, button: MouseButton) -> Result<(), InputError> {
        send(mouse_input(0, 0, button_flags(button, false)))
    }
}

/// Current cursor position in virtual-screen pixels.
pub fn cursor_position() -> Result<(i32, i32), InputError> {
    let mut point = POINT::default();
    // SAFETY: `point` is a valid out pointer for the duration of the call.
    if unsafe { GetCursorPos(&mut point) }.is_err() {
        return Err(os_error());
    }
    Ok((point.x, point.y))
}

/// Show a window without activating it.
///
/// The HUD must appear above the target application without stealing focus
/// from it.
pub fn show_no_activate(window: &tauri::WebviewWindow) -> Result<(), InputError> {
    let hwnd = window.hwnd().map_err(|_| InputError::Rejected)?;
    // SAFETY: the handle is a live window owned by this process; the
    // conversion only rewraps the same raw pointer in the HWND type of the
    // windows crate version used here.
    let _ = unsafe { ShowWindow(HWND(hwnd.0), SW_SHOWNOACTIVATE) };
    Ok(())
}

/// Register `binding` under `id` on the calling thread.
pub fn register_hotkey(id: i32, binding: &HotkeyBinding) -> Result<(), InputError> {
    // SAFETY: no pointers; the hotkey is associated with the calling thread's
    // message queue, which must exist (created by the first message call).
    unsafe { RegisterHotKey(None, id, modifiers(binding), binding.vk) }.map_err(|_| os_error())
}

/// Release the hotkey registered under `id`.
pub fn unregister_hotkey(id: i32) -> Result<(), InputError> {
    // SAFETY: no pointers; the hotkey belongs to the calling thread.
    unsafe { UnregisterHotKey(None, id) }.map_err(|_| os_error())
}

/// Check whether `binding` can be registered right now.
///
/// Registers and immediately releases the hotkey on the calling thread.
pub fn try_hotkey(binding: &HotkeyBinding) -> Result<(), InputError> {
    register_hotkey(HOTKEY_TEST, binding)?;
    let _ = unregister_hotkey(HOTKEY_TEST);
    Ok(())
}

/// Relaunch Pulsar elevated through the UAC prompt.
pub fn relaunch_as_admin() -> Result<(), InputError> {
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    let exe = std::env::current_exe().map_err(|_| os_error())?;
    let exe_wide: Vec<u16> = exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let operation: Vec<u16> = "runas\0".encode_utf16().collect();
    // SAFETY: both strings are null-terminated and live for the duration of
    // the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(exe_wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW returns a value greater than 32 on success.
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(os_error())
    }
}

fn modifiers(binding: &HotkeyBinding) -> HOT_KEY_MODIFIERS {
    let mut modifiers = MOD_NOREPEAT;
    if binding.ctrl {
        modifiers |= MOD_CONTROL;
    }
    if binding.alt {
        modifiers |= MOD_ALT;
    }
    if binding.shift {
        modifiers |= MOD_SHIFT;
    }
    if binding.win {
        modifiers |= MOD_WIN;
    }
    modifiers
}

/// Wait up to `timeout_ms` for a hotkey press and return its id.
///
/// Also pumps the thread's message queue, which is required for
/// `RegisterHotKey` delivery.
pub fn wait_for_hotkey(timeout_ms: u32) -> Option<i32> {
    // SAFETY: the MSG lives on this stack; the call operates on the calling
    // thread's message queue only.
    unsafe {
        MsgWaitForMultipleObjectsEx(None, timeout_ms, QS_HOTKEY, MWMO_INPUTAVAILABLE);
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_HOTKEY {
                return Some(msg.wParam.0 as i32);
            }
        }
    }
    None
}

fn send(input: INPUT) -> Result<(), InputError> {
    // SAFETY: `input` is fully initialized and valid for the call.
    let sent = unsafe { SendInput(&[input], mem::size_of::<INPUT>() as i32) };
    if sent == 1 { Ok(()) } else { Err(os_error()) }
}

fn os_error() -> InputError {
    // SAFETY: GetLastError has no preconditions.
    InputError::Os {
        code: unsafe { GetLastError() }.0,
    }
}

fn mouse_input(dx: i32, dy: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn button_flags(button: MouseButton, down: bool) -> MOUSE_EVENT_FLAGS {
    match (button, down) {
        (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
        (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
        (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
        (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
        (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
        (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
    }
}

/// Convert virtual-screen pixels to SendInput's 0..=65535 absolute space.
fn normalize_to_virtual_screen(x: i32, y: i32) -> (i32, i32) {
    // SAFETY: GetSystemMetrics takes an enum index and no pointers.
    let (left, top, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    (normalize(x, left, width), normalize(y, top, height))
}

fn normalize(value: i32, origin: i32, extent: i32) -> i32 {
    let span = i64::from(extent).saturating_sub(1).max(1);
    let offset = i64::from(value) - i64::from(origin);
    let scaled = (offset * 65_535 + span / 2) / span;
    scaled.clamp(0, 65_535) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "sends real input to the desktop; run with --ignored on an interactive session"]
    fn cursor_round_trips_through_absolute_normalization() {
        let (x, y) = cursor_position().expect("cursor position is available");
        let mut input = WindowsInput::new();
        input.move_to(x, y).expect("the move is accepted");
        let (back_x, back_y) = cursor_position().expect("cursor position is available");
        assert!((x - back_x).abs() <= 1, "x {x} -> {back_x}");
        assert!((y - back_y).abs() <= 1, "y {y} -> {back_y}");
    }
}
