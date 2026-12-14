//! The `sounds` map of the UI plugin format (sounds and speaker style spec §2,
//! §3, §9): the eleven interface events a key may name, the Ogg Vorbis header
//! every sound file carries, and the confinement and caps a sound obeys with
//! every other plugin file.
//!
//! A plugin is read through [`ui::load_from`] with a memory source, so each
//! fixture exercises the pass the check, the boot and the export run.

use std::fs;
use std::path::Path;

use unmei_engine::ui::{self, PluginOutcome};

/// The interface events of spec §1, spelled as its table spells them.
const EVENTS: [&str; 11] = [
    "choice.pick",
    "focus.move",
    "control.press",
    "menu.open",
    "menu.close",
    "menu.back",
    "confirm.show",
    "line.advance",
    "decision.resolve",
    "save.done",
    "load.done",
];

/// A manifest with no sounds declared.
const MANIFEST: &str = "(format_version: 1, name: \"Test\")";

/// The Vorbis identification header's own start: packet type 1, then the codec
/// name, which is what tells a Vorbis stream from every other Ogg codec.
const VORBIS_IDENTIFICATION: &[u8; 7] = b"\x01vorbis";

/// A manifest declaring one sound for one event.
fn sounding(event: &str, file: &str) -> String {
    format!("(format_version: 1, name: \"Test\", sounds: {{\"{event}\": \"{file}\"}})")
}

/// A temp pack whose `ui/` holds `files`, and nothing else: [`ui::load`] reads
/// that folder alone.
fn plugin_folder(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temp dir");
    for (rel, bytes) in files {
        write(dir.path(), &format!("ui/{rel}"), bytes);
    }
    dir
}

fn write(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("a parent")).expect("the parent");
    fs::write(path, bytes).expect("the file");
}

/// A file filled to `size` bytes without writing them: the caps read sizes, and
/// no rule reads a file this test does not hand to one.
fn sized(root: &Path, rel: &str, size: u64) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("a parent")).expect("the parent");
    fs::File::create(path)
        .expect("the file")
        .set_len(size)
        .expect("the size");
}

fn load(files: &[(&str, &[u8])]) -> PluginOutcome {
    let files = files
        .iter()
        .map(|(path, bytes)| ((*path).to_string(), bytes.to_vec()))
        .collect();
    ui::load_from(&ui::MemorySource::new(&ui::FOLDER, files))
}

