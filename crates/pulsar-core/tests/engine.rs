use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pulsar_core::clock::VirtualClock;
use pulsar_core::engine::{RunObserver, StopReason, run, run_observed};
use pulsar_core::model::{
    ClickAction, MouseButton, Position, Profile, ProfileError, RepeatMode, Step,
};
use pulsar_core::ports::{Clock, InputBackend, InputError};
use pulsar_core::stats::StatsSummary;
use pulsar_core::testing::{RecordedEvent, RecordingBackend};
use rand::SeedableRng;
use rand::rngs::StdRng;

fn click_step(delay_before_ms: u64, delay_after_ms: u64) -> Step {
    Step {
        position: Position::Cursor,
        button: MouseButton::Left,
        action: ClickAction::Click,
        delay_before_ms,
        delay_after_ms,
    }
}

fn profile(steps: Vec<Step>, repeat: RepeatMode) -> Profile {
    let mut profile = Profile::new("test", steps);
    profile.repeat = repeat;
    profile
}

fn seeded_rng() -> StdRng {
    StdRng::seed_from_u64(7)
}

#[test]
fn clicks_follow_the_interval() {
    let clock = VirtualClock::new();
    let mut input = RecordingBackend::new();
    let stop = AtomicBool::new(false);
    let mut rng = seeded_rng();
    let profile = profile(vec![click_step(10, 0)], RepeatMode::Cycles { count: 5 });

    let outcome = run(&profile, &clock, &mut input, &stop, &mut rng).expect("engine should run");

    assert_eq!(outcome.stop_reason, StopReason::RepeatCompleted);
    assert_eq!(outcome.stats.clicks, 5);
    assert_eq!(clock.now(), Duration::from_millis(50));
    assert_eq!(outcome.drift, Duration::ZERO);
    assert_eq!(outcome.max_lateness, Duration::ZERO);
    assert_eq!(outcome.mean_lateness, Duration::ZERO);
}

#[test]
fn sequence_executes_steps_in_order() {
    let clock = VirtualClock::new();
    let mut input = RecordingBackend::new();
    let stop = AtomicBool::new(false);
    let mut rng = seeded_rng();

    let mut first = click_step(5, 0);
    first.position = Position::Fixed { x: 10, y: 20 };
    let mut second = click_step(7, 0);
    second.position = Position::Fixed { x: -30, y: 40 };
    second.button = MouseButton::Right;
    let mut third = click_step(9, 0);
    third.position = Position::Fixed { x: 0, y: 0 };
    third.button = MouseButton::Middle;
    let profile = profile(vec![first, second, third], RepeatMode::Cycles { count: 1 });

    let outcome = run(&profile, &clock, &mut input, &stop, &mut rng).expect("engine should run");

    assert_eq!(outcome.stop_reason, StopReason::RepeatCompleted);
    assert_eq!(
        input.events(),
        &[
            RecordedEvent::Move { x: 10, y: 20 },
            RecordedEvent::Down(MouseButton::Left),
            RecordedEvent::Up(MouseButton::Left),
            RecordedEvent::Move { x: -30, y: 40 },
            RecordedEvent::Down(MouseButton::Right),
            RecordedEvent::Up(MouseButton::Right),
            RecordedEvent::Move { x: 0, y: 0 },
            RecordedEvent::Down(MouseButton::Middle),
            RecordedEvent::Up(MouseButton::Middle),
        ]
    );
    assert_eq!(clock.now(), Duration::from_millis(21));
}

#[test]
fn click_limit_stops_the_run() {
    let clock = VirtualClock::new();
    let mut input = RecordingBackend::new();
    let stop = AtomicBool::new(false);
    let mut rng = seeded_rng();
    let mut profile = profile(vec![click_step(10, 0)], RepeatMode::Cycles { count: 10 });
    profile.click_limit = Some(3);

    let outcome = run(&profile, &clock, &mut input, &stop, &mut rng).expect("engine should run");

    assert_eq!(outcome.stop_reason, StopReason::ClickLimit);
    assert_eq!(outcome.stats.clicks, 3);
    assert_eq!(clock.now(), Duration::from_millis(30));
}

#[test]
fn duration_repeat_stops_on_time() {
    let clock = VirtualClock::new();
    let mut input = RecordingBackend::new();
    let stop = AtomicBool::new(false);
    let mut rng = seeded_rng();
    let profile = profile(vec![click_step(10, 0)], RepeatMode::Duration { ms: 35 });

    let outcome = run(&profile, &clock, &mut input, &stop, &mut rng).expect("engine should run");

    assert_eq!(outcome.stop_reason, StopReason::RepeatCompleted);
    assert_eq!(outcome.stats.clicks, 3);
    assert_eq!(clock.now(), Duration::from_millis(35));
}

