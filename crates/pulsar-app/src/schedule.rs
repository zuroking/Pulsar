//! One-shot scheduled runs: start at a wall-clock time, optionally stop
//! after a duration.

use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pulsar_core::model::Profile;
use tauri::{AppHandle, Emitter};

use crate::engine_host::EngineHost;

/// Event names shared with the frontend.
pub const EVENT_ARMED: &str = "schedule://armed";
pub const EVENT_FIRED: &str = "schedule://fired";
pub const EVENT_FINISHED: &str = "schedule://finished";
pub const EVENT_CANCELLED: &str = "schedule://cancelled";
pub const EVENT_FAILED: &str = "schedule://failed";

/// How often the scheduler thread wakes to check time and commands.
const TICK: Duration = Duration::from_millis(50);

enum ScheduleCommand {
    Arm {
        start_at_ms: u64,
        duration_ms: Option<u64>,
        profile: Profile,
    },
    Cancel,
}

struct Armed {
    start_at_ms: u64,
    duration_ms: Option<u64>,
    profile: Profile,
}

/// Handle to the scheduler thread.
#[derive(Debug, Clone)]
pub struct Scheduler {
    sender: Sender<ScheduleCommand>,
}

impl Scheduler {
    /// Spawn the scheduler thread that runs at most one armed schedule.
    pub fn spawn(host: Arc<EngineHost>, app: AppHandle) -> Self {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut armed: Option<Armed> = None;
            let mut run_ends_at: Option<u64> = None;
            loop {
                // Wake exactly at the run's stop deadline, otherwise on the tick.
                let timeout = match run_ends_at {
                    Some(end) => Duration::from_millis(end.saturating_sub(now_ms())).min(TICK),
                    None => TICK,
                };
                match receiver.recv_timeout(timeout) {
                    Ok(ScheduleCommand::Arm {
                        start_at_ms,
                        duration_ms,
                        profile,
                    }) => {
                        run_ends_at = None;
                        armed = Some(Armed {
                            start_at_ms,
                            duration_ms,
                            profile,
                        });
                        let _ = app.emit(EVENT_ARMED, start_at_ms);
                    }
                    Ok(ScheduleCommand::Cancel) => {
                        let was_running = run_ends_at.is_some();
                        armed = None;
                        run_ends_at = None;
                        if was_running {
                            host.stop();
                        }
                        let _ = app.emit(EVENT_CANCELLED, ());
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }

                let now = now_ms();
                if let Some(end) = run_ends_at
                    && now >= end
                {
                    host.stop();
                    run_ends_at = None;
                    let _ = app.emit(EVENT_FINISHED, ());
                }
                if let Some(schedule) = &armed
                    && now >= schedule.start_at_ms
                {
                    match host.start(schedule.profile.clone()) {
                        Ok(()) => {
                            let _ = app.emit(EVENT_FIRED, ());
                            run_ends_at = schedule
                                .duration_ms
                                .map(|duration| now.saturating_add(duration));
                        }
                        Err(error) => {
                            // The UI must not keep believing the run is armed.
                            let _ = app.emit(EVENT_FAILED, error.to_string());
                        }
                    }
                    armed = None;
                }
            }
        });
        Self { sender }
    }

    /// Arm a run at `start_at_ms` (Unix epoch milliseconds).
    pub fn arm(
        &self,
        start_at_ms: u64,
        duration_ms: Option<u64>,
        profile: Profile,
    ) -> Result<(), String> {
        self.sender
            .send(ScheduleCommand::Arm {
                start_at_ms,
                duration_ms,
                profile,
            })
            .map_err(|error| error.to_string())
    }

    /// Cancel the armed or running schedule.
    pub fn cancel(&self) -> Result<(), String> {
        self.sender
            .send(ScheduleCommand::Cancel)
            .map_err(|error| error.to_string())
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since_epoch| u64::try_from(since_epoch.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}