/// `(file, path, rule)` for each finding: the shape rule 12 fixes.
fn reported(outcome: &PluginOutcome) -> Vec<(&str, String, &str)> {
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

fn messages(outcome: &PluginOutcome) -> String {
    outcome
        .findings()
        .iter()
        .map(|finding| finding.message.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Spec §14 rule 1's format half: `sounds` is optional, so a manifest without
/// one loads as it did before the map existed, with no finding.
#[test]
fn a_plugin_with_no_sounds_reports_nothing() {
    let outcome = load(&[("plugin.ron", MANIFEST.as_bytes())]);
    assert_eq!(reported(&outcome), [], "{}", messages(&outcome));
    let plugin = outcome.plugin().expect("the plugin loads");
    assert!(plugin.manifest.sounds.is_empty());
}

/// Rule 6 for the map's keys: a key that names no interface event is
/// `ui.sound.unknown`, reported at the manifest field the author wrote, and the
/// plugin fails as any plugin error does (spec §2, §11).
#[test]
fn a_key_that_names_no_event_is_ui_sound_unknown() {
    let manifest = "(format_version: 1, name: \"Test\", \
        sounds: {\"pick.choice\": \"sfx/tick.ogg\"})";
    let outcome = load(&[("plugin.ron", manifest.as_bytes())]);
    assert_eq!(
        reported(&outcome),
        [(
            "ui/plugin.ron",
            "sounds[\"pick.choice\"]".to_string(),
            "ui.sound.unknown"
        )]
    );
    assert!(
        messages(&outcome).contains("pick.choice"),
        "the message names the key: {}",
        messages(&outcome)
    );
    assert!(
        outcome.plugin().is_none(),
        "an error fails the plugin as a whole"
    );
}

/// An Ogg page whose only packet is `packet`: the capture pattern, the page
/// header, a one-segment table naming the packet's length, then the packet.
fn ogg_page(packet: &[u8]) -> Vec<u8> {
    let mut bytes = b"OggS".to_vec();
    bytes.push(0);
    bytes.push(0x02);
    bytes.extend_from_slice(&[0; 8]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.push(1);
    bytes.push(u8::try_from(packet.len()).expect("a packet one lacing byte states"));
    bytes.extend_from_slice(packet);
    bytes
}

/// The 30-byte Vorbis identification header: the codec name, version 0, two
/// channels at 44.1 kHz, then its bitrate and block-size fields.
fn vorbis_identification() -> Vec<u8> {
    let mut bytes = VORBIS_IDENTIFICATION.to_vec();
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.push(2);
    bytes.extend_from_slice(&44_100u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 12]);
    bytes.push(0xB8);
    bytes.push(1);
    bytes
}

/// A complete Ogg Vorbis stream's first page, and no audio.
fn ogg_vorbis() -> Vec<u8> {
    ogg_page(&vorbis_identification())
}

/// An Ogg Opus stream's first page: the same capture pattern, another codec.
fn ogg_opus() -> Vec<u8> {
    let mut packet = b"OpusHead".to_vec();
    packet.extend_from_slice(&[1, 2]);
    packet.extend_from_slice(&312u16.to_le_bytes());
    packet.extend_from_slice(&48_000u32.to_le_bytes());
    packet.extend_from_slice(&0i16.to_le_bytes());
    packet.push(0);
    ogg_page(&packet)
}

/// A RIFF/WAVE file: the one audio format mostly likely to be mistaken for an
/// Ogg file, because both are the sounds an author already holds.
fn wav() -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&36u32.to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&[1, 0, 1, 0]);
    bytes.extend_from_slice(&44_100u32.to_le_bytes());
    bytes.extend_from_slice(&88_200u32.to_le_bytes());
    bytes.extend_from_slice(&[2, 0, 16, 0]);
    bytes.extend_from_slice(b"data");
    bytes
}

/// Spec §1's eleven events each take a sound, and a real stream behind each one
/// passes: the map's keys are exactly the events the player sends.
#[test]
fn every_interface_event_takes_a_sound_the_plugin_ships() {
    let mut sounds = String::new();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for event in EVENTS {
        let file = format!("sfx/{event}.ogg");
        sounds.push_str(&format!("\"{event}\": \"{file}\", "));
        files.push((file, ogg_vorbis()));
    }
    let manifest = format!("(format_version: 1, name: \"Test\", sounds: {{{sounds}}})");
    let held: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .chain(std::iter::once(("plugin.ron", manifest.as_bytes())))
        .collect();

    let outcome = load(&held);
    assert_eq!(reported(&outcome), [], "{}", messages(&outcome));
    let plugin = outcome.plugin().expect("the plugin loads");
    assert_eq!(plugin.manifest.sounds.len(), EVENTS.len());
}

/// Spec §3: the format rule is the file's name and its bytes, so a sound under
/// another extension fails with `ui.sound.format` and the message names the
/// file.
#[test]
fn a_sound_named_other_than_ogg_is_ui_sound_format() {
    let manifest = sounding("menu.open", "sfx/open.wav");
    let outcome = load(&[
        ("plugin.ron", manifest.as_bytes()),
        ("sfx/open.wav", &wav()),
    ]);
    assert_eq!(
        reported(&outcome),
        [("ui/sfx/open.wav", String::new(), "ui.sound.format")]
    );
    assert!(
        messages(&outcome).contains("open.wav"),
        "the message names the file: {}",
        messages(&outcome)
    );
}

/// Spec §3's three rejections behind a `.ogg` name: a WAV's bytes, an Ogg Opus
/// stream's identification header, and a Vorbis header cut inside itself.
#[test]
fn a_file_that_is_not_ogg_vorbis_is_ui_sound_format() {
    let manifest = "(format_version: 1, name: \"Test\", sounds: {
        \"choice.pick\": \"sfx/wav.ogg\",
        \"menu.open\": \"sfx/opus.ogg\",
        \"menu.close\": \"sfx/cut.ogg\",
    })";
    let mut cut = vorbis_identification();
    cut.truncate(20);
    let outcome = load(&[
        ("plugin.ron", manifest.as_bytes()),
        ("sfx/wav.ogg", &wav()),
        ("sfx/opus.ogg", &ogg_opus()),
        ("sfx/cut.ogg", &ogg_page(&cut)),
    ]);
    assert_eq!(
        reported(&outcome),
        [
            ("ui/sfx/cut.ogg", String::new(), "ui.sound.format"),
            ("ui/sfx/opus.ogg", String::new(), "ui.sound.format"),
            ("ui/sfx/wav.ogg", String::new(), "ui.sound.format"),
        ]
    );
}

