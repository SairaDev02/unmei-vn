//! Voice blips (sounds and speaker style spec §6, §14 rules 3 and 10): a blip
//! per revealed character that is not whitespace or Unicode punctuation, at most
//! one every 50 ms of wall-clock time, through the interface-event system as one
//! event of its own.
//!
//! The tests read [`InterfaceSoundRequests`] — the seam [`play_interface_sound`]
//! records before it touches the audio channel — with a stepped clock, so the
//! contract is which sound the reveal asks for and when.

use super::*;
use crate::core::SkipState;
use crate::presentation::play::{
    play_interface_sound, resolve_interface_sounds, InterfaceSoundRequests, InterfaceSounds,
    SoundRequest,
};

/// A sound file's bytes as the plugin's own check reads them: an Ogg capture
/// pattern and a whole Vorbis identification header as the first page's only
/// packet (spec §3).
const IDENTIFICATION_HEADER: [u8; 58] = {
    let mut bytes = [0_u8; 58];
    bytes[0] = b'O';
    bytes[1] = b'g';
    bytes[2] = b'g';
    bytes[3] = b'S';
    bytes[26] = 1;
    bytes[27] = 30;
    bytes[28] = 1;
    bytes[29] = b'v';
    bytes[30] = b'o';
    bytes[31] = b'r';
    bytes[32] = b'b';
    bytes[33] = b'i';
    bytes[34] = b's';
    bytes
};

/// The reference plugin's `tokens.ron`, with `speakers` appended: the rest of
/// the token table is the reference look's, so the play tree still draws.
fn tokens_with_speakers(speakers: &str) -> String {
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("reference-plugin");
    let tokens = std::fs::read_to_string(reference.join("tokens.ron")).unwrap();
    let body = tokens
        .trim_end()
        .strip_suffix(')')
        .expect("the reference tokens are a RON map");
    format!("{body}    speakers: {{\n{speakers}\n    }},\n)\n")
}

/// A copy of the demo pack whose plugin declares `sounds` and a `speakers` map,
/// with one real Ogg Vorbis file behind every sound and blip the test names.
fn blip_pack(speakers: &str, sounds: &[(&str, &str)], blips: &[&str]) -> tempfile::TempDir {
    let dir = temp_pack();
    let ui = dir.path().join("pack/ui");
    std::fs::create_dir_all(ui.join("sfx")).unwrap();
    let declared: Vec<String> = sounds
        .iter()
        .map(|(event, file)| format!("        \"{event}\": \"{file}\","))
        .collect();
    std::fs::write(
        ui.join("plugin.ron"),
        format!(
            "(\n    format_version: 1,\n    name: \"Blips\",\n    sounds: {{\n{}\n    }},\n)\n",
            declared.join("\n")
        ),
    )
    .unwrap();
    std::fs::write(ui.join("tokens.ron"), tokens_with_speakers(speakers)).unwrap();
    let files = sounds
        .iter()
        .map(|(_, file)| *file)
        .chain(blips.iter().copied());
    for file in files {
        std::fs::write(ui.join(file), IDENTIFICATION_HEADER).unwrap();
    }
    dir
}

/// A pack whose entry scene is the say-line `text` spoken by `speaker`.
fn line_pack(
    speaker: &str,
    text: &str,
    speakers: &str,
    sounds: &[(&str, &str)],
    blips: &[&str],
) -> tempfile::TempDir {
    let pack = blip_pack(speakers, sounds, blips);
    std::fs::write(
        pack.path().join("pack/scenes/first_meeting.unmei"),
        format!("{speaker}: {text}\n"),
    )
    .unwrap();
    pack
}

/// The boot resolution and the playback system, in the order the player's
/// `Update` runs them, with the boot's own requests drained.
fn blip_app(pack: &tempfile::TempDir) -> App {
    let mut app = app_for_pack(pack.path().join("pack"));
    app.init_resource::<InterfaceSoundRequests>().add_systems(
        Update,
        (
            resolve_interface_sounds
                .run_if(resource_exists::<Runtime>)
                .run_if(not(resource_exists::<InterfaceSounds>)),
            play_interface_sound,
        )
            .chain()
            .after(crate::RuntimeCoreSet),
    );
    app.update();
    app.update();
    app.world_mut()
        .resource_mut::<InterfaceSoundRequests>()
        .0
        .clear();
    app
}

/// Age the reveal by `seconds` and let the frame's playback read what it asked
/// for.
fn step(app: &mut App, seconds: f32) {
    advance_time(app, seconds);
    app.update();
}

/// Every sound request issued since the last take, in order.
fn requests(app: &mut App) -> Vec<SoundRequest> {
    std::mem::take(&mut app.world_mut().resource_mut::<InterfaceSoundRequests>().0)
}

