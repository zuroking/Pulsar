use std::sync::atomic::AtomicBool;
use std::time::Duration;

use pulsar_core::clock::VirtualClock;
use pulsar_core::ports::Clock;
use pulsar_core::scheduler::DeadlineScheduler;

#[test]
fn waits_land_exactly_on_deadlines() {
    let clock = VirtualClock::new();
    let stop = AtomicBool::new(false);
    let mut scheduler = DeadlineScheduler::new(clock.now());

    for _ in 0..100 {
        assert!(scheduler.wait(&clock, Duration::from_millis(7), &stop));
    }

    assert_eq!(clock.now(), Duration::from_millis(700));
    assert_eq!(scheduler.planned(), Duration::from_millis(700));
    assert_eq!(scheduler.max_lateness(), Duration::ZERO);
}

#[test]
fn ten_thousand_waits_accumulate_no_drift() {
    let clock = VirtualClock::new();
    let stop = AtomicBool::new(false);
    let mut scheduler = DeadlineScheduler::new(clock.now());

    for _ in 0..10_000 {
        assert!(scheduler.wait(&clock, Duration::from_millis(7), &stop));
    }

    assert_eq!(clock.now(), Duration::from_millis(70_000));
    assert_eq!(scheduler.max_lateness(), Duration::ZERO);
    assert_eq!(scheduler.mean_lateness(), Duration::ZERO);
}

#[test]
fn re_anchors_instead_of_bursting_after_a_stall() {
    let clock = VirtualClock::new();
    let stop = AtomicBool::new(false);
    let mut scheduler = DeadlineScheduler::new(clock.now());

    // The system stalled for 25 ms, more than two 10 ms delays.
    clock.advance(Duration::from_millis(25));

    assert!(scheduler.wait(&clock, Duration::from_millis(10), &stop));
    // The missed deadline was dropped and the anchor reset to now.
    assert_eq!(clock.now(), Duration::from_millis(25));

    // The next wait is scheduled from the new anchor, not from the old one.
    assert!(scheduler.wait(&clock, Duration::from_millis(10), &stop));
    assert_eq!(clock.now(), Duration::from_millis(35));
    // Both requested waits count as planned; the 15 ms stall stays visible
    // as elapsed time beyond the plan.
    assert_eq!(scheduler.planned(), Duration::from_millis(20));
}

#[test]
fn zero_delay_does_not_reset_the_anchor() {
    let clock = VirtualClock::new();
    let stop = AtomicBool::new(false);
    let mut scheduler = DeadlineScheduler::new(clock.now());

    // The system is already 5 ms late.
    clock.advance(Duration::from_millis(5));

    // A zero-delay wait must not re-anchor to now...
    assert!(scheduler.wait(&clock, Duration::ZERO, &stop));
    // ...so the next wait still lands 10 ms after the original anchor.
    assert!(scheduler.wait(&clock, Duration::from_millis(10), &stop));
    assert_eq!(clock.now(), Duration::from_millis(10));
}

#[test]
fn wait_reports_a_pending_stop() {
    let clock = VirtualClock::new();
    let stop = AtomicBool::new(true);
    let mut scheduler = DeadlineScheduler::new(clock.now());

    assert!(!scheduler.wait(&clock, Duration::from_millis(10), &stop));
    // Time did not advance past the stop.
    assert_eq!(clock.now(), Duration::ZERO);
}
