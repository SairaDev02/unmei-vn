//! The stage plugin's background transitions (stage plugin spec §8, §10, §11,
//! §13): the `transitions` map, `default_transition`, the flash cap and
//! `stage.transition.unknown`.

use unmei_engine::stage::{self, StageOutcome};

fn stage_ron(body: &str) -> String {
    format!(
        "(\n    format_version: 1,\n    positions: {{\n        \"far_left\": (x: -480.0, y: -120.0, scale: 1.0, layer: 0),\n        \"left\": (x: -240.0, y: -120.0, scale: 1.0, layer: 0),\n        \"center\": (x: 0.0, y: -120.0, scale: 1.0, layer: 0),\n        \"right\": (x: 240.0, y: -120.0, scale: 1.0, layer: 0),\n        \"far_right\": (x: 480.0, y: -120.0, scale: 1.0, layer: 0),\n    }},\n    auto: (spacing: 240.0, y: -120.0, scale: 1.0, layer: 0),\n{body}\n)"
    )
}

fn load(body: &str) -> StageOutcome {
    let text = stage_ron(body);
    stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", text.as_str())],
    ))
}

fn findings(outcome: &StageOutcome) -> Vec<(&str, String, &str)> {
    outcome
        .findings()
        .iter()
        .map(|finding| {
            (
                finding.file.as_str(),
                finding.path.to_string(),
                finding.rule.as_str(),
            )
        })
        .collect()
}

const FADE: &str = r#"{
    "fade": (
        from: (duration_ms: 400, easing: "linear", keyframes: [(opacity: 1.0), (opacity: 0.0)]),
        to: (duration_ms: 400, easing: "ease-in-out", keyframes: [(opacity: 0.0), (opacity: 1.0)]),
    ),
}"#;

#[test]
fn a_transition_pair_and_its_default_load_with_no_rest_rule() {
    let outcome = load(&format!(
        "    transitions: {FADE},\n    default_transition: \"fade\","
    ));
    assert_eq!(findings(&outcome), []);
    let stage = outcome.stage().expect("the transitions load");
    let fade = stage.transitions.get("fade").expect("fade is defined");
    assert_eq!(fade.from.duration_ms, 400);
    assert_eq!(fade.to.duration_ms, 400);
    assert_eq!(
        fade.from.keyframes.last().map(|frame| frame.opacity),
        Some(0.0)
    );
    assert_eq!(
        fade.to.keyframes.first().map(|frame| frame.opacity),
        Some(0.0)
    );
    assert!(fade.from.starts_at_rest(), "a `from` track starts at rest");
    assert!(
        !fade.from.ends_at_rest(),
        "a `from` track ends transparent, which no rest rule forbids"
    );
    assert!(
        !fade.to.starts_at_rest(),
        "a `to` track starts transparent, which no rest rule forbids"
    );
    assert_eq!(stage.transitions.default_name(), Some("fade"));
    assert!(stage.transition(None).is_some(), "the default applies");
    assert!(
        stage.transition(Some("fade")).is_some(),
        "the named one applies"
    );
    assert!(
        stage.transition(Some("slow")).is_none(),
        "an unknown name cuts"
    );
}

#[test]
fn a_without_a_default_transition_plays_no_transition() {
    let outcome = load(&format!("    transitions: {FADE},"));
    assert_eq!(findings(&outcome), []);
    let stage = outcome.stage().expect("the transitions load");
    assert_eq!(stage.transitions.default_name(), None);
    assert!(stage.transition(None).is_none());
    assert!(stage.transition(Some("fade")).is_some());
}

#[test]
fn a_default_transition_naming_no_entry_fails_the_plugin() {
    let outcome = load(&format!(
        "    transitions: {FADE},\n    default_transition: \"slow\","
    ));
    assert_eq!(
        findings(&outcome),
        [(
            "stage/stage.ron",
            "default_transition".to_string(),
            "stage.transition.unknown"
        )]
    );
    assert_eq!(outcome.stage(), None);
    assert_eq!(
        outcome.findings()[0].severity,
        unmei_engine::finding::Severity::Error
    );
}

#[test]
fn a_transition_field_the_format_does_not_accept_is_stage_parse() {
    let outcome = load(
        r#"    transitions: {
        "fade": (
            from: (duration_ms: 400, easing: "linear", keyframes: [()]),
            to: (duration_ms: 400, easing: "linear", keyframes: [()]),
            curve: "ease",
        ),
    },"#,
    );
    assert_eq!(
        findings(&outcome),
        [(
            "stage/stage.ron",
            "transitions.fade.curve".to_string(),
            "stage.parse"
        )]
    );
    assert_eq!(outcome.stage(), None);
}

#[test]
fn a_transition_track_flashing_over_three_a_second_is_stage_motion_flash() {
    let outcome = load(
        r#"    transitions: {
        "strobe": (
            from: (duration_ms: 400, easing: "linear", keyframes: [(opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0)]),
            to: (duration_ms: 400, easing: "linear", keyframes: [(), ()]),
        ),
    },"#,
    );
    assert_eq!(
        findings(&outcome),
        [(
            "stage/stage.ron",
            "transitions.strobe.from".to_string(),
            "stage.motion.flash"
        )]
    );
    assert_eq!(outcome.stage(), None);
}

#[test]
fn a_short_fade_transition_loads_clean() {
    let outcome = load(
        r#"    transitions: {
        "fade": (
            from: (duration_ms: 100, easing: "linear", keyframes: [(opacity: 1.0), (opacity: 0.0)]),
            to: (duration_ms: 100, easing: "linear", keyframes: [(opacity: 0.0), (opacity: 1.0)]),
        ),
    },"#,
    );
    assert_eq!(findings(&outcome), []);
    assert!(outcome.stage().is_some());
}

#[test]
fn a_short_transition_compares_its_whole_flash_count_to_three() {
    let three = load(
        r#"    transitions: {
        "three": (
            from: (duration_ms: 300, easing: "linear", keyframes: [(opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0)]),
            to: (duration_ms: 300, easing: "linear", keyframes: [(), ()]),
        ),
    },"#,
    );
    assert_eq!(
        findings(&three),
        [],
        "six alternating changes in 300 ms are three flashes and load clean"
    );

    let four = load(
        r#"    transitions: {
        "four": (
            from: (duration_ms: 300, easing: "linear", keyframes: [(opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0)]),
            to: (duration_ms: 300, easing: "linear", keyframes: [(), ()]),
        ),
    },"#,
    );
    assert_eq!(
        findings(&four),
        [(
            "stage/stage.ron",
            "transitions.four.from".to_string(),
            "stage.motion.flash"
        )],
        "eight alternating changes in 300 ms are four flashes"
    );
}

#[test]
fn a_transition_track_over_the_duration_cap_is_stage_cap() {
    let outcome = load(
        r#"    transitions: {
        "slow": (
            from: (duration_ms: 10001, easing: "linear", keyframes: [(), ()]),
            to: (duration_ms: 400, easing: "linear", keyframes: [(), ()]),
        ),
    },"#,
    );
    assert_eq!(
        findings(&outcome),
        [(
            "stage/stage.ron",
            "transitions.slow.from".to_string(),
            "stage.cap"
        )]
    );
    assert_eq!(outcome.stage(), None);
}
