//! The stage file's optional sprite tracks: `appear`, `hide` and `move`
//! (stage plugin spec §7, §11, §13).
//!
//! A keyframed track is parsed here rather than derived so an empty keyframe
//! `()` reads as the neutral rest pose and every shape error names its field.
//! The rest and flash rules are checked together with the caps, and the helpers
//! stay reusable for the sprite and stage effect tracks of §8.

use std::collections::BTreeMap;

use crate::finding::{rules, Finding, Location};
use crate::motion::{self, Easing, Keyframe};

use super::caps;
use super::tracks::{MoveTrack, Track, Tracks};

const UNKNOWN_PROPERTY: &str = "unknown property";
const MISSING: &str = "missing";

pub(super) fn parse(value: ron::Value, file: &str, findings: &mut Vec<Finding>) -> Option<Tracks> {
    let before = findings.len();
    let entries = entries(value, "tracks", file, findings, "a track map")?;
    let mut tracks = Tracks::NONE;
    let mut parsed = true;
    for (name, value) in entries {
        match name.as_str() {
            "appear" => {
                if let Some(track) = keyframed(value, "tracks.appear", file, findings) {
                    validate("appear", &track, file, findings);
                    tracks.appear = Some(track);
                } else {
                    parsed = false;
                }
            }
            "hide" => {
                if let Some(track) = keyframed(value, "tracks.hide", file, findings) {
                    validate("hide", &track, file, findings);
                    tracks.hide = Some(track);
                } else {
                    parsed = false;
                }
            }
            "move" => {
                if let Some(track) = simple_move(value, "tracks.move", file, findings) {
                    validate_move("move", &track, file, findings);
                    tracks.move_track = Some(track);
                } else {
                    parsed = false;
                }
            }
            other => {
                push(
                    findings,
                    file,
                    &format!("tracks.{other}"),
                    rules::STAGE_PARSE,
                    format!(
                        "unknown track `{other}`; the sprite tracks are `appear`, `hide` and `move`"
                    ),
                );
                parsed = false;
            }
        }
    }
    (parsed && findings.len() == before).then_some(tracks)
}

pub(super) fn entries(
    value: ron::Value,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
    expected: &str,
) -> Option<BTreeMap<String, ron::Value>> {
    match value {
        ron::Value::Map(map) => {
            let mut out = BTreeMap::new();
            for (key, value) in map {
                match key {
                    ron::Value::String(name) => {
                        out.insert(name, value);
                    }
                    other => {
                        push(
                            findings,
                            file,
                            path,
                            rules::STAGE_PARSE,
                            format!("a field name must be a string, found {}", kind(&other)),
                        );
                        return None;
                    }
                }
            }
            Some(out)
        }
        ron::Value::Unit => Some(BTreeMap::new()),
        other => {
            push(
                findings,
                file,
                path,
                rules::STAGE_PARSE,
                format!("expected {expected}, found {}", kind(&other)),
            );
            None
        }
    }
}

