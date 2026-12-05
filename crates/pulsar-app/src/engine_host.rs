//! Owns the engine worker thread and the shared run state.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use pulsar_core::clock::SystemClock;
use pulsar_core::engine::{RunObserver, RunOutcome, StopReason, run_observed};
use pulsar_core::model::{Profile, ProfileError};
use pulsar_core::stats::StatsSummary;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::AppError;
use crate::platform::windows::{HighResolutionTimer, WindowsInput, show_no_activate};

/// Event names shared with the frontend.
pub const EVENT_STARTED: &str = "engine://started";
pub const EVENT_PROGRESS: &str = "engine://progress";
pub const EVENT_STOPPED: &str = "engine://stopped";

enum EngineCommand {
    Start(Profile),
}

/// Handle to the engine worker.
pub struct EngineHost {
    sender: Sender<EngineCommand>,
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    last_profile: Mutex<Option<Profile>>,
}

impl EngineHost {
    /// Spawn the worker thread that executes runs one at a time.
    pub fn spawn(app: AppHandle) -> Self {
        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicBool::new(false));
        let host = Self {
            sender,
            stop: Arc::clone(&stop),
            running: Arc::clone(&running),
            last_profile: Mutex::new(None),
        };
        thread::spawn(move || worker(&receiver, &stop, &running, &app));
        host
    }

    /// Start a run with `profile`, stopping the current one first.
    pub fn start(&self, profile: Profile) -> Result<(), AppError> {
        profile.validate()?;
        self.stop();
        *self
            .last_profile
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(profile.clone());
        self.sender
            .send(EngineCommand::Start(profile))
            .map_err(|error| AppError::EngineUnavailable(error.to_string()))
    }

    /// Ask the engine to stop; safe to call from any thread.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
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
            && let Err(error) = self.sender.send(EngineCommand::Start(profile))
        {
            eprintln!("warning: could not restart the last profile: {error}");
        }
    }
}

fn worker(
    receiver: &Receiver<EngineCommand>,
    stop: &AtomicBool,
    running: &AtomicBool,
    app: &AppHandle,
) {
    let mut rng = rand::rng();
    while let Ok(EngineCommand::Start(profile)) = receiver.recv() {
        stop.store(false, Ordering::Relaxed);
        running.store(true, Ordering::Relaxed);
        let _ = app.emit(EVENT_STARTED, ());
        set_hud_visible(app, true);

        // 1 ms timer resolution for accurate pacing and fast stops.
        let _timer = HighResolutionTimer::acquire();
        let clock = SystemClock::new();
        let mut input = WindowsInput::new();
        let mut observer = ProgressEmitter { app: app.clone() };
        let result = run_observed(&profile, &clock, &mut input, stop, &mut rng, &mut observer);

        running.store(false, Ordering::Relaxed);
        set_hud_visible(app, false);
        let _ = app.emit(EVENT_STOPPED, RunReport::from_result(&result));
    }
}

/// Live progress forwarded to the UI.
#[derive(Clone, serde::Serialize)]
pub struct ProgressReport {
    pub clicks: u64,
    pub cps: f64,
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

/// Show or hide the floating HUD. It is placed at the bottom center of the
/// primary monitor the first time it appears; afterwards the user's drag
/// position is kept.
fn set_hud_visible(app: &AppHandle, visible: bool) {
    use std::sync::atomic::AtomicBool;

    static HUD_PLACED: AtomicBool = AtomicBool::new(false);

    let Some(hud) = app.get_webview_window("hud") else {
        return;
    };
    if visible {
        if !HUD_PLACED.load(Ordering::Relaxed)
            && let Ok(Some(monitor)) = hud.primary_monitor()
        {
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
            HUD_PLACED.store(true, Ordering::Relaxed);
        }
        if let Err(error) = show_no_activate(&hud) {
            eprintln!("warning: could not show the HUD: {error}");
        }
    } else {
        let _ = hud.hide();
    }
}
