//! Owns the engine worker thread and the shared run state.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use pulsar_core::engine::{RunObserver, RunOutcome, StopReason, run_observed};
use pulsar_core::model::{Profile, ProfileError};
use pulsar_core::stats::StatsSummary;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::AppError;
use crate::platform::windows::{
    HighResolutionTimer, StopEvent, WindowsClock, WindowsInput, show_no_activate,
};
use crate::storage;

#[cfg(test)]
mod pacing_tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use pulsar_core::engine::run;
    use pulsar_core::model::{ClickAction, MouseButton, Position, Profile, RepeatMode, Step};
    use pulsar_core::ports::Clock;
    use pulsar_core::testing::RecordingBackend;

    use super::{HighResolutionTimer, StopEvent, WindowsClock};

    fn measure(interval_ms: u64, duration_ms: u64) -> f64 {
        let _timer = HighResolutionTimer::acquire();
        let stop_event = Arc::new(StopEvent::create().expect("stop event is available"));
        let clock = WindowsClock::new(stop_event);
        let mut input = RecordingBackend::new();
        let stop = AtomicBool::new(false);
        let mut rng = rand::rng();
        let step = Step {
            position: Position::Cursor,
            button: MouseButton::Left,
            action: ClickAction::Click,
            delay_before_ms: interval_ms,
            delay_after_ms: 0,
        };
        let mut profile = Profile::new("bench", vec![step]);
        profile.repeat = RepeatMode::Duration { ms: duration_ms };
        let outcome = run(&profile, &clock, &mut input, &stop, &mut rng).expect("profile is valid");
        let cps = outcome.stats.clicks as f64 / outcome.elapsed.as_secs_f64();
        eprintln!(
            "interval {interval_ms} ms: {} clicks in {:?} => {:.1} CPS (mean {:?}, max lateness {:?}, drift {:?})",
            outcome.stats.clicks,
            outcome.elapsed,
            cps,
            outcome.stats.mean_interval,
            outcome.max_lateness,
            outcome.drift,
        );
        cps
    }

    #[test]
    #[ignore = "uses the real clock; run manually"]
    fn real_clock_pacing() {
        // D9: 100 CPS must stay within ±1% over a minute.
        let cps = measure(10, 60_000);
        assert!(
            (cps - 100.0).abs() < 1.0,
            "target 100 CPS, measured {cps:.2}"
        );
        measure(100, 2_000);
        measure(1, 2_000);
    }

    #[test]
    #[ignore = "uses the real clock; run manually"]
    fn waitable_timer_accuracy() {
        use std::time::Duration;

        let _timer = HighResolutionTimer::acquire();
        let stop_event = Arc::new(StopEvent::create().expect("stop event is available"));
        let clock = WindowsClock::new(stop_event);
        let stop = AtomicBool::new(false);
        let target = Duration::from_millis(10);
        let mut samples = Vec::new();
        for _ in 0..200 {
            let before = clock.now();
            let deadline = before + target;
            clock.sleep_until_interruptible(deadline, &stop);
            samples.push((clock.now() - before).as_micros() as u64);
        }
        samples.sort_unstable();
        let mean: u64 = samples.iter().sum::<u64>() / samples.len() as u64;
        eprintln!(
            "200 x 10 ms waits: mean {mean} us, min {} us, p50 {} us, max {} us",
            samples[0],
            samples[samples.len() / 2],
            samples[samples.len() - 1]
        );
    }
}

/// Event names shared with the frontend.
pub const EVENT_STARTED: &str = "engine://started";
pub const EVENT_PROGRESS: &str = "engine://progress";
pub const EVENT_STOPPED: &str = "engine://stopped";

enum EngineCommand {
    /// Start a run; the epoch is the stop epoch at queueing time.
    Start(Profile, u64),
}

/// Handle to the engine worker.
pub struct EngineHost {
    sender: Sender<EngineCommand>,
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    stop_event: Arc<StopEvent>,
    /// Bumped on every stop request; lets a queued Start detect a later stop.
    stop_epoch: Arc<AtomicU64>,
    last_profile: Mutex<Option<Profile>>,
}

