//! One-shot scheduled runs: start at a wall-clock time.
//!
//! A schedule with a duration starts the profile with
//! [`RepeatMode::Duration`], so the engine stops its own run. The scheduler
//! never stops a run it did not start.

use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pulsar_core::model::{Profile, RepeatMode};
use tauri::{AppHandle, Emitter};

use crate::engine_host::EngineHost;

/// Event names shared with the frontend.
pub const EVENT_ARMED: &str = "schedule://armed";
pub const EVENT_FIRED: &str = "schedule://fired";
pub const EVENT_CANCELLED: &str = "schedule://cancelled";
pub const EVENT_FAILED: &str = "schedule://failed";

/// How often the scheduler thread wakes to check the wall clock.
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
            loop {
                match receiver.recv_timeout(TICK) {
                    Ok(ScheduleCommand::Arm {
                        start_at_ms,
                        duration_ms,
                        profile,
                    }) => {
                        armed = Some(Armed {
                            start_at_ms,
                            duration_ms,
                            profile,
                        });
                        let _ = app.emit(EVENT_ARMED, start_at_ms);
                    }
                    Ok(ScheduleCommand::Cancel) => {
                        armed = None;
                        let _ = app.emit(EVENT_CANCELLED, ());
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }

                if let Some(schedule) = &armed
                    && now_ms() >= schedule.start_at_ms
                {
                    let mut profile = schedule.profile.clone();
                    if let Some(duration) = schedule.duration_ms {
                        profile.repeat = RepeatMode::Duration { ms: duration };
                    }
                    match host.start(profile) {
                        Ok(()) => {
                            let _ = app.emit(EVENT_FIRED, ());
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

    /// Cancel the armed schedule (a run that already started keeps going).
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