#[test]
fn duration_repeat_clamps_a_hold() {
    let clock = VirtualClock::new();
    let mut input = RecordingBackend::new();
    let stop = AtomicBool::new(false);
    let mut rng = seeded_rng();
    let mut step = click_step(0, 0);
    step.action = ClickAction::Hold { duration_ms: 500 };
    let profile = profile(vec![step], RepeatMode::Duration { ms: 50 });

    let outcome = run(&profile, &clock, &mut input, &stop, &mut rng).expect("engine should run");

    assert_eq!(outcome.stop_reason, StopReason::RepeatCompleted);
    assert_eq!(clock.now(), Duration::from_millis(50));
    assert_eq!(outcome.drift, Duration::ZERO);
    assert_eq!(
        input.events(),
        &[
            RecordedEvent::Down(MouseButton::Left),
            RecordedEvent::Up(MouseButton::Left),
        ]
    );
}

#[test]
fn double_click_sends_two_pairs() {
    let clock = VirtualClock::new();
    let mut input = RecordingBackend::new();
    let stop = AtomicBool::new(false);
    let mut rng = seeded_rng();
    let mut step = click_step(0, 0);
    step.action = ClickAction::DoubleClick;
    let profile = profile(vec![step], RepeatMode::Cycles { count: 1 });

    let outcome = run(&profile, &clock, &mut input, &stop, &mut rng).expect("engine should run");

    assert_eq!(
        input.events(),
        &[
            RecordedEvent::Down(MouseButton::Left),
            RecordedEvent::Up(MouseButton::Left),
            RecordedEvent::Down(MouseButton::Left),
            RecordedEvent::Up(MouseButton::Left),
        ]
    );
    assert_eq!(outcome.stats.clicks, 2);
}

#[test]
fn zero_delay_profile_runs_instantly() {
    let clock = VirtualClock::new();
    let mut input = RecordingBackend::new();
    let stop = AtomicBool::new(false);
    let mut rng = seeded_rng();
    let profile = profile(vec![click_step(0, 0)], RepeatMode::Cycles { count: 3 });

    let outcome = run(&profile, &clock, &mut input, &stop, &mut rng).expect("engine should run");

    assert_eq!(outcome.stop_reason, StopReason::RepeatCompleted);
    assert_eq!(outcome.stats.clicks, 3);
    assert_eq!(clock.now(), Duration::ZERO);
}

#[test]
fn jitter_stays_within_bounds_for_every_percent() {
    let mut rng = StdRng::seed_from_u64(11);
    for percent in 0..=100u8 {
        let clock = VirtualClock::new();
        let mut input = RecordingBackend::new();
        let stop = AtomicBool::new(false);
        let mut profile = profile(vec![click_step(10, 0)], RepeatMode::Cycles { count: 40 });
        profile.jitter_percent = percent;

        let outcome =
            run(&profile, &clock, &mut input, &stop, &mut rng).expect("engine should run");
        let summary = outcome.stats;
        let min = summary.min_interval.expect("intervals recorded");
        let max = summary.max_interval.expect("intervals recorded");

        // One microsecond of slack for floating-point truncation.
        let low = Duration::from_micros(100 * u64::from(100 - percent))
            .saturating_sub(Duration::from_micros(1));
        let high = Duration::from_micros(100 * u64::from(100 + percent)) + Duration::from_micros(1);
        assert!(min >= low, "jitter {percent}%: min {min:?} < {low:?}");
        assert!(max <= high, "jitter {percent}%: max {max:?} > {high:?}");
    }
}

/// A backend that trips the stop flag on the Nth button press and remembers
/// the exact instant it did.
struct StopOnDownBackend<'a> {
    inner: RecordingBackend,
    stop: Arc<AtomicBool>,
    clock: &'a VirtualClock,
    stopped_at: Option<Duration>,
    downs: usize,
    stop_after: usize,
}