impl EngineHost {
    /// Spawn the worker thread that executes runs one at a time.
    pub fn spawn(app: AppHandle) -> Result<Self, AppError> {
        let stop_event = Arc::new(
            StopEvent::create().map_err(|error| AppError::EngineUnavailable(error.to_string()))?,
        );
        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicBool::new(false));
        let stop_epoch = Arc::new(AtomicU64::new(0));
        let host = Self {
            sender,
            stop: Arc::clone(&stop),
            running: Arc::clone(&running),
            stop_event: Arc::clone(&stop_event),
            stop_epoch: Arc::clone(&stop_epoch),
            last_profile: Mutex::new(None),
        };
        thread::spawn(move || {
            worker(&receiver, &stop, &running, &stop_epoch, &app, &stop_event);
        });
        Ok(host)
    }

    /// Start a run with `profile`, stopping the current one first.
    pub fn start(&self, profile: Profile) -> Result<(), AppError> {
        profile.validate()?;
        self.stop();
        *self
            .last_profile
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(profile.clone());
        self.send_start(profile)
    }

    /// Queue a start carrying the current stop epoch, so the worker can tell
    /// whether a stop arrived after the start was queued.
    fn send_start(&self, profile: Profile) -> Result<(), AppError> {
        let epoch = self.stop_epoch.load(Ordering::SeqCst);
        self.sender
            .send(EngineCommand::Start(profile, epoch))
            .map_err(|error| AppError::EngineUnavailable(error.to_string()))
    }

    /// Ask the engine to stop; safe to call from any thread.
    pub fn stop(&self) {
        // The epoch is bumped before the flag is set: a Start queued before
        // this stop will see a newer epoch and not clear the flag.
        self.stop_epoch.fetch_add(1, Ordering::SeqCst);
        self.stop.store(true, Ordering::Relaxed);
        self.stop_event.signal();
    }

    /// Stop the current run and wait until it has released any held button.
    pub fn stop_and_wait(&self, timeout: Duration) {
        self.stop();
        let deadline = Instant::now() + timeout;
        while self.is_running() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    /// Stop the active run, or start the last profile again.
    pub fn toggle(&self) {
        if self.is_running() {
            self.stop();
            return;
        }
        let last = self
            .last_profile
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(profile) = last
            && let Err(error) = self.send_start(profile)
        {
            tracing::warn!("could not restart the last profile: {error}");
        }
    }
}

fn worker(
    receiver: &Receiver<EngineCommand>,
    stop: &AtomicBool,
    running: &AtomicBool,
    stop_epoch: &AtomicU64,
    app: &AppHandle,
    stop_event: &Arc<StopEvent>,
) {
    let mut rng = rand::rng();
    while let Ok(EngineCommand::Start(profile, epoch)) = receiver.recv() {
        // A stop that arrived after this Start was queued must not be lost:
        // clear the flag, then put it back if a newer stop exists.
        stop.store(false, Ordering::Relaxed);
        if stop_epoch.load(Ordering::SeqCst) == epoch {
            stop_event.reset();
        } else {
            stop.store(true, Ordering::Relaxed);
        }
        running.store(true, Ordering::Relaxed);
        let _ = app.emit(EVENT_STARTED, ());
        set_hud_visible(app, true);

        // 1 ms timer resolution for accurate pacing and fast stops.
        let _timer = HighResolutionTimer::acquire();
        let clock = WindowsClock::new(Arc::clone(stop_event));
        let mut input = WindowsInput::new();
        let mut observer = ProgressEmitter { app: app.clone() };
        let result = run_observed(&profile, &clock, &mut input, stop, &mut rng, &mut observer);

        // Save the HUD position before clearing the running flag: the tray
        // quit path can exit the process as soon as `is_running()` is false.
        set_hud_visible(app, false);
        running.store(false, Ordering::Relaxed);
        let _ = app.emit(EVENT_STOPPED, RunReport::from_result(&result));
    }
}

/// Live progress forwarded to the UI.
#[derive(Clone, serde::Serialize)]
pub struct ProgressReport {
    pub clicks: u64,
    pub cps: f64,
    pub mean_interval_ms: Option<f64>,
    pub min_interval_ms: Option<f64>,
    pub max_interval_ms: Option<f64>,
}

struct ProgressEmitter {
    app: AppHandle,
}

impl RunObserver for ProgressEmitter {
    fn on_progress(&mut self, summary: &StatsSummary, cps: f64) {
        let _ = self.app.emit(
            EVENT_PROGRESS,
            ProgressReport {
                clicks: summary.clicks,
                cps,
                mean_interval_ms: summary.mean_interval.map(millis),
                min_interval_ms: summary.min_interval.map(millis),
                max_interval_ms: summary.max_interval.map(millis),
            },
        );
    }
}