pub(super) fn keyframed(
    value: ron::Value,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Track> {
    let mut fields = entries(value, path, file, findings, "a track")?;
    let duration_ms = duration(&mut fields, path, file, findings)?;
    let easing = easing(&mut fields, path, file, findings)?;
    let frames = fields.remove("keyframes").ok_or_else(|| {
        push(
            findings,
            file,
            &format!("{path}.keyframes"),
            rules::STAGE_PARSE,
            format!("{MISSING} `keyframes`"),
        );
    });
    let frames = match frames {
        Ok(value) => value,
        Err(()) => return None,
    };
    let keyframes = keyframes(frames, &format!("{path}.keyframes"), file, findings)?;
    let mut ok = true;
    for name in fields.keys() {
        push(
            findings,
            file,
            &format!("{path}.{name}"),
            rules::STAGE_PARSE,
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

pub(super) fn simple_move(
    value: ron::Value,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<MoveTrack> {
    let mut fields = entries(value, path, file, findings, "a move track")?;
    let duration_ms = duration(&mut fields, path, file, findings)?;
    let easing = easing(&mut fields, path, file, findings)?;
    let mut ok = true;
    for name in fields.keys() {
        push(
            findings,
            file,
            &format!("{path}.{name}"),
            rules::STAGE_PARSE,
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
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<u32> {
    let field = format!("{path}.duration_ms");
    let value = match fields.remove("duration_ms") {
        Some(value) => value,
        None => {
            push(
                findings,
                file,
                &field,
                rules::STAGE_PARSE,
                format!("{MISSING} `duration_ms`"),
            );
            return None;
        }
    };
    let number = number(value, &field, file, findings)?;
    if number < 0.0 || number.fract() != 0.0 || number > f64::from(u32::MAX) {
        push(
            findings,
            file,
            &field,
            rules::STAGE_PARSE,
            format!("duration_ms must be a whole number of milliseconds from 0, found {number}"),
        );
        return None;
    }
    Some(number as u32)
}

pub(super) fn easing(
    fields: &mut BTreeMap<String, ron::Value>,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Easing> {
    let field = format!("{path}.easing");
    let value = match fields.remove("easing") {
        Some(value) => value,
        None => {
            push(
                findings,
                file,
                &field,
                rules::STAGE_PARSE,
                format!("{MISSING} `easing`"),
            );
            return None;
        }
    };
    match value {
        ron::Value::String(name) if name == "linear" => Some(Easing::Linear),
        ron::Value::String(name) if name == "ease-in-out" => Some(Easing::EaseInOut),
        ron::Value::String(name) => {
            push(
                findings,
                file,
                &field,
                rules::STAGE_PARSE,
                format!("`{name}` is not `linear` or `ease-in-out`"),
            );
            None
        }
        other => {
            push(
                findings,
                file,
                &field,
                rules::STAGE_PARSE,
                format!("expected `linear` or `ease-in-out`, found {}", kind(&other)),
            );
            None
        }
    }
}

pub(super) fn keyframes(
    value: ron::Value,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Vec<Keyframe>> {
    let items = match value {
        ron::Value::Seq(items) => items,
        other => {
            push(
                findings,
                file,
                path,
                rules::STAGE_PARSE,
                format!("expected a list of keyframes, found {}", kind(&other)),
            );
            return None;
        }
    };
    let mut keyframes = Vec::with_capacity(items.len());
    let mut ok = true;
    for (index, item) in items.into_iter().enumerate() {
        match keyframe(item, &format!("{path}[{index}]"), file, findings) {
            Some(frame) => keyframes.push(frame),
            None => ok = false,
        }
    }
    ok.then_some(keyframes)
}

fn keyframe(
    value: ron::Value,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Keyframe> {
    let mut fields = entries(value, path, file, findings, "a keyframe")?;
    let mut ok = true;
    let mut frame = Keyframe::REST;
    for (name, field) in [
        ("opacity", &mut frame.opacity),
        ("x", &mut frame.x),
        ("y", &mut frame.y),
        ("scale", &mut frame.scale),
        ("rotation_deg", &mut frame.rotation_deg),
    ] {
        let Some(value) = fields.remove(name) else {
            continue;
        };
        let field_path = format!("{path}.{name}");
        match number(value, &field_path, file, findings) {
            Some(number) if name == "opacity" && !(0.0..=1.0).contains(&number) => {
                push(
                    findings,
                    file,
                    &field_path,
                    rules::STAGE_PARSE,
                    format!("opacity runs from 0 to 1, found {number}"),
                );
                ok = false;
            }
            Some(number) => *field = number as f32,
            None => ok = false,
        }
    }
    for name in fields.keys() {
        push(
            findings,
            file,
            &format!("{path}.{name}"),
            rules::STAGE_PARSE,
            format!("{UNKNOWN_PROPERTY} `{name}` in a keyframe"),
        );
        ok = false;
    }
    ok.then_some(frame)
}

fn validate(name: &str, track: &Track, file: &str, findings: &mut Vec<Finding>) {
    let path = format!("tracks.{name}");
    check_track_limits(name, track, &path, file, findings);
    match name {
        "appear" => check_ends_at_rest(name, track, &path, file, findings),
        "hide" => check_starts_at_rest(name, track, &path, file, findings),
        _ => {}
    }
}

fn validate_move(name: &str, track: &MoveTrack, file: &str, findings: &mut Vec<Finding>) {
    check_duration(&format!("tracks.{name}"), track.duration_ms, file, findings);
}

pub(super) fn check_track_limits(
    subject: &str,
    track: &Track,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) {
    check_duration(path, track.duration_ms, file, findings);
    if track.keyframes.len() > caps::MAX_KEYFRAMES {
        push(
            findings,
            file,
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
        push(
            findings,
            file,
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

pub(super) fn check_ends_at_rest(
    subject: &str,
    track: &Track,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) {
    if !track.ends_at_rest() {
        push(
            findings,
            file,
            path,
            rules::STAGE_MOTION_REST,
            format!("`{subject}` must end at rest; its last keyframe is not neutral"),
        );
    }
}

pub(super) fn check_starts_at_rest(
    subject: &str,
    track: &Track,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) {
    if !track.starts_at_rest() {
        push(
            findings,
            file,
            path,
            rules::STAGE_MOTION_REST,
            format!("`{subject}` must start at rest; its first keyframe is not neutral"),
        );
    }
}

fn check_duration(path: &str, duration_ms: u32, file: &str, findings: &mut Vec<Finding>) {
    if duration_ms > caps::MAX_TRACK_MS {
        push(
            findings,
            file,
            path,
            rules::STAGE_CAP,
            format!(
                "the track lasts {duration_ms} ms; the cap is {} ms",
                caps::MAX_TRACK_MS
            ),
        );
    }
}

pub(super) fn number(
    value: ron::Value,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<f64> {
    match value {
        ron::Value::Number(number) => {
            let number = number.into_f64();
            if number.is_finite() {
                Some(number)
            } else {
                push(
                    findings,
                    file,
                    path,
                    rules::STAGE_PARSE,
                    format!("expected a finite number, found {number}"),
                );
                None
            }
        }
        other => {
            push(
                findings,
                file,
                path,
                rules::STAGE_PARSE,
                format!("expected a number, found {}", kind(&other)),
            );
            None
        }
    }
}

pub(super) fn kind(value: &ron::Value) -> &'static str {
    match value {
        ron::Value::Unit => "unit",
        ron::Value::Bool(_) => "a boolean",
        ron::Value::Char(_) => "a character",
        ron::Value::Number(_) => "a number",
        ron::Value::String(_) => "a string",
        ron::Value::Bytes(_) => "bytes",
        ron::Value::Option(_) => "an option",
        ron::Value::Seq(_) => "a list",
        ron::Value::Map(_) => "a map",
    }
}

pub(super) fn push(
    findings: &mut Vec<Finding>,
    file: &str,
    path: &str,
    rule: &str,
    message: String,
) {
    findings.push(Finding::new(
        file,
        Location::Field(path.to_string()),
        rule,
        message,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_track_parses_its_duration_and_easing() {
        let mut findings = Vec::new();
        let tracks = parse(
            ron::from_str("(move: (duration_ms: 320, easing: \"ease-in-out\"))").unwrap(),
            "stage/stage.ron",
            &mut findings,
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
        assert!(parse(value, "stage/stage.ron", &mut findings).is_some());
        assert!(findings.is_empty(), "{findings:?}");

        let mut findings = Vec::new();
        let value = ron::from_str(
            "(appear: (duration_ms: 300, easing: \"linear\", keyframes: [(opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0)]))",
        )
        .unwrap();
        assert!(parse(value, "stage/stage.ron", &mut findings).is_none());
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
            assert!(parse(value, "stage/stage.ron", &mut findings).is_none());
            assert_eq!(findings.len(), 1, "{findings:?}");
            assert_eq!(findings[0].rule, rules::STAGE_MOTION_REST);
            assert!(findings[0].message.contains(expected), "{findings:?}");
        }
    }
}
