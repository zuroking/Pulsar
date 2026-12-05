//! The click engine: executes a profile against a clock and an input backend.
//!
//! The engine is a unified sequence engine: every profile is a list of steps,
//! and the "simple mode" of the UI is just a one-step profile.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rand::{Rng, RngExt};

use crate::model::{
    ClickAction, MAX_DELAY_MS, MouseButton, Position, Profile, ProfileError, RepeatMode, Step,
};
use crate::ports::{Clock, InputBackend, InputError};
use crate::scheduler::DeadlineScheduler;
use crate::stats::{StatsCollector, StatsSummary};

/// Why a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// The stop flag was set (hotkey or UI).
    Requested,
    /// The profile's click limit was reached.
    ClickLimit,
    /// The repeat mode completed.
    RepeatCompleted,
    /// Input injection failed.
    Error(InputError),
}

/// The result of one engine run.
#[derive(Debug, Clone, PartialEq)]
pub struct RunOutcome {
    pub stop_reason: StopReason,
    pub stats: StatsSummary,
    pub elapsed: Duration,
    /// Time spent beyond the planned delays (stalls, overshoot). Zero means
    /// the run kept its schedule.
    pub drift: Duration,
    pub max_lateness: Duration,
    pub mean_lateness: Duration,
}

/// What the engine should do after a wait.
enum WaitOutcome {
    Continue,
    Stopped,
    RepeatDone,
}

/// Receives live progress from a run.
pub trait RunObserver {
    /// Called after each step, at most about every 100 ms of run time.
    fn on_progress(&mut self, summary: &StatsSummary, cps: f64);
}

impl RunObserver for () {
    fn on_progress(&mut self, _summary: &StatsSummary, _cps: f64) {}
}

/// How often progress is reported to the observer.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// Run `profile` until it stops, without live progress.
///
/// Returns [`ProfileError`] if the profile cannot run as written. The engine
/// never leaves a mouse button pressed: a stop requested during a hold
/// releases the button before returning.
pub fn run<C, I, R>(
    profile: &Profile,
    clock: &C,
    input: &mut I,
    stop: &AtomicBool,
    rng: &mut R,
) -> Result<RunOutcome, ProfileError>
where
    C: Clock,
    I: InputBackend,
    R: Rng,
{
    run_observed(profile, clock, input, stop, rng, &mut ())
}

/// Run `profile` until it stops, reporting progress to `observer`.
///
/// Returns [`ProfileError`] if the profile cannot run as written. The engine
/// never leaves a mouse button pressed: a stop requested during a hold
/// releases the button before returning.
pub fn run_observed<C, I, R, O>(
    profile: &Profile,
    clock: &C,
    input: &mut I,
    stop: &AtomicBool,
    rng: &mut R,
    observer: &mut O,
) -> Result<RunOutcome, ProfileError>
where
    C: Clock,
    I: InputBackend,
    R: Rng,
    O: RunObserver,
{
    profile.validate()?;
    let start = clock.now();
    let runner = Runner {
        profile,
        clock,
        input,
        stop,
        rng,
        observer,
        start,
        last_report: start,
        scheduler: DeadlineScheduler::new(start),
        stats: StatsCollector::new(),
        clicks: 0,
        cycle: 0,
    };
    Ok(runner.run())
}

/// Mutable state of one run, so the loop helpers share it without parameter
/// clumps.
struct Runner<'a, C, I, R, O> {
    profile: &'a Profile,
    clock: &'a C,
    input: &'a mut I,
    stop: &'a AtomicBool,
    rng: &'a mut R,
    observer: &'a mut O,
    start: Duration,
    last_report: Duration,
    scheduler: DeadlineScheduler,
    stats: StatsCollector,
    clicks: u64,
    cycle: u32,
}