/// Final report of a run.
#[derive(Clone, serde::Serialize)]
pub struct RunReport {
    pub stop_reason: String,
    pub error: Option<String>,
    pub clicks: u64,
    pub mean_interval_ms: Option<f64>,
    pub min_interval_ms: Option<f64>,
    pub max_interval_ms: Option<f64>,
    pub mean_cps: Option<f64>,
    pub elapsed_ms: u64,
    pub drift_ms: u64,
}

impl RunReport {
    fn from_result(result: &Result<RunOutcome, ProfileError>) -> Self {
        match result {
            Ok(outcome) => Self {
                stop_reason: stop_reason_name(outcome.stop_reason).to_owned(),
                error: match outcome.stop_reason {
                    StopReason::Error(error) => Some(error.to_string()),
                    _ => None,
                },
                clicks: outcome.stats.clicks,
                mean_interval_ms: outcome.stats.mean_interval.map(millis),
                min_interval_ms: outcome.stats.min_interval.map(millis),
                max_interval_ms: outcome.stats.max_interval.map(millis),
                mean_cps: outcome.stats.mean_cps,
                elapsed_ms: outcome.elapsed.as_millis() as u64,
                drift_ms: outcome.drift.as_millis() as u64,
            },
            Err(error) => Self {
                stop_reason: "invalid_profile".to_owned(),
                error: Some(error.to_string()),
                clicks: 0,
                mean_interval_ms: None,
                min_interval_ms: None,
                max_interval_ms: None,
                mean_cps: None,
                elapsed_ms: 0,
                drift_ms: 0,
            },
        }
    }
}

fn stop_reason_name(reason: StopReason) -> &'static str {
    match reason {
        StopReason::Requested => "requested",
        StopReason::ClickLimit => "click_limit",
        StopReason::RepeatCompleted => "repeat_completed",
        StopReason::Error(_) => "error",
    }
}

fn millis(duration: std::time::Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Saved HUD position in physical screen pixels.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct HudPosition {
    x: i32,
    y: i32,
}

fn hud_position_path() -> Result<std::path::PathBuf, AppError> {
    Ok(storage::data_dir()?.join("hud.json"))
}

fn load_hud_position() -> Option<HudPosition> {
    let Ok(path) = hud_position_path() else {
        return None;
    };
    match storage::load_json(&path) {
        Ok(position) => position,
        Err(error) => {
            tracing::warn!("could not read the HUD position, using the default: {error}");
            None
        }
    }
}

fn save_hud_position(position: HudPosition) {
    let Ok(path) = hud_position_path() else {
        return;
    };
    if let Err(error) = storage::save_json(&path, &position) {
        tracing::warn!("could not save the HUD position: {error}");
    }
}

/// Show or hide the floating HUD at its saved position (bottom center of the
/// primary monitor the first time).
fn set_hud_visible(app: &AppHandle, visible: bool) {
    let Some(hud) = app.get_webview_window("hud") else {
        return;
    };
    if visible {
        match load_hud_position() {
            Some(saved) => {
                let _ = hud.set_position(tauri::PhysicalPosition::new(saved.x, saved.y));
            }
            None => {
                if let Ok(Some(monitor)) = hud.primary_monitor() {
                    let screen = monitor.size();
                    let scale = monitor.scale_factor();
                    let size = hud
                        .outer_size()
                        .unwrap_or(tauri::PhysicalSize::new(280, 56));
                    let x = (i64::from(screen.width) - i64::from(size.width)) / 2;
                    let y = i64::from(screen.height)
                        - i64::from(size.height)
                        - i64::from((48.0 * scale) as u32);
                    let _ = hud.set_position(tauri::PhysicalPosition::new(
                        x.max(0) as i32,
                        y.max(0) as i32,
                    ));
                }
            }
        }
        if let Err(error) = show_no_activate(&hud) {
            tracing::warn!("could not show the HUD: {error}");
        }
    } else {
        if let Ok(position) = hud.outer_position() {
            save_hud_position(HudPosition {
                x: position.x,
                y: position.y,
            });
        }
        let _ = hud.hide();
    }
}
