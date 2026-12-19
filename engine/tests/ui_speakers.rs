//! `tokens.ron`'s `speakers` map (sounds and speaker style spec §4, §5, §9, §10,
//! §14 rules 8, 9, 14 and 15): the seven optional fields an entry sets, the
//! engine's speaker match for its key, the `pace` range, the 128-entry cap, the
//! two warnings that never fail a plugin, and the blip file's format.
//!
//! A plugin is read through [`ui::load_from`] with a memory source, so each case
//! exercises the pass the check, the boot and the export run. The rules that need
//! the pack — two keys that name one speaker, and a key no say-line matches —
//! read it through [`ui::speaker_findings`], which is the check's own entry point.

use std::collections::HashMap;
use std::path::PathBuf;

use unmei_engine::finding::Severity;
use unmei_engine::ui::{self, Color, PluginOutcome};
use unmei_engine::{Line, Manifest, Npc, Pack, Scene};

mod support;

use support::reported;

const MANIFEST: &str = "(format_version: 1, name: \"Test\")";

/// A token file whose `SPEAKERS` marker the case replaces with its map, so every
/// entry resolves its references against one colour, one face and one component.
const TOKEN_FILE: &str = r#"(
    colors: { "ink": (r: 0.06, g: 0.06, b: 0.08, a: 1.0) },
    typography: {
        "body": (face: "IBM Plex Sans", weight: 400, size_px: 25.0, line_height_px: 38.0),
    },
    components: { "name-tab": (fill: "{colors.ink}") },
    speakers: SPEAKERS,
)"#;

fn tokens(speakers: &str) -> String {
    TOKEN_FILE.replace("SPEAKERS", speakers)
}

fn load(speakers: &str) -> PluginOutcome {
    load_with(speakers, &[])
}

fn load_with(speakers: &str, files: &[(&str, &[u8])]) -> PluginOutcome {
    let mut held = vec![
        ("plugin.ron".to_string(), MANIFEST.as_bytes().to_vec()),
        ("tokens.ron".to_string(), tokens(speakers).into_bytes()),
    ];
    for (path, bytes) in files {
        held.push(((*path).to_string(), bytes.to_vec()));
    }
    ui::load_from(&ui::MemorySource::new(&ui::FOLDER, held))
}

