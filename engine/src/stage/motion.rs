//! The stage file's optional sprite tracks: `appear`, `hide` and `move`
//! (stage plugin spec §7, §11, §13).
//!
//! A keyframed track is parsed here rather than derived so an empty keyframe
//! `()` reads as the neutral rest pose and every shape error names its field.
//! The rest and flash rules are checked together with the caps, and the helpers
//! stay reusable for the sprite and stage effect tracks of §8.

use std::collections::BTreeMap;

use crate::finding::rules;
use crate::motion::{self, Easing, Keyframe};
use crate::plugin_value::{self as value, Report};

use super::caps;
use super::tracks::{MoveTrack, Track, Tracks};

const UNKNOWN_PROPERTY: &str = "unknown property";
const MISSING: &str = "missing";

pub(super) fn parse(value: ron::Value, report: &mut Report) -> Option<Tracks> {
    let before = report.len();
    let entries = entries(value, "tracks", report, "a track map")?;
    let mut tracks = Tracks::NONE;
    let mut parsed = true;
    for (name, value) in entries {
        match name.as_str() {
            "appear" => {
                if let Some(track) = keyframed(value, "tracks.appear", report) {
                    validate("appear", &track, report);
                    tracks.appear = Some(track);
                } else {
                    parsed = false;
                }
            }
            "hide" => {
                if let Some(track) = keyframed(value, "tracks.hide", report) {
                    validate("hide", &track, report);
                    tracks.hide = Some(track);
                } else {
                    parsed = false;
                }
            }
            "move" => {
                if let Some(track) = simple_move(value, "tracks.move", report) {
                    validate_move("move", &track, report);
                    tracks.move_track = Some(track);
                } else {
                    parsed = false;
                }
            }
            other => {
                report.claim(
                    &format!("tracks.{other}"),
                    format!(
                        "unknown track `{other}`; the sprite tracks are `appear`, `hide` and `move`"
                    ),
                );
                parsed = false;
            }
        }
    }
    (parsed && report.len() == before).then_some(tracks)
}

pub(super) fn entries(
    value: ron::Value,
    path: &str,
    report: &mut Report,
    expected: &str,
) -> Option<BTreeMap<String, ron::Value>> {
    match value::named_fields(value) {
        Ok(entries) => Some(entries),
        Err(value::FieldError::NotAMap(kind)) => {
            report.claim(path, format!("expected {expected}, found {kind}"));
            None
        }
        Err(value::FieldError::KeyNotString(kind)) => {
            report.claim(path, format!("a field name must be a string, found {kind}"));
            None
        }
    }
}

pub(super) fn keyframed(value: ron::Value, path: &str, report: &mut Report) -> Option<Track> {
    let mut fields = entries(value, path, report, "a track")?;
    let duration_ms = duration(&mut fields, path, report)?;
    let easing = easing(&mut fields, path, report)?;
    let frames = match fields.remove("keyframes") {
        Some(frames) => frames,
        None => {
            report.claim(
                &format!("{path}.keyframes"),
                format!("{MISSING} `keyframes`"),
            );
            return None;
        }
    };
    let keyframes = keyframes(frames, &format!("{path}.keyframes"), report)?;
    let mut ok = true;
    for name in fields.keys() {
        report.claim(
            &format!("{path}.{name}"),
            format!("{UNKNOWN_PROPERTY} `{name}` in a track"),
        );
        ok = false;
    }
    ok.then_some(Track {
        duration_ms,
        easing,
        keyframes,
    })
}

pub(super) fn simple_move(value: ron::Value, path: &str, report: &mut Report) -> Option<MoveTrack> {
    let mut fields = entries(value, path, report, "a move track")?;
    let duration_ms = duration(&mut fields, path, report)?;
    let easing = easing(&mut fields, path, report)?;
    let mut ok = true;
    for name in fields.keys() {
        report.claim(
            &format!("{path}.{name}"),
            format!("{UNKNOWN_PROPERTY} `{name}` in a move track"),
        );
        ok = false;
    }
    ok.then_some(MoveTrack {
        duration_ms,
        easing,
    })
}

fn duration(
    fields: &mut BTreeMap<String, ron::Value>,
    path: &str,
    report: &mut Report,
) -> Option<u32> {
    let field = format!("{path}.duration_ms");
    let Some(value) = fields.remove("duration_ms") else {
        report.claim(&field, format!("{MISSING} `duration_ms`"));
        return None;
    };
    let number = number(value, &field, report)?;
    if number < 0.0 || number.fract() != 0.0 || number > f64::from(u32::MAX) {
        report.claim(
            &field,
            format!("duration_ms must be a whole number of milliseconds from 0, found {number}"),
        );
        return None;
    }
    Some(number as u32)
}

pub(super) fn easing(
    fields: &mut BTreeMap<String, ron::Value>,
    path: &str,
    report: &mut Report,
) -> Option<Easing> {
    let field = format!("{path}.easing");
    let Some(value) = fields.remove("easing") else {
        report.claim(&field, format!("{MISSING} `easing`"));
        return None;
    };
    motion::parse_easing(value, &field, report)
}