/// The blip requests among the frame's requests.
fn blip_requests(app: &mut App) -> Vec<SoundRequest> {
    requests(app)
        .into_iter()
        .filter(|request| request.event == InterfaceEvent::VoiceBlip)
        .collect()
}

/// The speaker entry one test blips with.
const BLIPPING_NARRATOR: &str = "        \"Narrator\": (blip: \"sfx/blip.ogg\"),";

/// Spec §6, §14 rule 10: a blip plays once per revealed character that is not
/// whitespace and not Unicode punctuation, so a line of nine characters of which
/// five are letters and two are full-width punctuation sounds five times at one
/// character a frame.
#[test]
fn blips_skip_whitespace_and_unicode_punctuation() {
    let pack = line_pack(
        "Narrator",
        "a b。c、d!e",
        BLIPPING_NARRATOR,
        &[],
        &["sfx/blip.ogg"],
    );
    let mut app = blip_app(&pack);
    assert!(
        app.world().resource::<SettingsState>().voice_blips(),
        "Voice blips is on by default (spec §7)"
    );
    set_text_speed(&mut app, 0.06);
    render_dialogue(&mut app);

    for _ in 0..9 {
        step(&mut app, 0.06);
    }
    let blips = blip_requests(&mut app);
    assert_eq!(
        blips.len(),
        5,
        "one blip per letter, none for the space, `。`, `、` or `!`: {blips:?}"
    );
    assert!(blips.iter().all(|request| request.file == "sfx/blip.ogg"));

    step(&mut app, 1.0);
    assert_eq!(
        blip_requests(&mut app),
        vec![],
        "a whole line asks for no further blip"
    );
}

/// Spec §6, §14 rule 10: blips never come closer than 50 ms apart of wall-clock
/// time, whatever the player's speed: a reveal much faster than that thins its
/// blips out instead of buzzing. A repeat blip replaces the one before it, the
/// blip being one event of its own.
#[test]
fn blips_never_come_closer_than_fifty_milliseconds_apart() {
    let text = "a".repeat(400);
    let pack = line_pack("Narrator", &text, BLIPPING_NARRATOR, &[], &["sfx/blip.ogg"]);
    let mut app = blip_app(&pack);
    set_text_speed(&mut app, 0.001);
    render_dialogue(&mut app);

    for _ in 0..5 {
        step(&mut app, 0.04);
    }
    let blips = blip_requests(&mut app);
    assert_eq!(
        blips.len(),
        3,
        "0.2 s of reveal at 0.04 s a frame sounds on frames 1, 3 and 5: {blips:?}"
    );
    assert!(
        blips.iter().all(|request| request.file == "sfx/blip.ogg"),
        "every blip plays the speaker entry's file"
    );
    assert!(
        !blips[0].replaced && blips[1].replaced && blips[2].replaced,
        "each later blip replaces the one before it: {blips:?}"
    );
}

/// Spec §6, §14 rules 3 and 10: no blip plays at Instant.
#[test]
fn no_blip_plays_at_instant() {
    let pack = line_pack(
        "Narrator",
        "a long enough line to reveal",
        BLIPPING_NARRATOR,
        &[],
        &["sfx/blip.ogg"],
    );
    let mut app = blip_app(&pack);
    set_text_speed(&mut app, 0.0);
    render_dialogue(&mut app);
    let (_, full) = say_parts(&app);
    assert_eq!(drawn_prose(&app), full, "Instant draws the whole line");

    for _ in 0..10 {
        step(&mut app, 0.2);
    }
    assert_eq!(
        blip_requests(&mut app),
        vec![],
        "Instant reveals nothing character by character"
    );
}

/// Spec §6, §14 rule 3: no blip plays while text skip runs.
#[test]
fn no_blip_plays_while_text_skip_runs() {
    let pack = line_pack(
        "Narrator",
        "a long enough line to reveal",
        BLIPPING_NARRATOR,
        &[],
        &["sfx/blip.ogg"],
    );
    let mut app = blip_app(&pack);
    set_text_speed(&mut app, 0.06);
    render_dialogue(&mut app);
    app.world_mut().resource_mut::<SkipState>().engage();
    assert!(
        app.world().resource::<SkipState>().is_on(),
        "the seen toggle is engaged"
    );

    for _ in 0..5 {
        advance_time(&mut app, 0.06);
    }
    app.update();
    assert_eq!(
        blip_requests(&mut app),
        vec![],
        "a revealing line under skip sounds no blip (spec §14 rule 3)"
    );

    app.world_mut().resource_mut::<SkipState>().end();
    step(&mut app, 0.06);
    assert_eq!(
        blip_requests(&mut app).len(),
        1,
        "with skip off the same reveal blips again"
    );
}