impl InputBackend for StopOnDownBackend<'_> {
    fn move_to(&mut self, x: i32, y: i32) -> Result<(), InputError> {
        self.inner.move_to(x, y)
    }

    fn button_down(&mut self, button: MouseButton) -> Result<(), InputError> {
        self.inner.button_down(button)?;
        self.downs += 1;
        if self.downs == self.stop_after {
            self.stopped_at = Some(self.clock.now());
            self.stop.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    fn button_up(&mut self, button: MouseButton) -> Result<(), InputError> {
        self.inner.button_up(button)
    }
}

#[test]
fn stop_flag_ends_the_run_within_five_milliseconds() {
    let clock = VirtualClock::new();
    let stop = Arc::new(AtomicBool::new(false));
    let mut input = StopOnDownBackend {
        inner: RecordingBackend::new(),
        stop: Arc::clone(&stop),
        clock: &clock,
        stopped_at: None,
        downs: 0,
        stop_after: 2,
    };
    let mut rng = seeded_rng();
    let profile = profile(vec![click_step(10, 0)], RepeatMode::Cycles { count: 100 });

    let outcome = run(&profile, &clock, &mut input, &stop, &mut rng).expect("engine should run");

    assert_eq!(outcome.stop_reason, StopReason::Requested);
    assert_eq!(outcome.stats.clicks, 2);
    let stopped_at = input.stopped_at.expect("stop was triggered");
    assert!(
        outcome.elapsed.saturating_sub(stopped_at) < Duration::from_millis(5),
        "latency {:?}",
        outcome.elapsed.saturating_sub(stopped_at)
    );
    // No input events after the stop: exactly two down/up pairs.
    assert_eq!(input.inner.events().len(), 4);
    assert_eq!(
        input.inner.events().last(),
        Some(&RecordedEvent::Up(MouseButton::Left))
    );
}

#[test]
fn stop_during_hold_releases_the_button() {
    let clock = VirtualClock::new();
    let stop = Arc::new(AtomicBool::new(false));
    let mut input = StopOnDownBackend {
        inner: RecordingBackend::new(),
        stop: Arc::clone(&stop),
        clock: &clock,
        stopped_at: None,
        downs: 0,
        stop_after: 1,
    };
    let mut rng = seeded_rng();
    let mut step = click_step(0, 0);
    step.action = ClickAction::Hold { duration_ms: 500 };
    let profile = profile(vec![step], RepeatMode::Forever);

    let outcome = run(&profile, &clock, &mut input, &stop, &mut rng).expect("engine should run");

    assert_eq!(outcome.stop_reason, StopReason::Requested);
    assert_eq!(
        input.inner.events().last(),
        Some(&RecordedEvent::Up(MouseButton::Left))
    );
    let stopped_at = input.stopped_at.expect("stop was triggered");
    assert!(
        clock.now().saturating_sub(stopped_at) < Duration::from_millis(5),
        "hold stop latency {:?}",
        clock.now().saturating_sub(stopped_at)
    );
    assert_eq!(outcome.drift, Duration::ZERO);
}

#[test]
fn input_errors_end_the_run() {
    struct FailingBackend;

    impl InputBackend for FailingBackend {
        fn move_to(&mut self, _x: i32, _y: i32) -> Result<(), InputError> {
            Ok(())
        }

        fn button_down(&mut self, _button: MouseButton) -> Result<(), InputError> {
            Err(InputError::Rejected)
        }

        fn button_up(&mut self, _button: MouseButton) -> Result<(), InputError> {
            Ok(())
        }
    }

    let clock = VirtualClock::new();
    let stop = AtomicBool::new(false);
    let mut input = FailingBackend;
    let mut rng = seeded_rng();
    let profile = profile(vec![click_step(0, 0)], RepeatMode::Forever);

    let outcome = run(&profile, &clock, &mut input, &stop, &mut rng).expect("engine should run");

    assert_eq!(outcome.stop_reason, StopReason::Error(InputError::Rejected));
    assert_eq!(outcome.stats.clicks, 0);
}

#[test]
fn invalid_profile_is_rejected() {
    let clock = VirtualClock::new();
    let mut input = RecordingBackend::new();
    let stop = AtomicBool::new(false);
    let mut rng = seeded_rng();
    let profile = profile(Vec::new(), RepeatMode::Forever);

    let result = run(&profile, &clock, &mut input, &stop, &mut rng);

    assert_eq!(result, Err(ProfileError::EmptySteps));
    assert!(input.events().is_empty());
}

struct CountingObserver {
    calls: usize,
    last: Option<(StatsSummary, f64)>,
}

impl RunObserver for CountingObserver {
    fn on_progress(&mut self, summary: &StatsSummary, cps: f64) {
        self.calls += 1;
        self.last = Some((summary.clone(), cps));
    }
}

#[test]
fn progress_is_reported_while_running() {
    let clock = VirtualClock::new();
    let mut input = RecordingBackend::new();
    let stop = AtomicBool::new(false);
    let mut rng = seeded_rng();
    let mut observer = CountingObserver {
        calls: 0,
        last: None,
    };
    let profile = profile(vec![click_step(10, 0)], RepeatMode::Cycles { count: 10 });

    let outcome = run_observed(&profile, &clock, &mut input, &stop, &mut rng, &mut observer)
        .expect("engine should run");

    // 100 ms of run time at a 100 ms report interval: exactly one report.
    assert_eq!(observer.calls, 1);
    let (summary, cps) = observer.last.expect("a report was delivered");
    assert_eq!(summary.clicks, outcome.stats.clicks);
    assert!((cps - 100.0).abs() < 1e-6, "cps was {cps}");
}