/// A plugin that loaded, with the speaker findings of a pack whose say-lines are
/// the ones `scenes` lists.
fn speaker_findings(
    speakers: &str,
    npcs: &[(&str, &str)],
    scenes: &[&[&str]],
) -> Vec<(String, String)> {
    let outcome = load(speakers);
    let Some(plugin) = outcome.plugin() else {
        panic!("the plugin loads: {:?}", reported(outcome.findings()));
    };
    ui::speaker_findings(plugin, &pack(npcs, scenes))
        .iter()
        .map(|finding| (finding.path.to_string(), finding.rule.clone()))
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
            name: "speakers".to_string(),
            entry: "main".to_string(),
            language: "en-US".to_string(),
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

/// Spec §14 rule 1's token half: `speakers` is optional, so a token file without
/// one loads as it did before the map existed, with no finding.
#[test]
fn a_plugin_with_no_speakers_reports_nothing() {
    let outcome = load("{}");
    assert_eq!(reported(outcome.findings()), [], "{outcome:?}");
    let plugin = outcome.plugin().expect("the plugin loads");
    assert!(plugin.tokens.speakers.is_empty());
}

/// Spec §14 rule 7 and §4: every field of an entry resolves into the loaded
/// style, a token reference like any other.
#[test]
fn an_entry_resolves_into_the_loaded_style() {
    let outcome = load_with(
        "{\"ace\": (\
         name_color: \"{colors.ink}\", \
         name_face: \"{typography.body}\", \
         tab: \"name-tab\", \
         prose_color: \"{colors.ink}\", \
         prose_face: \"{typography.body}\", \
         pace: 1.5, \
         blip: \"sfx/blip.ogg\")}",
        &[("sfx/blip.ogg", &ogg_vorbis())],
    );
    assert_eq!(reported(outcome.findings()), [], "{outcome:?}");
    let style = &outcome.plugin().expect("the plugin loads").tokens.speakers["ace"];
    let ink = Color {
        r: 0.06,
        g: 0.06,
        b: 0.08,
        a: 1.0,
    };
    assert_eq!(style.name_color, Some(ink));
    assert_eq!(style.prose_color, Some(ink));
    assert_eq!(style.tab.as_deref(), Some("name-tab"));
    assert_eq!(style.pace, 1.5);
    assert_eq!(style.blip.as_deref(), Some("sfx/blip.ogg"));
    let face = style.name_face.as_ref().expect("a resolved face");
    assert_eq!(face.face, "IBM Plex Sans");
    assert_eq!(
        style.prose_face.as_ref().map(|face| face.size_px),
        Some(25.0)
    );
}

/// An entry with no field is written `()`, and it keeps every default, the pace
/// of 1.0 included (spec §5).
#[test]
fn an_empty_entry_keeps_every_default() {
    let outcome = load("{\"ace\": ()}");
    assert_eq!(reported(outcome.findings()), [], "{outcome:?}");
    let style = &outcome.plugin().expect("the plugin loads").tokens.speakers["ace"];
    assert_eq!(style.pace, 1.0);
    assert_eq!(style.tab, None);
    assert_eq!(style.blip, None);
}

/// Spec §14 rule 8's match half: a key names an NPC by its id, by its `name`, or
/// else stands for the raw speaker text, which is how `Narrator` and a one-off
/// `Teacher` match.
#[test]
fn a_key_matches_by_id_by_name_and_by_raw_speaker_text() {
    let findings = speaker_findings(
        "{\"ace\": (), \"Mira Voss\": (), \"Teacher\": (), \"Narrator\": (prose_face: \"{typography.body}\")}",
        &[("ace", "Ace Tanaka"), ("mira", "Mira Voss")],
        &[&["Ace Tanaka", "Mira Voss", "Teacher", "Narrator"]],
    );
    assert_eq!(findings, []);
}

/// Spec §14 rule 8's collision half: two keys that resolve to one speaker are one
/// style written twice, reported on the later key in key order.
#[test]
fn two_keys_naming_one_speaker_are_ui_speaker_invalid() {
    let plugin = load("{\"ace\": (), \"Ace Tanaka\": ()}");
    let plugin = plugin.plugin().expect("the style itself loads");
    let findings =
        ui::speaker_findings(plugin, &pack(&[("ace", "Ace Tanaka")], &[&["Ace Tanaka"]]));
    assert_eq!(
        reported(&findings),
        [(
            "ui/tokens.ron",
            "speakers.ace".to_string(),
            "ui.speaker.invalid"
        )]
    );
    assert_eq!(findings[0].severity, Severity::Error);
    assert!(
        findings[0].message.contains("Ace Tanaka"),
        "the finding names both keys: {}",
        findings[0].message
    );
}

/// Spec §4: the collision error does not swallow the unmatched warnings. A
/// plugin that writes one speaker twice and no say-line speaks reports both, per
/// key in key order.
#[test]
fn a_colliding_and_unmatched_plugin_reports_both() {
    let plugin = load("{\"ace\": (), \"Ace Tanaka\": ()}");
    let plugin = plugin.plugin().expect("the style itself loads");
    let findings = ui::speaker_findings(plugin, &pack(&[("ace", "Ace Tanaka")], &[&["Mira"]]));
    assert_eq!(
        reported(&findings),
        [
            (
                "ui/tokens.ron",
                "speakers.Ace Tanaka".to_string(),
                "ui.speaker.unmatched"
            ),
            (
                "ui/tokens.ron",
                "speakers.ace".to_string(),
                "ui.speaker.invalid"
            ),
            (
                "ui/tokens.ron",
                "speakers.ace".to_string(),
                "ui.speaker.unmatched"
            ),
        ]
    );
}

/// Spec §5 and §14 rule 9: `pace` runs from 0.5 to 2.0, both ends included.
#[test]
fn a_pace_at_either_end_loads() {
    for pace in ["0.5", "1.0", "2.0", "2"] {
        let outcome = load(&format!("{{\"ace\": (pace: {pace})}}"));
        assert_eq!(reported(outcome.findings()), [], "a pace of {pace} loads");
        assert!(
            outcome.plugin().is_some(),
            "a pace of {pace} keeps the plugin"
        );
    }
}

/// Spec §5 and §14 rule 9: a pace outside the range is `ui.speaker.invalid`, at
/// the field the author wrote.
#[test]
fn a_pace_outside_the_range_is_ui_speaker_invalid() {
    for pace in ["0.49", "2.01", "0.0", "3"] {
        let outcome = load(&format!("{{\"ace\": (pace: {pace})}}"));
        assert_eq!(
            reported(outcome.findings()),
            [(
                "ui/tokens.ron",
                "speakers.ace.pace".to_string(),
                "ui.speaker.invalid"
            )],
            "a pace of {pace} fails"
        );
        assert!(
            outcome.plugin().is_none(),
            "a pace of {pace} fails the plugin"
        );
    }
}

/// A 128-entry map, the cap of spec §4 and §9, as the file an author writes.
fn entries(count: usize) -> String {
    let body: Vec<String> = (0..count)
        .map(|index| format!("\"s{index:03}\": ()"))
        .collect();
    format!("{{{}}}", body.join(", "))
}

/// Spec §14 rule 15: the 128th entry loads and the 129th is `ui.cap`.
#[test]
fn the_128th_speaker_entry_loads_and_the_129th_is_ui_cap() {
    let at_cap = load(&entries(ui::MAX_SPEAKERS));
    assert_eq!(reported(at_cap.findings()), [], "{at_cap:?}");
    assert_eq!(
        at_cap
            .plugin()
            .expect("128 entries load")
            .tokens
            .speakers
            .len(),
        ui::MAX_SPEAKERS
    );

    let over = load(&entries(ui::MAX_SPEAKERS + 1));
    assert_eq!(
        reported(over.findings()),
        [("ui/tokens.ron", String::new(), "ui.cap")]
    );
    assert!(over.plugin().is_none(), "the 129th entry fails the plugin");
    assert!(
        over.findings()[0].message.contains("129"),
        "the finding counts the entries: {}",
        over.findings()[0].message
    );
}

/// Spec §4, §10 and §14 rule 14: a name-tab field on the narrator is a warning
/// that leaves the plugin loaded, and the field has no effect.
#[test]
fn a_name_tab_field_on_the_narrator_is_a_warning_that_keeps_the_plugin() {
    let outcome = load(
        "{\"Narrator\": (tab: \"name-tab\", name_color: \"{colors.ink}\", prose_color: \"{colors.ink}\")}",
    );
    let findings = outcome.findings();
    assert_eq!(
        reported(findings),
        [
            (
                "ui/tokens.ron",
                "speakers.Narrator.name_color".to_string(),
                "ui.speaker.no_tab"
            ),
            (
                "ui/tokens.ron",
                "speakers.Narrator.tab".to_string(),
                "ui.speaker.no_tab"
            ),
        ]
    );
    assert!(
        findings
            .iter()
            .all(|finding| finding.severity == Severity::Warning),
        "a name tab on the narrator is never an error"
    );
    let style = &outcome
        .plugin()
        .expect("a warning keeps the plugin")
        .tokens
        .speakers["Narrator"];
    assert_eq!(style.tab, None, "the tab has no effect");
    assert_eq!(style.name_color, None, "the name colour has no effect");
    assert!(style.prose_color.is_some(), "the prose fields stay live");
}

/// Spec §4, §10 and §14 rule 14: a key no say-line matches is one warning, and
/// the style stays live so it may be written ahead of its scenes.
#[test]
fn an_unmatched_key_is_one_warning_and_the_style_stays_live() {
    let plugin = load("{\"ace\": (), \"Mira Voss\": ()}");
    let plugin = plugin.plugin().expect("the style loads");
    let findings = ui::speaker_findings(
        plugin,
        &pack(
            &[("ace", "Ace Tanaka"), ("mira", "Mira Voss")],
            &[&["Ace Tanaka"]],
        ),
    );
    assert_eq!(
        reported(&findings),
        [(
            "ui/tokens.ron",
            "speakers.Mira Voss".to_string(),
            "ui.speaker.unmatched"
        )]
    );
    assert_eq!(findings[0].severity, Severity::Warning);
    assert!(plugin.tokens.speakers.contains_key("Mira Voss"));
}

/// Spec §4: an unknown colour token and an unknown component each fail the
/// plugin, under the id the token rules own.
#[test]
fn an_unknown_token_and_an_unknown_component_fail_the_plugin() {
    let outcome = load("{\"ace\": (name_color: \"{colors.ghost}\", tab: \"no-such-tab\")}");
    assert_eq!(
        reported(outcome.findings()),
        [
            (
                "ui/tokens.ron",
                "speakers.ace.name_color".to_string(),
                "ui.token.unknown"
            ),
            (
                "ui/tokens.ron",
                "speakers.ace.tab".to_string(),
                "ui.token.unknown"
            ),
        ]
    );
    assert!(outcome.plugin().is_none());
}

/// Spec §4: an entry's field the format does not have is `ui.parse`, at the
/// property the author wrote.
#[test]
fn an_unknown_field_in_an_entry_is_ui_parse() {
    let outcome = load("{\"ace\": (speed: 1.5)}");
    assert_eq!(
        reported(outcome.findings()),
        [(
            "ui/tokens.ron",
            "speakers.ace.speed".to_string(),
            "ui.parse"
        )]
    );
}

/// A whole Ogg stream's first page: the capture pattern, a one-segment table and
/// the 30-byte Vorbis identification header.
fn ogg_vorbis() -> Vec<u8> {
    let mut packet = b"\x01vorbis".to_vec();
    packet.extend_from_slice(&0u32.to_le_bytes());
    packet.push(2);
    packet.extend_from_slice(&44_100u32.to_le_bytes());
    packet.extend_from_slice(&[0; 12]);
    packet.push(0xB8);
    packet.push(1);

    let mut bytes = b"OggS".to_vec();
    bytes.push(0);
    bytes.push(0x02);
    bytes.extend_from_slice(&[0; 8]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.push(1);
    bytes.push(u8::try_from(packet.len()).expect("a packet one lacing byte states"));
    bytes.extend_from_slice(&packet);
    bytes
}

/// Spec §4, §11 and §14 rules 6 and 14: a blip is a sound file, so a real Ogg
/// Vorbis stream passes and a `.ogg` that holds anything else is
/// `ui.sound.format`, as a sound's own file is.
#[test]
fn a_blip_is_checked_as_a_sound_file() {
    let good = load_with(
        "{\"ace\": (blip: \"sfx/blip.ogg\")}",
        &[("sfx/blip.ogg", &ogg_vorbis())],
    );
    assert_eq!(reported(good.findings()), [], "{good:?}");
    assert!(good.plugin().is_some());

    let bad = load_with(
        "{\"ace\": (blip: \"sfx/blip.ogg\")}",
        &[("sfx/blip.ogg", b"not an Ogg Vorbis stream")],
    );
    assert_eq!(
        reported(bad.findings()),
        [("ui/sfx/blip.ogg", String::new(), "ui.sound.format")]
    );
    assert!(bad.plugin().is_none());
}

/// Spec §4 and §9: a blip's path is confined like a sound's, reported at the
/// token field the author wrote, and a blip the folder does not hold is
/// `ui.file.read`.
#[test]
fn a_blip_outside_ui_escapes_and_a_missing_one_cannot_be_read() {
    let escape = load("{\"ace\": (blip: \"../pit/blip.ogg\")}");
    assert_eq!(
        reported(escape.findings()),
        [(
            "ui/tokens.ron",
            "speakers.ace.blip".to_string(),
            "ui.path.escape"
        )]
    );

    let missing = load("{\"ace\": (blip: \"sfx/gone.ogg\")}");
    assert_eq!(
        reported(missing.findings()),
        [("ui/sfx/gone.ogg", String::new(), "ui.file.read")]
    );
}