impl<C, I, R, O> Runner<'_, C, I, R, O>
where
    C: Clock,
    I: InputBackend,
    R: Rng,
    O: RunObserver,
{
    fn run(mut self) -> RunOutcome {
        let profile = self.profile;
        let stop_reason = 'run: loop {
            if self.stop.load(Ordering::Relaxed) {
                break StopReason::Requested;
            }
            if matches!(profile.repeat, RepeatMode::Cycles { count } if self.cycle >= count) {
                break StopReason::RepeatCompleted;
            }

            for step in &profile.steps {
                if let Some(reason) = self.wait_or_stop(step.delay_before_ms) {
                    break 'run reason;
                }
                if self.stop.load(Ordering::Relaxed) {
                    break 'run StopReason::Requested;
                }
                if let Some(reason) = self.execute_step(step) {
                    break 'run reason;
                }
                if let Some(reason) = self.wait_or_stop(step.delay_after_ms) {
                    break 'run reason;
                }
                self.maybe_report();
            }

            self.cycle += 1;
        };

        let elapsed = self.clock.now().saturating_sub(self.start);
        RunOutcome {
            stop_reason,
            stats: self.stats.summary(),
            elapsed,
            drift: elapsed.saturating_sub(self.scheduler.planned()),
            max_lateness: self.scheduler.max_lateness(),
            mean_lateness: self.scheduler.mean_lateness(),
        }
    }

    /// Wait before or after a step; `Some` ends the run.
    fn wait_or_stop(&mut self, delay_ms: u64) -> Option<StopReason> {
        match self.wait_step(delay_ms) {
            WaitOutcome::Continue => None,
            WaitOutcome::Stopped => Some(StopReason::Requested),
            WaitOutcome::RepeatDone => Some(StopReason::RepeatCompleted),
        }
    }

    /// Push a progress snapshot to the observer at most every
    /// [`PROGRESS_INTERVAL`].
    fn maybe_report(&mut self) {
        let now = self.clock.now();
        if now.saturating_sub(self.last_report) < PROGRESS_INTERVAL {
            return;
        }
        self.last_report = now;
        let elapsed = now.saturating_sub(self.start);
        let span = elapsed.min(Duration::from_secs(1));
        let cps = if span.is_zero() {
            0.0
        } else {
            self.stats.cps_in_window(now, span)
        };
        self.observer.on_progress(&self.stats.summary(), cps);
    }

    /// Wait before or after a step, honouring a `Duration` repeat.
    fn wait_step(&mut self, delay_ms: u64) -> WaitOutcome {
        let delay = jittered(delay_ms, self.profile.jitter_percent, self.rng);
        let delay = match self.remaining() {
            Some(remaining) => delay.min(remaining),
            None => delay,
        };
        if !self.scheduler.wait(self.clock, delay, self.stop) {
            return WaitOutcome::Stopped;
        }
        match self.remaining() {
            Some(remaining) if remaining.is_zero() => WaitOutcome::RepeatDone,
            _ => WaitOutcome::Continue,
        }
    }

    /// Time left in a `Duration` repeat, if that is the repeat mode.
    fn remaining(&self) -> Option<Duration> {
        match self.profile.repeat {
            RepeatMode::Duration { ms } => Some(
                Duration::from_millis(ms)
                    .saturating_sub(self.clock.now().saturating_sub(self.start)),
            ),
            RepeatMode::Forever | RepeatMode::Cycles { .. } => None,
        }
    }

    /// One down/up pair. Returns whether the click limit is now reached.
    fn click(&mut self, button: MouseButton) -> Result<bool, InputError> {
        self.input.button_down(button)?;
        self.release(button)?;
        self.record_click();
        Ok(self.limit_reached())
    }

    /// Release a button, retrying once: a stuck button is worse than a lost
    /// error.
    fn release(&mut self, button: MouseButton) -> Result<(), InputError> {
        match self.input.button_up(button) {
            Ok(()) => Ok(()),
            Err(error) => {
                let _ = self.input.button_up(button);
                Err(error)
            }
        }
    }

    fn record_click(&mut self) {
        self.clicks += 1;
        self.stats.record_click(self.clock.now());
    }

    fn limit_reached(&self) -> bool {
        self.profile
            .click_limit
            .is_some_and(|limit| self.clicks >= limit)
    }

    /// Execute one step. Returns a reason when the run must end.
    fn execute_step(&mut self, step: &Step) -> Option<StopReason> {
        if let Position::Fixed { x, y } = step.position
            && let Err(error) = self.input.move_to(x, y)
        {
            return Some(StopReason::Error(error));
        }

        match step.action {
            ClickAction::Click => match self.click(step.button) {
                Err(error) => Some(StopReason::Error(error)),
                Ok(true) => Some(StopReason::ClickLimit),
                Ok(false) => None,
            },
            ClickAction::DoubleClick => {
                for _ in 0..2 {
                    if self.stop.load(Ordering::Relaxed) {
                        return Some(StopReason::Requested);
                    }
                    match self.click(step.button) {
                        Err(error) => return Some(StopReason::Error(error)),
                        Ok(true) => return Some(StopReason::ClickLimit),
                        Ok(false) => {}
                    }
                }
                None
            }
            ClickAction::Hold { duration_ms } => {
                let hold_for = match self.remaining() {
                    Some(remaining) => Duration::from_millis(duration_ms).min(remaining),
                    None => Duration::from_millis(duration_ms),
                };
                if let Err(error) = self.input.button_down(step.button) {
                    return Some(StopReason::Error(error));
                }
                let hold_start = self.clock.now();
                let completed = self
                    .clock
                    .sleep_until_interruptible(self.clock.now() + hold_for, self.stop);
                self.scheduler
                    .record_planned(self.clock.now().saturating_sub(hold_start));
                if let Err(error) = self.release(step.button) {
                    return Some(StopReason::Error(error));
                }
                self.record_click();
                if !completed {
                    return Some(StopReason::Requested);
                }
                if self.limit_reached() {
                    return Some(StopReason::ClickLimit);
                }
                None
            }
        }
    }
}

/// Apply uniform jitter in `[delay·(1−p), delay·(1+p)]`, capped at 24 h.
fn jittered<R: Rng>(delay_ms: u64, percent: u8, rng: &mut R) -> Duration {
    let base_us = delay_ms.saturating_mul(1000);
    if percent == 0 || base_us == 0 {
        return Duration::from_micros(base_us);
    }
    let p = f64::from(percent.min(100)) / 100.0;
    let factor = 1.0 + rng.random_range(-p..=p);
    let micros = (base_us as f64 * factor).max(0.0);
    Duration::from_micros(micros as u64).min(Duration::from_millis(MAX_DELAY_MS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn jitter_never_exceeds_the_delay_cap() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(5);
        let cap = Duration::from_millis(MAX_DELAY_MS);
        let mut clamped = false;
        for _ in 0..1_000 {
            let delay = jittered(MAX_DELAY_MS, 100, &mut rng);
            assert!(delay <= cap, "jittered delay {delay:?} exceeds {cap:?}");
            clamped |= delay == cap;
        }
        assert!(clamped, "the test never exercised the clamp");
    }
}