/// Spec §6: no blip plays after a press completes the line, and none for the
/// characters the completing press revealed.
#[test]
fn no_blip_plays_after_a_press_completes_the_line() {
    let pack = line_pack(
        "Narrator",
        "a long enough line to reveal",
        BLIPPING_NARRATOR,
        &[],
        &["sfx/blip.ogg"],
    );
    let mut app = blip_app(&pack);
    set_text_speed(&mut app, 0.06);
    render_dialogue(&mut app);
    step(&mut app, 0.06);
    assert_eq!(
        blip_requests(&mut app).len(),
        1,
        "the first revealed character blips"
    );

    press_and_update(&mut app, KeyCode::Space);
    let (_, full) = say_parts(&app);
    render_dialogue(&mut app);
    assert_eq!(
        drawn_prose(&app),
        full,
        "the press completed the revealing line in place"
    );
    assert_eq!(
        blip_requests(&mut app),
        vec![],
        "the completing press sounds nothing itself"
    );
    for _ in 0..5 {
        step(&mut app, 0.1);
    }
    assert_eq!(
        blip_requests(&mut app),
        vec![],
        "a completed line asks for no further blip"
    );
}

/// Spec §6, §7: Voice blips off silences blips alone — every other interface
/// sound still plays.
#[test]
fn voice_blips_off_silences_blips_alone() {
    let pack = line_pack(
        "Narrator",
        "a line that speaks twice",
        BLIPPING_NARRATOR,
        &[("line.advance", "sfx/advance.ogg")],
        &["sfx/blip.ogg"],
    );
    let mut app = blip_app(&pack);
    app.world_mut()
        .resource_mut::<SettingsState>()
        .toggle_voice_blips();
    assert!(!app.world().resource::<SettingsState>().voice_blips());
    set_text_speed(&mut app, 0.06);
    render_dialogue(&mut app);
    for _ in 0..4 {
        step(&mut app, 0.06);
    }
    assert_eq!(blip_requests(&mut app), vec![], "blips are silent");

    set_text_speed(&mut app, 0.0);
    render_dialogue(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    assert_eq!(
        requests(&mut app),
        vec![SoundRequest {
            event: InterfaceEvent::LineAdvance,
            file: "sfx/advance.ogg".to_string(),
            replaced: false,
        }],
        "the advance still sounds with Voice blips off"
    );
}

/// Spec §6: no blip for a speaker no `speakers` entry matches, or one whose
/// entry names no `blip`.
#[test]
fn no_blip_for_an_unmatched_speaker_or_one_with_no_blip_entry() {
    for (speakers, expected) in [
        ("        \"Ace\": (blip: \"sfx/blip.ogg\"),", 0),
        ("        \"Narrator\": (pace: 1.0),", 0),
        (BLIPPING_NARRATOR, 1),
    ] {
        let pack = line_pack("Narrator", "Hello there", speakers, &[], &["sfx/blip.ogg"]);
        let mut app = blip_app(&pack);
        set_text_speed(&mut app, 0.06);
        render_dialogue(&mut app);
        step(&mut app, 0.06);
        assert_eq!(blip_requests(&mut app).len(), expected, "{speakers}");
    }
}

/// Spec §6: `line.advance` and the next line's first blip may play together, as
/// two different events overlapping.
#[test]
fn line_advance_and_the_next_lines_first_blip_play_together() {
    let pack = line_pack(
        "Narrator",
        "One line.",
        BLIPPING_NARRATOR,
        &[("line.advance", "sfx/advance.ogg")],
        &["sfx/blip.ogg"],
    );
    std::fs::write(
        pack.path().join("pack/scenes/first_meeting.unmei"),
        "Narrator: One line.\nNarrator: Two line.\n",
    )
    .unwrap();
    let mut app = blip_app(&pack);
    set_text_speed(&mut app, 0.06);
    render_dialogue(&mut app);
    step(&mut app, 0.06);
    assert_eq!(blip_requests(&mut app).len(), 1, "the first line blips");

    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Space);
    render_dialogue(&mut app);
    assert_eq!(say_parts(&app).1, "Two line.", "the second line is parked");
    step(&mut app, 0.06);
    let played = requests(&mut app);
    assert!(
        played
            .iter()
            .any(|request| request.event == InterfaceEvent::LineAdvance
                && request.file == "sfx/advance.ogg"
                && !request.replaced),
        "the advance sounded: {played:?}"
    );
    assert!(
        played
            .iter()
            .any(|request| request.event == InterfaceEvent::VoiceBlip
                && request.file == "sfx/blip.ogg"),
        "and the next line's first blip sounded beside it: {played:?}"
    );
    assert!(
        played
            .iter()
            .filter(|request| request.event == InterfaceEvent::VoiceBlip)
            .count()
            == 1,
        "one blip for the new line's first character: {played:?}"
    );
}
