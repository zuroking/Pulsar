use std::time::Duration;

use pulsar_core::stats::StatsCollector;

const MS: Duration = Duration::from_millis(1);

#[test]
fn aggregates_intervals_incrementally() {
    let mut stats = StatsCollector::new();
    for at in [100, 110, 120] {
        stats.record_click(MS * at);
    }

    let summary = stats.summary();
    assert_eq!(summary.clicks, 3);
    assert_eq!(summary.mean_interval, Some(MS * 10));
    assert_eq!(summary.min_interval, Some(MS * 10));
    assert_eq!(summary.max_interval, Some(MS * 10));
    let cps = summary.mean_cps.expect("cps available");
    assert!((cps - 100.0).abs() < 1e-9, "cps was {cps}");
}

#[test]
fn one_click_has_no_interval_stats() {
    let mut stats = StatsCollector::new();
    stats.record_click(Duration::ZERO);

    let summary = stats.summary();
    assert_eq!(summary.clicks, 1);
    assert_eq!(summary.mean_interval, None);
    assert_eq!(summary.min_interval, None);
    assert_eq!(summary.max_interval, None);
    assert_eq!(summary.mean_cps, None);
}

#[test]
fn old_timestamps_are_pruned_from_the_live_window() {
    let mut stats = StatsCollector::new();
    // One click per second for two minutes.
    for second in 0..=120u64 {
        stats.record_click(Duration::from_secs(second));
    }

    // The 60 s window can hold at most 61 timestamps.
    assert!(stats.retained() <= 61, "retained {}", stats.retained());
    assert_eq!(stats.clicks(), 121);
}

#[test]
fn cps_in_window_counts_only_recent_clicks() {
    let mut stats = StatsCollector::new();
    for at in [
        Duration::ZERO,
        Duration::from_secs(30),
        Duration::from_secs(61),
    ] {
        stats.record_click(at);
    }

    let now = Duration::from_secs(61);
    let cps = stats.cps_in_window(now, Duration::from_secs(60));
    // Clicks at 30 s and 61 s fall into the window, none at 0 s.
    assert!((cps - 2.0 / 60.0).abs() < 1e-9, "cps was {cps}");

    assert_eq!(stats.cps_in_window(now, Duration::ZERO), 0.0);
}
