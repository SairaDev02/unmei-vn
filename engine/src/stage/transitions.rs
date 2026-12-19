//! Background transitions: the `transitions` map and `default_transition`
//! (stage plugin spec §8, §11, §13), and the script rule a `with` name obeys.
//!
//! A transition is a named pair of keyframed tracks, `from` for the old
//! background and `to` for the new, reusing the sprite tracks' shape and caps.
//! The tracks carry no rest rule: a `from` track naturally ends transparent and
//! a `to` track naturally starts there. The flash cap applies to both.

use std::collections::BTreeMap;

use crate::content::{Line, Pack, Scene};
use crate::finding::{rules, Finding, Location};

use super::caps::MAX_TRANSITION_ENTRIES;
use super::description::Stage;
use super::motion;
use super::tracks::{Track, Transition, Transitions};

/// Parse the `transitions` map and the `default_transition` naming one of its
/// entries. A `default_transition` naming no entry is `stage.transition.unknown`,
/// an error that fails the stage plugin (spec §8, §13).
pub(super) fn parse(
    value: Option<ron::Value>,
    default: Option<ron::Value>,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Transitions> {
    let before = findings.len();
    let mut transitions = Transitions::empty();
    let mut ok = true;
    let default = match default {
        None => None,
        Some(ron::Value::String(name)) => Some(name),
        Some(other) => {
            push(
                findings,
                file,
                "default_transition",
                rules::STAGE_PARSE,
                format!("expected a transition name, found {}", motion::kind(&other)),
            );
            return None;
        }
    };
    if let Some(value) = value {
        let map = motion::entries(value, "transitions", file, findings, "a transition map")?;
        if map.len() > MAX_TRANSITION_ENTRIES {
            findings.push(Finding::new(
                file,
                Location::File,
                rules::STAGE_CAP,
                format!(
                    "the stage defines {} transitions entries; the cap is {MAX_TRANSITION_ENTRIES}",
                    map.len()
                ),
            ));
            return None;
        }
        for (name, value) in map {
            let path = format!("transitions.{name}");
            match transition(value, &name, &path, file, findings) {
                Some(entry) => transitions.insert(name, entry),
                None => ok = false,
            }
        }
    }
    if let Some(name) = default {
        if transitions.contains(&name) {
            transitions.set_default(name);
        } else {
            push(
                findings,
                file,
                "default_transition",
                rules::STAGE_TRANSITION_UNKNOWN,
                format!(
                    "`default_transition` names `{name}`, which the stage's `transitions` map does not define"
                ),
            );
            ok = false;
        }
    }
    (ok && findings.len() == before).then_some(transitions)
}

fn transition(
    value: ron::Value,
    name: &str,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Transition> {
    let mut fields = motion::entries(value, path, file, findings, "a transition")?;
    let before = findings.len();
    let from = end(&mut fields, "from", name, path, file, findings);
    let to = end(&mut fields, "to", name, path, file, findings);
    let mut ok = from.is_some() && to.is_some();
    for field in fields.keys() {
        push(
            findings,
            file,
            &format!("{path}.{field}"),
            rules::STAGE_PARSE,
            format!("unknown property `{field}` in a transition"),
        );
        ok = false;
    }
    if !ok || findings.len() != before {
        return None;
    }
    Some(Transition {
        from: from?,
        to: to?,
    })
}

fn end(
    fields: &mut BTreeMap<String, ron::Value>,
    end: &str,
    name: &str,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Track> {
    let field = format!("{path}.{end}");
    let Some(value) = fields.remove(end) else {
        push(
            findings,
            file,
            &field,
            rules::STAGE_PARSE,
            format!("a transition needs `{end}`"),
        );
        return None;
    };
    let track = motion::keyframed(value, &field, file, findings);
    if let Some(track) = &track {
        motion::check_track_limits(&format!("{name}.{end}"), track, &field, file, findings);
    }
    track
}

fn push(findings: &mut Vec<Finding>, file: &str, path: &str, rule: &str, message: String) {
    findings.push(Finding::new(
        file,
        Location::Field(path.to_string()),
        rule,
        message,
    ));
}

/// The `stage.transition.unknown` errors of every scene in the pack, ordered by
/// file and line (stage plugin spec §8, §13): a `bg <id> with <name>` whose name
/// the loaded stage plugin does not define. A pack with no stage plugin, or one
/// whose plugin failed, defines no transition, so every `with` is unknown.
pub fn transition_findings(pack: &Pack, stage: Option<&Stage>) -> Vec<Finding> {
    let mut scenes: Vec<&Scene> = pack.scenes.values().collect();
    scenes.sort_by(|left, right| left.id.cmp(&right.id));
    let mut findings = Vec::new();
    for scene in scenes {
        let file = format!("scenes/{}.unmei", scene.id);
        for (index, line) in scene.lines.iter().enumerate() {
            let Line::Bg {
                id,
                transition: Some(name),
            } = line
            else {
                continue;
            };
            if stage.is_some_and(|stage| stage.transitions.contains(name)) {
                continue;
            }
            let message = match stage {
                Some(_) => format!("`bg {id} with {name}` names no transition in the stage plugin"),
                None => format!(
                    "`bg {id} with {name}` names a transition, but the pack has no loaded stage plugin"
                ),
            };
            findings.push(Finding::at_line(
                &file,
                scene.source_line(index),
                rules::STAGE_TRANSITION_UNKNOWN,
                message,
            ));
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::Manifest;
    use crate::finding::Severity;
    use crate::motion::{Easing, Keyframe};
    use crate::parser::Parser;
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn fade_pair() -> &'static str {
        r#"{
            "fade": (
                from: (duration_ms: 400, easing: "linear", keyframes: [(opacity: 1.0), (opacity: 0.0)]),
                to: (duration_ms: 400, easing: "linear", keyframes: [(opacity: 0.0), (opacity: 1.0)]),
            ),
        }"#
    }

    fn parse_both(
        transitions: Option<&str>,
        default: Option<&str>,
    ) -> (Option<Transitions>, Vec<Finding>) {
        let mut findings = Vec::new();
        let value = transitions.map(|text| ron::from_str(text).expect("test RON parses"));
        let default = default.map(|name| ron::Value::String(name.to_string()));
        let parsed = parse(value, default, "stage/stage.ron", &mut findings);
        (parsed, findings)
    }

    #[test]
    fn a_transition_parses_its_from_and_to_tracks() {
        let (parsed, findings) = parse_both(Some(fade_pair()), Some("fade"));
        assert!(findings.is_empty(), "{findings:?}");
        let transitions = parsed.expect("the map parses");
        assert_eq!(transitions.len(), 1);
        assert_eq!(transitions.default_name(), Some("fade"));
        let fade = transitions.get("fade").expect("fade is defined");
        assert_eq!(
            fade.from,
            Track {
                duration_ms: 400,
                easing: Easing::Linear,
                keyframes: vec![
                    Keyframe::REST,
                    Keyframe {
                        opacity: 0.0,
                        ..Keyframe::REST
                    },
                ],
            }
        );
        assert_eq!(
            fade.to,
            Track {
                duration_ms: 400,
                easing: Easing::Linear,
                keyframes: vec![
                    Keyframe {
                        opacity: 0.0,
                        ..Keyframe::REST
                    },
                    Keyframe::REST,
                ],
            }
        );
        assert!(transitions.default_entry().is_some());
    }

    #[test]
    fn a_default_transition_naming_no_entry_is_stage_transition_unknown() {
        let (parsed, findings) = parse_both(Some(fade_pair()), Some("slow"));
        assert!(parsed.is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_TRANSITION_UNKNOWN);
        assert_eq!(findings[0].severity, Severity::Error);
        assert!(findings[0].message.contains("slow"), "{findings:?}");
    }

    #[test]
    fn a_default_transition_without_a_transitions_map_is_unknown() {
        let (parsed, findings) = parse_both(None, Some("fade"));
        assert!(parsed.is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_TRANSITION_UNKNOWN);
    }

    #[test]
    fn a_transition_needs_both_from_and_to_and_only_those_fields() {
        for text in [
            r#"{ "fade": (from: (duration_ms: 100, easing: "linear", keyframes: [()])) }"#,
            r#"{ "fade": (to: (duration_ms: 100, easing: "linear", keyframes: [()])) }"#,
            r#"{ "fade": (from: (duration_ms: 100, easing: "linear", keyframes: [()]), to: (duration_ms: 100, easing: "linear", keyframes: [()]), curve: "x") }"#,
        ] {
            let (parsed, findings) = parse_both(Some(text), None);
            assert!(parsed.is_none(), "{text}");
            assert_eq!(findings.len(), 1, "{text}: {findings:?}");
            assert_eq!(findings[0].rule, rules::STAGE_PARSE, "{text}");
        }
    }

    #[test]
    fn a_transition_over_the_keyframe_cap_is_stage_cap() {
        let frames = vec!["()"; 65].join(", ");
        let text = format!(
            r#"{{ "fade": (from: (duration_ms: 100, easing: "linear", keyframes: [{frames}]), to: (duration_ms: 100, easing: "linear", keyframes: [()])) }}"#
        );
        let (parsed, findings) = parse_both(Some(&text), None);
        assert!(parsed.is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_CAP);
    }

    #[test]
    fn a_transition_track_over_the_duration_cap_is_stage_cap() {
        let text = r#"{ "fade": (from: (duration_ms: 10001, easing: "linear", keyframes: [()]), to: (duration_ms: 100, easing: "linear", keyframes: [()])) }"#;
        let (parsed, findings) = parse_both(Some(text), None);
        assert!(parsed.is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_CAP);
    }

    #[test]
    fn a_transition_track_flashing_over_three_a_second_is_stage_motion_flash() {
        let frames = "[(opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0)]";
        let text = format!(
            r#"{{ "strobe": (from: (duration_ms: 400, easing: "linear", keyframes: {frames}), to: (duration_ms: 400, easing: "linear", keyframes: [()])) }}"#
        );
        let (parsed, findings) = parse_both(Some(&text), None);
        assert!(parsed.is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_MOTION_FLASH);
    }

    #[test]
    fn transitions_over_the_entry_cap_are_stage_cap() {
        let entries: Vec<String> = (0..65)
            .map(|index| {
                format!(
                    r#""t{index}": (from: (duration_ms: 100, easing: "linear", keyframes: [()]), to: (duration_ms: 100, easing: "linear", keyframes: [()]))"#
                )
            })
            .collect();
        let text = format!("{{{}}}", entries.join(", "));
        let (parsed, findings) = parse_both(Some(&text), None);
        assert!(parsed.is_none());
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_CAP);
    }

    fn pack_with(scene: &str) -> Pack {
        let parsed = Parser::new("main.unmei")
            .parse("main", scene)
            .expect("the test scene parses");
        Pack {
            manifest: Manifest {
                name: "test".into(),
                entry: "main".into(),
                language: "en-US".to_string(),
                tagline: None,
                title_backdrop: None,
                scenes: Vec::new(),
            },
            state: HashMap::new(),
            scenes: HashMap::from([("main".to_string(), parsed)]),
            npcs: HashMap::new(),
            root: PathBuf::from("."),
        }
    }

    fn stage_with_fade() -> Stage {
        let (parsed, findings) = parse_both(Some(fade_pair()), None);
        assert!(findings.is_empty(), "{findings:?}");
        Stage {
            transitions: parsed.expect("the transition map parses"),
            ..Stage::reference()
        }
    }

    #[test]
    fn a_with_naming_no_transition_in_the_plugin_is_an_error_at_its_line() {
        let pack = pack_with("bg gate with slow\nNarrator: A line.\n");
        let findings = transition_findings(&pack, Some(&stage_with_fade()));
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_TRANSITION_UNKNOWN);
        assert_eq!(findings[0].severity, Severity::Error);
        assert_eq!(findings[0].file, "scenes/main.unmei");
        assert_eq!(findings[0].path, Location::Line(1));
        assert!(findings[0].message.contains("slow"), "{findings:?}");
    }

    #[test]
    fn a_with_naming_a_defined_transition_is_clean() {
        let pack = pack_with("bg gate with fade\nbg other\nNarrator: A line.\n");
        let findings = transition_findings(&pack, Some(&stage_with_fade()));
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn every_with_is_unknown_without_a_loaded_stage_plugin() {
        let pack = pack_with("bg gate with fade\nNarrator: A line.\n");
        let findings = transition_findings(&pack, None);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].rule, rules::STAGE_TRANSITION_UNKNOWN);
        assert!(findings[0].message.contains("stage plugin"), "{findings:?}");
    }
}