pub(super) fn keyframes(
    value: ron::Value,
    path: &str,
    report: &mut Report,
) -> Option<Vec<Keyframe>> {
    let mut length = |value: ron::Value, path: &str, report: &mut Report| {
        value::number(value, path, report).map(|number| number as f32)
    };
    motion::parse_keyframes(value, path, &mut length, report)
}

fn validate(name: &str, track: &Track, report: &mut Report) {
    let path = format!("tracks.{name}");
    check_track_limits(name, track, &path, report);
    match name {
        "appear" => check_ends_at_rest(name, track, &path, report),
        "hide" => check_starts_at_rest(name, track, &path, report),
        _ => {}
    }
}

fn validate_move(name: &str, track: &MoveTrack, report: &mut Report) {
    check_duration(&format!("tracks.{name}"), track.duration_ms, report);
}

pub(super) fn check_track_limits(subject: &str, track: &Track, path: &str, report: &mut Report) {
    check_duration(path, track.duration_ms, report);
    if track.keyframes.len() > caps::MAX_KEYFRAMES {
        report.rule(
            path,
            rules::STAGE_CAP,
            format!(
                "track `{subject}` has {} keyframes; the cap is {}",
                track.keyframes.len(),
                caps::MAX_KEYFRAMES
            ),
        );
    }
    let flashes = motion::flashes_in_track(&track.keyframes);
    if motion::exceeds_flash_cap(flashes, track.duration_ms) {
        let rate = motion::flash_rate(flashes, track.duration_ms);
        report.rule(
            path,
            rules::STAGE_MOTION_FLASH,
            format!(
                "track `{subject}` flashes {flashes} times in its {} ms duration, {rate:.1} a second; the cap is {}",
                track.duration_ms,
                motion::MAX_FLASHES_PER_SECOND
            ),
        );
    }
}

pub(super) fn check_ends_at_rest(subject: &str, track: &Track, path: &str, report: &mut Report) {
    if !track.ends_at_rest() {
        report.rule(
            path,
            rules::STAGE_MOTION_REST,
            format!("`{subject}` must end at rest; its last keyframe is not neutral"),
        );
    }
}

pub(super) fn check_starts_at_rest(subject: &str, track: &Track, path: &str, report: &mut Report) {
    if !track.starts_at_rest() {
        report.rule(
            path,
            rules::STAGE_MOTION_REST,
            format!("`{subject}` must start at rest; its first keyframe is not neutral"),
        );
    }
}

fn check_duration(path: &str, duration_ms: u32, report: &mut Report) {
    if duration_ms > caps::MAX_TRACK_MS {
        report.rule(
            path,
            rules::STAGE_CAP,
            format!(
                "the track lasts {duration_ms} ms; the cap is {} ms",
                caps::MAX_TRACK_MS
            ),
        );
    }
}

pub(super) fn number(value: ron::Value, path: &str, report: &mut Report) -> Option<f64> {
    value::number(value, path, report)
}

pub(super) fn kind(value: &ron::Value) -> &'static str {
    value::kind_name(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_track_parses_its_duration_and_easing() {
        let mut findings = Vec::new();
        let tracks = parse(
            ron::from_str("(move: (duration_ms: 320, easing: \"ease-in-out\"))").unwrap(),
            &mut crate::stage::test_report(&mut findings),
        )
        .unwrap();
        assert!(findings.is_empty());
        assert_eq!(
            tracks.move_track,
            Some(MoveTrack {
                duration_ms: 320,
                easing: Easing::EaseInOut,
            })
        );
    }

    #[test]
    fn a_short_track_compares_its_whole_flash_count_to_three() {
        let mut findings = Vec::new();
        let value = ron::from_str(
            "(appear: (duration_ms: 400, easing: \"linear\", keyframes: [(opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0)]))",
        )
        .unwrap();
        assert!(parse(value, &mut crate::stage::test_report(&mut findings)).is_some());
        assert!(findings.is_empty(), "{findings:?}");

        let mut findings = Vec::new();
        let value = ron::from_str(
            "(appear: (duration_ms: 300, easing: \"linear\", keyframes: [(opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0)]))",
        )
        .unwrap();
        assert!(parse(value, &mut crate::stage::test_report(&mut findings)).is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_MOTION_FLASH);
    }

    #[test]
    fn rest_rules_apply_to_the_right_end_of_each_track() {
        for (track, expected) in [
            (
                "(appear: (duration_ms: 100, easing: \"linear\", keyframes: [(opacity: 0.5)]))",
                "appear",
            ),
            (
                "(hide: (duration_ms: 100, easing: \"linear\", keyframes: [(x: 10.0), ()]))",
                "hide",
            ),
        ] {
            let mut findings = Vec::new();
            let value = ron::from_str(track).unwrap();
            assert!(parse(value, &mut crate::stage::test_report(&mut findings)).is_none());
            assert_eq!(findings.len(), 1, "{findings:?}");
            assert_eq!(findings[0].rule, rules::STAGE_MOTION_REST);
            assert!(findings[0].message.contains(expected), "{findings:?}");
        }
    }
}
