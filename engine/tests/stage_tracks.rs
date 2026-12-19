//! The stage plugin's sprite tracks (stage plugin spec §7, §10, §11, §13):
//! parsing, the rest rules, the flash cap and the track caps.

use unmei_engine::motion::{Easing, Keyframe};
use unmei_engine::stage::{self, MoveTrack, StageOutcome, Tracks};

fn stage_ron(tracks: &str) -> String {
    format!(
        "(\n    format_version: 1,\n    positions: {{\n        \"far_left\": (x: -480.0, y: -120.0, scale: 1.0, layer: 0),\n        \"left\": (x: -240.0, y: -120.0, scale: 1.0, layer: 0),\n        \"center\": (x: 0.0, y: -120.0, scale: 1.0, layer: 0),\n        \"right\": (x: 240.0, y: -120.0, scale: 1.0, layer: 0),\n        \"far_right\": (x: 480.0, y: -120.0, scale: 1.0, layer: 0),\n    }},\n    auto: (spacing: 240.0, y: -120.0, scale: 1.0, layer: 0),\n    tracks: {tracks},\n)"
    )
}

fn load(tracks: &str) -> StageOutcome {
    let text = stage_ron(tracks);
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

#[test]
fn the_three_sprite_tracks_parse_with_neutral_omitted_properties() {
    let outcome = load(
        r#"(
    appear: (
        duration_ms: 400,
        easing: "ease-in-out",
        keyframes: [(opacity: 0.0, x: -20.0), (y: 10.0), ()],
    ),
    hide: (
        duration_ms: 500,
        easing: "linear",
        keyframes: [(), (opacity: 0.0)],
    ),
    move: (duration_ms: 300, easing: "linear"),
)"#,
    );
    assert_eq!(findings(&outcome), []);
    let stage = outcome.stage().expect("the tracks load");
    let appear = stage.tracks.appear.as_ref().expect("appear is defined");
    assert_eq!(appear.duration_ms, 400);
    assert_eq!(appear.easing, Easing::EaseInOut);
    assert_eq!(
        appear.keyframes,
        [
            Keyframe {
                opacity: 0.0,
                x: -20.0,
                y: 0.0,
                scale: 1.0,
                rotation_deg: 0.0,
            },
            Keyframe {
                y: 10.0,
                ..Keyframe::REST
            },
            Keyframe::REST,
        ]
    );
    assert!(appear.ends_at_rest());
    let hide = stage.tracks.hide.as_ref().expect("hide is defined");
    assert_eq!(hide.duration_ms, 500);
    assert_eq!(hide.easing, Easing::Linear);
    assert!(hide.starts_at_rest());
    assert_eq!(
        stage.tracks.move_track,
        Some(MoveTrack {
            duration_ms: 300,
            easing: Easing::Linear,
        })
    );
    assert_eq!(stage.tracks, stage.tracks.clone());
}

#[test]
fn a_plugin_without_tracks_has_none() {
    let text = "(\n    format_version: 1,\n    positions: {\n        \"far_left\": (x: -480.0, y: -120.0, scale: 1.0, layer: 0),\n        \"left\": (x: -240.0, y: -120.0, scale: 1.0, layer: 0),\n        \"center\": (x: 0.0, y: -120.0, scale: 1.0, layer: 0),\n        \"right\": (x: 240.0, y: -120.0, scale: 1.0, layer: 0),\n        \"far_right\": (x: 480.0, y: -120.0, scale: 1.0, layer: 0),\n    },\n    auto: (spacing: 240.0, y: -120.0, scale: 1.0, layer: 0),\n)";
    let outcome = stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", text)],
    ));
    assert_eq!(findings(&outcome), []);
    assert_eq!(outcome.stage().expect("loads").tracks, Tracks::NONE);
}

#[test]
fn appear_must_end_at_rest_and_hide_must_start_at_rest() {
    let outcome = load(
        r#"(
    appear: (duration_ms: 1000, easing: "linear", keyframes: [(opacity: 0.5)]),
)"#,
    );
    assert_eq!(
        findings(&outcome),
        [(
            "stage/stage.ron",
            "tracks.appear".to_string(),
            "stage.motion.rest"
        )]
    );
    assert!(outcome.stage().is_none(), "a failed track fails the plugin");

    let outcome = load(
        r#"(
    hide: (duration_ms: 1000, easing: "linear", keyframes: [(x: 5.0), ()]),
)"#,
    );
    assert_eq!(
        findings(&outcome),
        [(
            "stage/stage.ron",
            "tracks.hide".to_string(),
            "stage.motion.rest"
        )]
    );

    let outcome = load(
        r#"(
    appear: (duration_ms: 1000, easing: "linear", keyframes: [(opacity: 0.0), ()]),
    hide: (duration_ms: 1000, easing: "linear", keyframes: [(), (opacity: 0.0)]),
)"#,
    );
    assert_eq!(findings(&outcome), []);
}

