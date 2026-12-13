//! Voices against the pack (authoring-profile spec §2, §6, §11 rules 5, 6 and
//! 10): two keys that name one speaker are a parse failure, and a key no
//! say-line matches is one warning, reported only beside a profile with no
//! error.

use std::collections::HashMap;
use std::path::PathBuf;

use unmei_engine::author::{self, AuthorProfile, MemorySource};
use unmei_engine::finding::{rules, Finding, Severity};
use unmei_engine::{Line, Manifest, Npc, Pack, Scene, Speakers};

fn reported(findings: &[Finding]) -> Vec<(&str, String, &str)> {
    findings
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

/// A pack whose scenes are spoken by the listed speakers, in order, with the
/// NPCs `npcs` gives as `(id, name)`.
fn pack(npcs: &[(&str, &str)], scenes: &[&[&str]]) -> Pack {
    let scenes: HashMap<String, Scene> = scenes
        .iter()
        .enumerate()
        .map(|(index, speakers)| {
            let id = if index == 0 {
                "main".to_string()
            } else {
                format!("scene{index}")
            };
            let lines: Vec<Line> = speakers
                .iter()
                .map(|speaker| Line::Say {
                    speaker: (*speaker).to_string(),
                    text: "A line.".to_string(),
                })
                .collect();
            let scene = Scene {
                id: id.clone(),
                line_numbers: (1..=lines.len()).collect(),
                labels: HashMap::new(),
                lines,
            };
            (id, scene)
        })
        .collect();
    Pack {
        manifest: Manifest {
            name: "voices".to_string(),
            entry: "main".to_string(),
            tagline: None,
            title_backdrop: None,
            scenes: Vec::new(),
        },
        state: HashMap::new(),
        scenes,
        npcs: npcs
            .iter()
            .map(|(id, name)| {
                let npc = Npc {
                    id: (*id).to_string(),
                    name: (*name).to_string(),
                    model: None,
                    decisions: HashMap::new(),
                };
                ((*id).to_string(), npc)
            })
            .collect(),
        root: PathBuf::new(),
    }
}

/// The profile `voices` writes, which holds no rule and loads.
fn profile(voices: &str) -> AuthorProfile {
    let ron = format!("(format_version: 1, voices: {voices})");
    let source = MemorySource::from_text(&[("profile.ron", ron.as_str())]);
    let outcome = author::load_from(&source);
    assert_eq!(outcome.findings(), [], "{outcome:?}");
    outcome.profile().expect("the profile loads").clone()
}

/// A key may name an NPC by its id or by its display name, so two keys naming
/// one speaker are one voice written twice (spec §2, §11 rule 5).
#[test]
fn two_keys_naming_one_speaker_are_a_parse_failure() {
    let profile = profile(
        "{\
         \"ace\": (text: \"Dry.\"), \
         \"Ace Tanaka\": (text: \"Dry and clipped.\"), \
         \"Teacher\": (text: \"Formal.\")\
         }",
    );
    let pack = pack(&[("ace", "Ace Tanaka")], &[&["Ace Tanaka", "Teacher"]]);

    let findings = author::voice_findings(&profile, &pack);
    assert_eq!(
        reported(&findings),
        [(
            "author/profile.ron",
            "voices.ace".to_string(),
            rules::AUTHOR_PARSE
        )]
    );
    let message = &findings[0].message;
    assert!(
        message.contains("ace") && message.contains("Ace Tanaka"),
        "the finding names both keys: {message}"
    );
    assert_eq!(findings[0].severity, Severity::Error);
}

/// The profile's own load decides this rule too, so a command that reads the
/// profile before any provider call never drafts over a folder the check
/// rejects by that same rule (spec §2, §11 rules 5, 14).
#[test]
fn the_profiles_own_load_reports_two_keys_naming_one_speaker() {
    let source = MemorySource::from_text(&[(
        "profile.ron",
        "(format_version: 1, voices: { \"ace\": (text: \"Dry.\"), \"Ace\": (text: \"Dry and clipped.\") })",
    )]);
    let pack = pack(&[("ace", "Ace Tanaka")], &[&["Ace Tanaka"]]);
    let cast = Speakers::new(&pack.npcs);

    let outcome = author::load_from_with_cast(&source, &cast);

    assert_eq!(
        reported(outcome.findings()),
        [(
            "author/profile.ron",
            "voices.ace".to_string(),
            rules::AUTHOR_PARSE
        )],
        "the load reports what the check reports: {outcome:?}"
    );
    assert_eq!(outcome.profile(), None, "a failed profile has none");
    let message = &outcome.findings()[0].message;
    assert!(
        message.contains("`Ace`") && message.contains("`ace`"),
        "the finding names both keys: {message}"
    );
}

/// A key applies to a line by the NPC's name, by the NPC's id ignoring case and,
/// for a speaker with no NPC, by the raw speaker text — `Narrator` and a one-off
/// speaker included, in any scene (spec §2, §11 rule 5).
#[test]
fn a_key_no_say_line_matches_is_one_warning() {
    let profile = profile(
        "{\
         \"ace\": (text: \"Dry.\"), \
         \"NARRATOR\": (text: \"Plain.\"), \
         \"Teacher\": (text: \"Formal.\"), \
         \"Mira\": (text: \"Warm.\")\
         }",
    );
    let pack = pack(
        &[("ace", "Ace Tanaka")],
        &[&["Ace Tanaka", "Narrator"], &["TEACHER"]],
    );

    let findings = author::voice_findings(&profile, &pack);
    assert_eq!(
        reported(&findings),
        [(
            "author/profile.ron",
            "voices.Mira".to_string(),
            rules::AUTHOR_VOICE_UNMATCHED
        )],
        "`ace` keys its NPC by id, `NARRATOR` its line with no NPC, and `Teacher` the second scene"
    );
    assert_eq!(findings[0].severity, Severity::Warning);
    assert!(
        findings[0].message.contains("Mira"),
        "the finding names the key: {}",
        findings[0].message
    );
}

/// Rule 10: with a profile error, nothing is guessed, so no voice is reported
/// unmatched beside it.
#[test]
fn no_unmatched_voice_is_reported_beside_an_error() {
    let profile = profile(
        "{\
         \"ace\": (text: \"Dry.\"), \
         \"ACE\": (text: \"Dry, written again.\"), \
         \"Mira\": (text: \"Warm.\")\
         }",
    );
    let pack = pack(&[("ace", "Ace Tanaka")], &[&["Ace Tanaka"]]);

    let findings = author::voice_findings(&profile, &pack);
    assert_eq!(
        reported(&findings),
        [(
            "author/profile.ron",
            "voices.ace".to_string(),
            rules::AUTHOR_PARSE
        )],
        "`Mira` is unmatched, and an error means no unmatched voice is reported"
    );
}
