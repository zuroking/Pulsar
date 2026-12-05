use pulsar_core::model::{
    ClickAction, MAX_DELAY_MS, MouseButton, Position, Profile, ProfileError, RepeatMode, Step,
};

fn click_step() -> Step {
    Step::new(Position::Cursor, MouseButton::Left, ClickAction::Click)
}

#[test]
fn profile_round_trips_through_json() {
    let profile = Profile::new(
        "gaming",
        vec![Step::new(
            Position::Fixed { x: -5, y: 10 },
            MouseButton::Right,
            ClickAction::Hold { duration_ms: 120 },
        )],
    );

    let json = serde_json::to_string(&profile).unwrap();
    let back: Profile = serde_json::from_str(&json).unwrap();

    assert_eq!(profile, back);
}

#[test]
fn every_repeat_mode_round_trips() {
    for repeat in [
        RepeatMode::Forever,
        RepeatMode::Cycles { count: 3 },
        RepeatMode::Duration { ms: 500 },
    ] {
        let mut profile = Profile::new("mode", vec![click_step()]);
        profile.repeat = repeat;

        let json = serde_json::to_string(&profile).unwrap();
        let back: Profile = serde_json::from_str(&json).unwrap();

        assert_eq!(profile, back, "mode {repeat:?} did not round-trip");
    }
}

#[test]
fn repeat_modes_serialize_with_the_documented_shape() {
    // ARCHITECTURE.md Deliberate Deviation #1.
    let forever = serde_json::to_value(RepeatMode::Forever).unwrap();
    assert_eq!(forever, serde_json::json!({ "mode": "forever" }));

    let cycles = serde_json::to_value(RepeatMode::Cycles { count: 3 }).unwrap();
    assert_eq!(cycles, serde_json::json!({ "mode": "cycles", "count": 3 }));

    let duration = serde_json::to_value(RepeatMode::Duration { ms: 500 }).unwrap();
    assert_eq!(
        duration,
        serde_json::json!({ "mode": "duration", "ms": 500 })
    );
}

#[test]
fn validation_rejects_bad_profiles() {
    let mut profile = Profile::new("test", Vec::new());
    assert_eq!(profile.validate(), Err(ProfileError::EmptySteps));

    profile.steps.push(click_step());
    assert_eq!(profile.validate(), Ok(()));

    profile.jitter_percent = 101;
    assert_eq!(profile.validate(), Err(ProfileError::JitterOutOfRange(101)));

    profile.jitter_percent = 0;
    profile.click_limit = Some(0);
    assert_eq!(profile.validate(), Err(ProfileError::ZeroClickLimit));

    profile.click_limit = None;
    profile.repeat = RepeatMode::Cycles { count: 0 };
    assert_eq!(profile.validate(), Err(ProfileError::ZeroCycles));

    profile.repeat = RepeatMode::Forever;
    profile.steps[0].delay_before_ms = MAX_DELAY_MS + 1;
    assert_eq!(
        profile.validate(),
        Err(ProfileError::DelayTooLong(MAX_DELAY_MS + 1))
    );
}

#[test]
fn validation_rejects_an_overlong_hold() {
    let mut profile = Profile::new(
        "hold",
        vec![Step::new(
            Position::Cursor,
            MouseButton::Left,
            ClickAction::Hold {
                duration_ms: MAX_DELAY_MS + 1,
            },
        )],
    );
    assert_eq!(
        profile.validate(),
        Err(ProfileError::DelayTooLong(MAX_DELAY_MS + 1))
    );

    profile.steps[0].action = ClickAction::Hold {
        duration_ms: MAX_DELAY_MS,
    };
    assert_eq!(profile.validate(), Ok(()));
}