#[test]
fn more_than_three_flashes_a_second_is_stage_motion_flash() {
    let outcome = load(
        r#"(
    appear: (
        duration_ms: 1000,
        easing: "linear",
        keyframes: [
            (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0),
            (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0),
            (opacity: 1.0),
        ],
    ),
)"#,
    );
    assert_eq!(
        findings(&outcome),
        [(
            "stage/stage.ron",
            "tracks.appear".to_string(),
            "stage.motion.flash"
        )]
    );

    let outcome = load(
        r#"(
    appear: (
        duration_ms: 1000,
        easing: "linear",
        keyframes: [
            (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0),
            (opacity: 1.0),
        ],
    ),
)"#,
    );
    assert_eq!(findings(&outcome), []);

    let outcome = load(
        r#"(
    appear: (
        duration_ms: 500,
        easing: "linear",
        keyframes: [
            (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0),
            (opacity: 1.0),
        ],
    ),
)"#,
    );
    assert_eq!(
        findings(&outcome),
        [],
        "a track shorter than a second compares its whole two flashes to the cap of three"
    );
}

#[test]
fn a_short_track_compares_its_whole_flash_count_to_three() {
    let three = load(
        r#"(
    appear: (
        duration_ms: 300,
        easing: "linear",
        keyframes: [
            (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0),
            (opacity: 1.0), (opacity: 0.0), (opacity: 1.0),
        ],
    ),
)"#,
    );
    assert_eq!(
        findings(&three),
        [],
        "three flashes in 300 ms compare as three to the whole-length cap"
    );

    let four = load(
        r#"(
    appear: (
        duration_ms: 300,
        easing: "linear",
        keyframes: [
            (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0),
            (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0),
            (opacity: 1.0),
        ],
    ),
)"#,
    );
    assert_eq!(
        findings(&four),
        [(
            "stage/stage.ron",
            "tracks.appear".to_string(),
            "stage.motion.flash"
        )],
        "four flashes in 300 ms exceed the whole-length cap of three"
    );
}

#[test]
fn a_single_fade_in_a_short_track_has_no_flash() {
    for duration in [100, 300, 1000] {
        let outcome = load(&format!(
            r#"(hide: (duration_ms: {duration}, easing: "linear", keyframes: [(), (opacity: 0.0)]))"#
        ));
        assert_eq!(
            findings(&outcome),
            [],
            "one fade over {duration} ms is no flash"
        );
    }
}

#[test]
fn the_track_keyframe_and_duration_caps_are_stage_cap() {
    let frames: Vec<&str> = std::iter::repeat_n("()", 65).collect();
    let outcome = load(&format!(
        "(appear: (duration_ms: 100, easing: \"linear\", keyframes: [{}]))",
        frames.join(", ")
    ));
    assert_eq!(
        findings(&outcome),
        [("stage/stage.ron", "tracks.appear".to_string(), "stage.cap")]
    );

    let at_cap: Vec<&str> = std::iter::repeat_n("()", 64).collect();
    let outcome = load(&format!(
        "(appear: (duration_ms: 10000, easing: \"linear\", keyframes: [{}]))",
        at_cap.join(", ")
    ));
    assert_eq!(findings(&outcome), []);

    let outcome = load("(move: (duration_ms: 10001, easing: \"linear\"))");
    assert_eq!(
        findings(&outcome),
        [("stage/stage.ron", "tracks.move".to_string(), "stage.cap")]
    );
    let outcome = load("(move: (duration_ms: 10000, easing: \"linear\"))");
    assert_eq!(findings(&outcome), []);
}

#[test]
fn malformed_tracks_are_stage_parse() {
    for tracks in [
        "(appear: (duration_ms: 1000, easing: \"linear\", keyframes: [()]), extra: ())",
        "(move: (duration_ms: 100, easing: \"linear\", keyframes: []))",
        "(move: (duration_ms: 100, easing: \"spring\"))",
        "(appear: (duration_ms: -1, easing: \"linear\", keyframes: [()]))",
        "(appear: (duration_ms: 100, easing: \"linear\", keyframes: [(opacity: 2.0)]))",
    ] {
        let outcome = load(tracks);
        assert!(
            !outcome.findings().is_empty(),
            "{tracks}: expected a parse finding"
        );
        assert!(
            outcome
                .findings()
                .iter()
                .all(|finding| finding.rule == "stage.parse"),
            "{tracks}: {:?}",
            findings(&outcome)
        );
        assert!(outcome.stage().is_none(), "{tracks}: failed plugin");
    }
}