/// The accept half over a real stream: the demo pack's own `sfx_select.ogg`
/// opens with the capture pattern and the identification header a decoder reads,
/// so the plugin that names it passes.
#[test]
fn a_real_ogg_vorbis_file_passes() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/demo-pack/assets/audio/sfx_select.ogg");
    let bytes = fs::read(&path).unwrap_or_else(|error| {
        panic!("{} reads: {error}", path.display());
    });
    let manifest = sounding("choice.pick", "sfx/pick.ogg");
    let outcome = load(&[
        ("plugin.ron", manifest.as_bytes()),
        ("sfx/pick.ogg", &bytes),
    ]);
    assert_eq!(reported(&outcome), [], "{}", messages(&outcome));
    assert!(outcome.plugin().is_some(), "the plugin loads");
}

/// Spec §9 counts a sound with every other file: the three file caps belong to
/// the folder, so a `.ogg` files are reached through the files a plugin's sounds
/// are. Every padding file carries an `.ogg` name, and the caps read its size and
/// never open it, so a pack at a cap passes and one byte or file over fails.
#[test]
fn sound_files_count_toward_the_three_file_caps() {
    let counted = plugin_folder(&[("plugin.ron", MANIFEST.as_bytes())]);
    for index in 0..ui::MAX_FILES - 1 {
        sized(counted.path(), &format!("ui/sfx/pad-{index:04}.ogg"), 0);
    }
    assert_eq!(
        reported(&ui::load(counted.path())),
        [],
        "{} files is the cap",
        ui::MAX_FILES
    );
    sized(counted.path(), "ui/sfx/one-more.ogg", 0);
    assert_eq!(
        reported(&ui::load(counted.path())),
        [("ui/", String::new(), "ui.cap")],
        "one `.ogg` file over the count fails it"
    );

    let largest = plugin_folder(&[("plugin.ron", MANIFEST.as_bytes())]);
    sized(largest.path(), "ui/sfx/pick.ogg", ui::MAX_FILE_BYTES);
    assert_eq!(
        reported(&ui::load(largest.path())),
        [],
        "{} bytes is the cap",
        ui::MAX_FILE_BYTES
    );
    sized(largest.path(), "ui/sfx/pick.ogg", ui::MAX_FILE_BYTES + 1);
    assert_eq!(
        reported(&ui::load(largest.path())),
        [("ui/sfx/pick.ogg", String::new(), "ui.cap")]
    );

    let total = plugin_folder(&[("plugin.ron", MANIFEST.as_bytes())]);
    let manifest = u64::try_from(MANIFEST.len()).expect("a small manifest");
    for index in 0..3 {
        sized(
            total.path(),
            &format!("ui/sfx/long-{index}.ogg"),
            ui::MAX_FILE_BYTES,
        );
    }
    let remainder = ui::MAX_TOTAL_BYTES - 3 * ui::MAX_FILE_BYTES - manifest;
    sized(total.path(), "ui/sfx/rest.ogg", remainder);
    assert_eq!(
        reported(&ui::load(total.path())),
        [],
        "the total is the cap exactly"
    );
    sized(total.path(), "ui/sfx/rest.ogg", remainder + 1);
    assert_eq!(
        reported(&ui::load(total.path())),
        [("ui/", String::new(), "ui.cap")],
        "one `.ogg` byte over the total fails it"
    );
}

/// Spec §9: a sound is confined like a font or an image, so a path that leaves
/// `ui/` is `ui.path.escape` reported at the manifest field the author wrote,
/// and the file behind it is never read.
#[test]
fn a_sound_path_outside_ui_escapes() {
    let manifest = sounding("menu.open", "../pit/open.ogg");
    let outcome = load(&[
        ("plugin.ron", manifest.as_bytes()),
        ("pit/open.ogg", &wav()),
    ]);
    assert_eq!(
        reported(&outcome),
        [(
            "ui/plugin.ron",
            "sounds[\"menu.open\"]".to_string(),
            "ui.path.escape"
        )],
        "only the escape is reported, so the file it named was never read"
    );
}

/// Spec §9: an unreadable sound is `ui.file.read`, reported at the file the
/// manifest names, as an unreadable image is.
#[test]
fn an_unreadable_sound_is_ui_file_read() {
    let manifest = sounding("menu.open", "sfx/gone.ogg");
    let outcome = load(&[("plugin.ron", manifest.as_bytes())]);
    assert_eq!(
        reported(&outcome),
        [("ui/sfx/gone.ogg", String::new(), "ui.file.read")]
    );
    assert!(
        messages(&outcome).contains("sound"),
        "the message says what could not be read: {}",
        messages(&outcome)
    );
}
