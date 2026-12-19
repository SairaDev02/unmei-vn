//! The stage plugin's static rules (stage plugin spec §1, §2, §11, §13): the
//! reference stage, the `stage/` folder's outcome, its format version, the five
//! positions, the folder's confinement, its caps and the PNG rule.
//!
//! Each fixture is a synthetic pack in a temp dir or a memory source, so a rule
//! is asserted independently of the demo pack. A pack that holds `stage/` always
//! loads: the plugin's outcome is the pack's own field, never a load error.

use std::fs;
use std::path::Path;

use unmei_engine::stage::{self, StageOutcome};

const PACK_RON: &str = "(name: \"stage plugin\", entry: \"main\")";
const STATE_RON: &str = "(met_ace: false,)";
const MAIN_SCENE: &str = "Narrator: A clean line.\n";

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

const AUTO: &str = "(spacing: 240.0, y: -120.0, scale: 1.0, layer: 0)";

fn placement(x: f32, y: f32, scale: f32, layer: i32, flip: bool) -> String {
    format!("(x: {x:?}, y: {y:?}, scale: {scale:?}, layer: {layer}, flip: {flip})")
}

fn stage_file(positions: &[(&str, String)], auto: &str) -> String {
    let entries: Vec<String> = positions
        .iter()
        .map(|(name, body)| format!("        \"{name}\": {body},"))
        .collect();
    format!(
        "(\n    format_version: 1,\n    positions: {{\n{}\n    }},\n    auto: {auto},\n)",
        entries.join("\n")
    )
}

fn reference_positions() -> Vec<(&'static str, String)> {
    [
        ("far_left", -480.0),
        ("left", -240.0),
        ("center", 0.0),
        ("right", 240.0),
        ("far_right", 480.0),
    ]
    .into_iter()
    .map(|(name, x)| (name, placement(x, -120.0, 1.0, 0, false)))
    .collect()
}

fn stage_with_backgrounds(backgrounds: &str) -> String {
    stage_file(&reference_positions(), AUTO).replace(
        "    auto:",
        &format!("    backgrounds: {{{backgrounds}}},\n    auto:"),
    )
}

fn stage_with_focus(focus: &str) -> String {
    stage_file(&reference_positions(), AUTO)
        .replace("    auto:", &format!("    focus: {focus},\n    auto:"))
}

/// The reference-positions stage file with `extra` sections inserted before
/// `auto`.
fn stage_with_sections(extra: &str) -> String {
    stage_file(&reference_positions(), AUTO).replace("    auto:", &format!("{extra}    auto:"))
}

fn stage_with(positions: &[(&str, String)]) -> StageOutcome {
    let text = stage_file(positions, AUTO);
    stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", text.as_str())],
    ))
}

fn stage_with_npcs(positions: &[(&str, String)], npcs: &str) -> StageOutcome {
    let text =
        stage_file(positions, AUTO).replace("    auto:", &format!("    npcs: {npcs},\n    auto:"));
    stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", text.as_str())],
    ))
}

fn stage_with_bytes(files: &[(&str, Vec<u8>)]) -> StageOutcome {
    let files: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(path, bytes)| ((*path).to_string(), bytes.clone()))
        .collect();
    stage::load_from(&stage::MemorySource::new(&stage::FOLDER, files))
}

fn reported(outcome: &StageOutcome) -> Vec<(&str, String, &str)> {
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

fn messages(outcome: &StageOutcome) -> String {
    outcome
        .findings()
        .iter()
        .map(|finding| finding.message.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Write one fixture pack: a pack that loads on its own, plus `files`.
fn pack(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temp dir");
    for (rel, text) in [
        ("pack.ron", PACK_RON),
        ("state.ron", STATE_RON),
        ("scenes/main.unmei", MAIN_SCENE),
    ] {
        write(dir.path(), rel, text.as_bytes());
    }
    fs::create_dir_all(dir.path().join("npcs")).expect("the npcs folder");
    for (rel, bytes) in files {
        write(dir.path(), rel, bytes);
    }
    dir
}

fn write(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("a parent")).expect("the parent");
    fs::write(path, bytes).expect("the file");
}

/// A PNG header claiming `side`x`side`, and no pixel data. Both the format rule
/// and the cap read the header alone.
fn png_header(side: u32) -> Vec<u8> {
    let mut bytes = PNG_SIGNATURE.to_vec();
    bytes.extend_from_slice(&13u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&side.to_be_bytes());
    bytes.extend_from_slice(&side.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
    bytes.extend_from_slice(&0u32.to_be_bytes());
    bytes
}

/// A rounded PNG-shaped file of `size` bytes: the header says 2x2, and the
/// bytes past it are zeros the caps never read.
fn sized_png(root: &Path, rel: &str, size: u64) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("a parent")).expect("the parent");
    let mut file = fs::File::create(&path).expect("the file");
    std::io::Write::write_all(&mut file, &png_header(2)).expect("the header");
    file.set_len(size).expect("the size");
}

fn symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link);
        Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
    }
}

fn directory_link(target: &Path, link: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, link)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link);
        Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
    }
}

/// Link `target` at `link`, as a folder link when `directory` asks for one.
/// Windows without Developer Mode or the symlink privilege refuses to create
/// one, and a test that cannot make its link skips rather than failing; the CI
/// gate and every other platform run the case for real.
fn linked(target: &Path, link: &Path, directory: bool) -> bool {
    let made = if directory {
        directory_link(target, link)
    } else {
        symlink(target, link)
    };
    match made {
        Ok(()) => true,
        Err(error) => {
            eprintln!("skipped: the platform refused a symlink: {error}");
            false
        }
    }
}

/// Rule 1: a pack with no `stage/` has no plugin and no finding, and its stage
/// is the reference stage.
#[test]
fn a_pack_with_no_stage_folder_has_no_plugin() {
    let dir = pack(&[]);
    let loaded = unmei_engine::load_pack(dir.path()).expect("the pack loads");
    assert_eq!(loaded.stage, StageOutcome::Absent);
    assert_eq!(reported(&loaded.stage), []);
    assert_eq!(stage::load(dir.path()), StageOutcome::Absent);
}

/// A stage plugin that writes the reference stage's numbers loads them, and
/// the folder's own `stage.ron` is not judged as an image.
#[test]
fn a_valid_stage_plugin_loads_its_positions_and_auto() {
    let outcome = stage_with(&reference_positions());
    assert_eq!(
        reported(&outcome),
        [],
        "a clean plugin reports nothing: {}",
        messages(&outcome)
    );
    assert_eq!(outcome.stage(), Some(&stage::Stage::reference()));
}

/// A plugin's own position and `auto` numbers reach the stage description, and
/// an omitted `flip` is no mirroring.
#[test]
fn a_plugins_own_numbers_are_the_stage_it_draws() {
    let positions = vec![
        (
            "far_left",
            "(x: -500, y: -100, scale: 0.8, layer: 1, flip: true)".to_string(),
        ),
        (
            "left",
            "(x: -250.0, y: -110.0, scale: 0.9, layer: 0)".to_string(),
        ),
        (
            "center",
            "(x: 5.0, y: -130.0, scale: 1.1, layer: 2)".to_string(),
        ),
        (
            "right",
            "(x: 250.0, y: -110.0, scale: 0.9, layer: 0)".to_string(),
        ),
        (
            "far_right",
            "(x: 500.0, y: -100.0, scale: 0.8, layer: 1, flip: true)".to_string(),
        ),
    ];
    let auto = "(spacing: 200.0, y: -90.0, scale: 0.75, layer: 3)";
    let text = stage_file(&positions, auto);
    let outcome = stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", text.as_str())],
    ));
    let loaded = outcome.stage().expect("the plugin loads");
    let far_left = loaded.placement(stage::Position::FarLeft);
    assert_eq!(
        (
            far_left.x,
            far_left.y,
            far_left.scale,
            far_left.layer,
            far_left.flip
        ),
        (-500.0, -100.0, 0.8, 1, true)
    );
    let left = loaded.placement(stage::Position::Left);
    assert_eq!((left.x, left.scale, left.flip), (-250.0, 0.9, false));
    let center = loaded.placement(stage::Position::Center);
    assert_eq!((center.x, center.layer), (5.0, 2));
    assert_eq!(loaded.auto.spacing, 200.0);
    assert_eq!(loaded.auto.y, -90.0);
    assert_eq!(loaded.auto.scale, 0.75);
    assert_eq!(loaded.auto.layer, 3);
    assert_eq!(
        loaded.arranged(0, 2).x,
        -100.0,
        "a spacing of 200 centres two sprites 100 px either side"
    );
}

/// A `stage/` with no `stage.ron` is a failed plugin, and the pack still loads.
#[test]
fn a_stage_folder_without_the_file_fails_the_plugin_only() {
    let dir = pack(&[("stage/backdrop.png", &png_header(2))]);
    let loaded = unmei_engine::load_pack(dir.path()).expect("the pack still loads");
    assert_eq!(
        reported(&loaded.stage),
        [("stage/stage.ron", String::new(), "stage.file.read")]
    );
    assert!(loaded.stage.stage().is_none(), "no stage is loaded");
}

/// A `stage.ron` that is not RON is `stage.parse`.
#[test]
fn a_stage_file_that_is_not_ron_is_stage_parse() {
    let outcome = stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", "format_version = 1")],
    ));
    assert_eq!(
        reported(&outcome),
        [("stage/stage.ron", String::new(), "stage.parse")]
    );
}

/// Version 1 is the only version this build reads, and the version is judged
/// before the rest of the file's shape: a later version's fields are not
/// reported as parse errors.
#[test]
fn a_later_format_version_is_stage_version() {
    let outcome = stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[(
            "stage.ron",
            "(format_version: 2, looks: {\"sepia\": ()}, positions: {})",
        )],
    ));
    assert_eq!(
        reported(&outcome),
        [(
            "stage/stage.ron",
            "format_version".to_string(),
            "stage.version"
        )]
    );
    assert!(
        messages(&outcome).contains("version 1"),
        "the message names version 1: {}",
        messages(&outcome)
    );
}

/// Spec §2: every one of the five positions is required, and a missing one is
/// `stage.parse` at that position's own field.
#[test]
fn every_one_of_the_five_positions_is_required() {
    let positions = reference_positions();
    for (index, (name, _)) in positions.iter().enumerate() {
        let mut missing = positions.clone();
        missing.remove(index);
        let outcome = stage_with(&missing);
        assert_eq!(
            reported(&outcome),
            [(
                "stage/stage.ron",
                format!("positions.{name}"),
                "stage.parse"
            )],
            "omitting `{name}` leaves one finding, at its field: {}",
            messages(&outcome)
        );
    }
}

/// A position name outside the fixed list is `stage.parse` at its key, and the
/// five real positions still load.
#[test]
fn a_position_outside_the_fixed_list_is_stage_parse() {
    let mut positions = reference_positions();
    positions.push(("middle", placement(10.0, -120.0, 1.0, 0, false)));
    let outcome = stage_with(&positions);
    assert_eq!(
        reported(&outcome),
        [(
            "stage/stage.ron",
            "positions.middle".to_string(),
            "stage.parse"
        )]
    );
    assert!(
        messages(&outcome).contains("far_left"),
        "the message names the five positions: {}",
        messages(&outcome)
    );
}

/// A field the stage format does not accept is `stage.parse`, at every level.
#[test]
fn a_field_the_format_does_not_accept_is_stage_parse() {
    let positions = reference_positions();
    let unknown_top_level = stage_file(&positions, AUTO).replace(
        "    format_version: 1,",
        "    format_version: 1,\n    velocity: 3,",
    );
    let outcome = stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", unknown_top_level.as_str())],
    ));
    assert_eq!(
        reported(&outcome),
        [("stage/stage.ron", String::new(), "stage.parse")],
        "{}",
        messages(&outcome)
    );

    let mut typo = reference_positions();
    typo[0].1 = "(x: -480.0, y: -120.0, scale: 1.0, layer: 0, flpi: true)".to_string();
    let outcome = stage_with(&typo);
    assert_eq!(
        reported(&outcome),
        [("stage/stage.ron", String::new(), "stage.parse")],
        "{}",
        messages(&outcome)
    );

    let mut no_auto = stage_file(&positions, AUTO);
    no_auto = no_auto.replace(
        "    auto: (spacing: 240.0, y: -120.0, scale: 1.0, layer: 0),\n",
        "",
    );
    let outcome = stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", no_auto.as_str())],
    ));
    assert_eq!(
        reported(&outcome),
        [("stage/stage.ron", String::new(), "stage.parse")],
        "{}",
        messages(&outcome)
    );
}

/// A source that lists a path outside its root is refused like a folder's link
/// out: confinement is a rule of the pass, not a promise of one source.
#[test]
fn a_memory_source_path_outside_the_root_escapes() {
    let text = stage_file(&reference_positions(), AUTO);
    let source = stage::MemorySource::from_text(&stage::FOLDER, &[("../stage.ron", text.as_str())]);
    assert_eq!(
        reported(&stage::load_from(&source)),
        [("stage/../stage.ron", String::new(), "stage.path.escape")]
    );
}

/// A symlink out of `stage/` is an escape, and the file behind it is not read.
/// The file behind it is bait: an image the cap would reject, so a plugin that
/// read it would report `stage.cap` beside the escape.
#[test]
fn a_symlink_out_of_the_stage_folder_escapes() {
    let bait = png_header(9000);
    let dir = pack(&[("pit/secret.png", &bait)]);
    let secret = dir.path().join("pit/secret.png");
    let link = dir.path().join("stage/link.png");
    fs::create_dir_all(link.parent().expect("a parent")).expect("the parent");
    if !linked(&secret, &link, false) {
        return;
    }
    write(
        dir.path(),
        "stage/stage.ron",
        stage_file(&reference_positions(), AUTO).as_bytes(),
    );

    let outcome = stage::load(dir.path());
    assert_eq!(
        reported(&outcome),
        [("stage/link.png", String::new(), "stage.path.escape")],
        "only the escape is reported, so the file behind it was never read"
    );
}

/// A `stage/` that is a link to a folder outside the pack is an escape, and
/// nothing inside its target is read. The target holds a valid plugin, so a
/// build that followed the link would load it instead of reporting one finding.
#[test]
fn a_stage_folder_that_links_out_of_the_pack_fails() {
    let outside = tempfile::tempdir().expect("a temp dir");
    write(
        outside.path(),
        "stage.ron",
        stage_file(&reference_positions(), AUTO).as_bytes(),
    );
    let dir = pack(&[]);
    if !linked(outside.path(), &dir.path().join("stage"), true) {
        return;
    }

    let outcome = stage::load(dir.path());
    assert_eq!(
        reported(&outcome),
        [("stage/", String::new(), "stage.path.escape")],
        "the folder's own escape is the only finding, so its target was never listed"
    );
}

/// §11: every image is PNG. Another extension and PNG-named non-PNG bytes each
/// fail with `stage.image.format`, and the message names the file.
#[test]
fn an_image_that_is_not_png_is_stage_image_format() {
    let stage_ron = stage_file(&reference_positions(), AUTO);
    let jpeg = b"\xFF\xD8\xFF\xE0 not a png";
    let outcome = stage_with_bytes(&[
        ("stage.ron", stage_ron.clone().into_bytes()),
        ("rain.jpg", jpeg.to_vec()),
    ]);
    assert_eq!(
        reported(&outcome),
        [("stage/rain.jpg", String::new(), "stage.image.format")],
        "{}",
        messages(&outcome)
    );
    assert!(
        messages(&outcome).contains("rain.jpg"),
        "the message names the file: {}",
        messages(&outcome)
    );

    let outcome = stage_with_bytes(&[
        ("stage.ron", stage_ron.into_bytes()),
        ("rain.png", jpeg.to_vec()),
    ]);
    assert_eq!(
        reported(&outcome),
        [("stage/rain.png", String::new(), "stage.image.format")],
        "{}",
        messages(&outcome)
    );
}

/// §11's image cap: a PNG at 4096 px on a side passes, one pixel over fails,
/// and a valid PNG beside a valid `stage.ron` adds no finding.
#[test]
fn the_image_cap_passes_at_the_limit_and_fails_one_pixel_over() {
    let stage_ron = stage_file(&reference_positions(), AUTO).into_bytes();
    let outcome = stage_with_bytes(&[
        ("stage.ron", stage_ron.clone()),
        ("big.png", png_header(stage::MAX_IMAGE_SIDE)),
    ]);
    assert_eq!(reported(&outcome), [], "a PNG at the cap passes");

    let outcome = stage_with_bytes(&[
        ("stage.ron", stage_ron),
        ("big.png", png_header(stage::MAX_IMAGE_SIDE + 1)),
    ]);
    assert_eq!(
        reported(&outcome),
        [("stage/big.png", String::new(), "stage.cap")],
        "one pixel over fails"
    );
    assert!(
        messages(&outcome).contains(&stage::MAX_IMAGE_SIDE.to_string()),
        "the message names the cap: {}",
        messages(&outcome)
    );
}

/// §11's caps are the spec's numbers: the three file-level ones, the image
/// side, the entry counts of the later fields and the motion limits.
#[test]
fn the_caps_are_the_specs_numbers() {
    let caps = stage::FOLDER.caps();
    assert_eq!(caps.files, 256);
    assert_eq!(caps.file_bytes, 16 * 1024 * 1024);
    assert_eq!(caps.total_bytes, 64 * 1024 * 1024);
    assert_eq!(stage::MAX_IMAGE_SIDE, 4096);
    assert_eq!(stage::MAX_NPC_ENTRIES, 128);
    assert_eq!(stage::MAX_BACKGROUND_ENTRIES, 128);
    assert_eq!(stage::MAX_EFFECT_ENTRIES, 64);
    assert_eq!(stage::MAX_TRANSITION_ENTRIES, 64);
    assert_eq!(stage::MAX_AMBIENT_ENTRIES, 64);
    assert_eq!(stage::MAX_LOOK_ENTRIES, 64);
    assert_eq!(stage::MAX_KEYFRAMES, 64);
    assert_eq!(stage::MAX_TRACK_MS, 10_000);
}

/// One file over the file-count cap fails the folder, and one fewer passes.
#[test]
fn the_file_count_cap_passes_at_the_limit_and_fails_one_over() {
    let dir = pack(&[(
        "stage/stage.ron",
        stage_file(&reference_positions(), AUTO).as_bytes(),
    )]);
    let tiny = png_header(2);
    for index in 1..stage::MAX_FILES {
        write(dir.path(), &format!("stage/extra-{index:04}.png"), &tiny);
    }
    assert_eq!(
        reported(&stage::load(dir.path())),
        [],
        "{} files is the cap",
        stage::MAX_FILES
    );

    write(dir.path(), "stage/one-more.png", &tiny);
    let outcome = stage::load(dir.path());
    assert_eq!(reported(&outcome), [("stage/", String::new(), "stage.cap")]);
    let message = messages(&outcome);
    assert!(
        message.contains(&stage::MAX_FILES.to_string())
            && message.contains(&(stage::MAX_FILES + 1).to_string()),
        "the message names the cap and the count found: {message}"
    );
}

/// One file over the per-file cap fails it, and the file at the cap passes.
#[test]
fn the_file_size_cap_passes_at_the_limit_and_fails_one_byte_over() {
    let dir = pack(&[(
        "stage/stage.ron",
        stage_file(&reference_positions(), AUTO).as_bytes(),
    )]);
    sized_png(dir.path(), "stage/padding.png", stage::MAX_FILE_BYTES);
    assert_eq!(
        reported(&stage::load(dir.path())),
        [],
        "the cap is inclusive"
    );

    sized_png(dir.path(), "stage/padding.png", stage::MAX_FILE_BYTES + 1);
    let outcome = stage::load(dir.path());
    assert_eq!(
        reported(&outcome),
        [("stage/padding.png", String::new(), "stage.cap")]
    );
    let message = messages(&outcome);
    assert!(
        message.contains(&stage::MAX_FILE_BYTES.to_string()),
        "the message names the cap: {message}"
    );
}

/// The folder's total is a cap of its own, beside the per-file one.
#[test]
fn the_total_size_cap_passes_at_the_limit_and_fails_one_byte_over() {
    let stage_ron = stage_file(&reference_positions(), AUTO).into_bytes();
    let dir = pack(&[("stage/stage.ron", &stage_ron)]);
    for index in 0..3 {
        sized_png(
            dir.path(),
            &format!("stage/big-{index}.png"),
            stage::MAX_FILE_BYTES,
        );
    }
    let manifest = u64::try_from(stage_ron.len()).expect("a small stage file");
    let remainder = stage::MAX_TOTAL_BYTES - 3 * stage::MAX_FILE_BYTES - manifest;
    sized_png(dir.path(), "stage/rest.png", remainder);
    assert_eq!(
        reported(&stage::load(dir.path())),
        [],
        "the total is the cap exactly"
    );

    sized_png(dir.path(), "stage/rest.png", remainder + 1);
    let outcome = stage::load(dir.path());
    assert_eq!(reported(&outcome), [("stage/", String::new(), "stage.cap")]);
    let message = messages(&outcome);
    assert!(
        message.contains(&stage::MAX_TOTAL_BYTES.to_string()),
        "the message names the cap: {message}"
    );
}

/// A memory source accepts and rejects exactly what a folder does.
#[test]
fn a_memory_source_runs_the_same_rules() {
    let clean = stage_with(&reference_positions());
    assert_eq!(reported(&clean), []);
    assert!(clean.stage().is_some());

    let bad_version = stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", "(format_version: 3)")],
    ));
    assert_eq!(
        reported(&bad_version),
        [(
            "stage/stage.ron",
            "format_version".to_string(),
            "stage.version"
        )]
    );
}

/// Spec §2: an `npcs` entry may set an `offset` and opt out of mirroring with
/// `flip: false`; an entry that sets neither takes offset (0, 0) and flips
/// where its position asks, and an omitted map holds no entries.
#[test]
fn a_plugins_npcs_map_records_offsets_and_flip_opt_out() {
    let npcs = r#"{
        "ace": (offset: (x: 10.0, y: -20.0), flip: false),
        "mira": (),
    }"#;
    let outcome = stage_with_npcs(&reference_positions(), npcs);
    assert_eq!(
        reported(&outcome),
        [],
        "a valid npcs map reports nothing: {}",
        messages(&outcome)
    );
    let loaded = outcome.stage().expect("the plugin loads");
    assert_eq!(
        loaded.npc("ace"),
        &stage::NpcEntry {
            offset: stage::Offset { x: 10.0, y: -20.0 },
            flip: false,
            idle: None,
        }
    );
    assert_eq!(loaded.npc("mira"), &stage::NpcEntry::default());
    assert_eq!(loaded.npc("zed"), &stage::NpcEntry::default());
    assert_eq!(loaded.npcs.len(), 2);

    let without = stage_with(&reference_positions());
    let loaded = without.stage().expect("the plugin loads");
    assert!(loaded.npcs.is_empty(), "an omitted npcs map is empty");
}

/// A field the `npcs` map or an entry does not accept is `stage.parse`.
#[test]
fn a_field_the_npcs_entry_does_not_accept_is_stage_parse() {
    let typo = r#"{
        "ace": (flpi: false),
    }"#;
    let outcome = stage_with_npcs(&reference_positions(), typo);
    assert_eq!(
        reported(&outcome),
        [("stage/stage.ron", String::new(), "stage.parse")],
        "{}",
        messages(&outcome)
    );

    let offset_typo = r#"{
        "ace": (offset: (x: 1.0, z: 2.0)),
    }"#;
    let outcome = stage_with_npcs(&reference_positions(), offset_typo);
    assert_eq!(
        reported(&outcome),
        [("stage/stage.ron", String::new(), "stage.parse")],
        "{}",
        messages(&outcome)
    );
}

/// §11: the `npcs` map holds at most 128 entries, and the 129th fails the
/// plugin with `stage.cap` at the map's field.
#[test]
fn the_npcs_entry_cap_passes_at_the_limit_and_fails_one_over() {
    let entries = |count: usize| -> String {
        let rows: Vec<String> = (0..count)
            .map(|index| format!("        \"npc{index:03}\": (),"))
            .collect();
        format!("{{\n{}\n    }}", rows.join("\n"))
    };
    let at_limit = entries(stage::MAX_NPC_ENTRIES);
    let outcome = stage_with_npcs(&reference_positions(), &at_limit);
    assert_eq!(
        reported(&outcome),
        [],
        "the cap is inclusive: {}",
        messages(&outcome)
    );

    let over = entries(stage::MAX_NPC_ENTRIES + 1);
    let outcome = stage_with_npcs(&reference_positions(), &over);
    assert_eq!(
        reported(&outcome),
        [("stage/stage.ron", "npcs".to_string(), "stage.cap")],
        "{}",
        messages(&outcome)
    );
    let message = messages(&outcome);
    assert!(
        message.contains(&stage::MAX_NPC_ENTRIES.to_string()),
        "the message names the cap: {message}"
    );
}

/// Spec §2, §13: an `npcs` key that names no NPC in the pack warns, and the
/// pack and its stage plugin still load.
#[test]
fn an_npcs_key_naming_no_npc_warns_and_never_fails_the_pack() {
    let npc = "(id: \"ace\", name: \"Ace\", decisions: {},)";
    let dir = pack(&[("npcs/ace.ron", npc.as_bytes())]);
    let text = stage_file(&reference_positions(), AUTO).replace(
        "    auto:",
        "    npcs: {\n        \"ace\": (offset: (x: 5.0, y: 0.0)),\n        \"ghost\": (flip: false),\n    },\n    auto:",
    );
    write(dir.path(), "stage/stage.ron", text.as_bytes());
    let loaded = unmei_engine::load_pack(dir.path()).expect("the pack still loads");
    let stage = loaded.stage.stage().expect("the stage plugin still loads");
    let findings = stage::npc_findings(stage, &loaded.pack);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].rule, "stage.npc.unknown");
    assert_eq!(
        findings[0].severity,
        unmei_engine::finding::Severity::Warning
    );
    assert_eq!(findings[0].file, "stage/stage.ron");
    assert_eq!(
        findings[0].path,
        unmei_engine::finding::Location::Field("npcs.ghost".to_string())
    );
    assert!(findings[0].message.contains("ghost"), "{findings:?}");
}

/// Spec §5: a `backgrounds` entry carries its fit, its `stage/` image override,
/// its treatment fields and its vignette, and every omitted field keeps today's
/// background.
#[test]
fn backgrounds_entries_load_their_fit_image_treatment_and_vignette() {
    let backgrounds = r#"
        "gate": (
            fit: "cover",
            image: "gate_blurred.png",
            tint: (r: 1.0, g: 0.5, b: 0.25, a: 0.8),
            brightness: 0.75,
            saturation: 0.5,
            vignette: 0.6,
        ),
        "plain": (),
    "#;
    let text = stage_with_backgrounds(backgrounds);
    let outcome = stage_with_bytes(&[
        ("stage.ron", text.into_bytes()),
        ("gate_blurred.png", png_header(2)),
    ]);
    assert_eq!(reported(&outcome), [], "{}", messages(&outcome));
    let stage = outcome.stage().expect("the plugin loads");
    assert_eq!(stage.backgrounds.len(), 2);

    let gate = stage.backgrounds.style("gate");
    assert_eq!(gate.fit, stage::Fit::Cover);
    assert_eq!(gate.image.as_deref(), Some("gate_blurred.png"));
    assert_eq!(
        gate.treatment.tint,
        stage::Color {
            r: 1.0,
            g: 0.5,
            b: 0.25,
            a: 0.8,
        }
    );
    assert_eq!(gate.treatment.brightness, 0.75);
    assert_eq!(gate.treatment.saturation, 0.5);
    assert_eq!(gate.treatment.vignette, 0.6);

    let plain = stage.backgrounds.style("plain");
    assert_eq!(plain, stage::BackgroundStyle::default());
    assert_eq!(plain.fit, stage::Fit::Stretch);
    assert_eq!(plain.image, None);
    assert_eq!(plain.treatment, stage::Treatment::default());
    assert_eq!(
        stage.backgrounds.style("missing"),
        stage::BackgroundStyle::default(),
        "an unlisted background keeps today's stretch and neutral treatment"
    );
}

/// A field the entry format does not accept, a fit outside the three, and a
/// treatment value out of range are `stage.parse`.
#[test]
fn an_invalid_background_entry_is_stage_parse() {
    for (backgrounds, path) in [
        (r#""gate": (flpi: "cover"),"#, ""),
        (r#""gate": (fit: "fill"),"#, ""),
        (r#""gate": (vignette: 1.5),"#, "backgrounds.gate.vignette"),
        (r#""gate": (vignette: -0.1),"#, "backgrounds.gate.vignette"),
        (
            r#""gate": (brightness: NaN),"#,
            "backgrounds.gate.brightness",
        ),
        (
            r#""gate": (tint: (r: 1.5, g: 0.0, b: 0.0, a: 1.0)),"#,
            "backgrounds.gate.tint.r",
        ),
    ] {
        let text = stage_with_backgrounds(backgrounds);
        let outcome = stage_with_bytes(&[("stage.ron", text.into_bytes())]);
        let got = reported(&outcome);
        assert_eq!(
            got.len(),
            1,
            "{backgrounds}: expected one finding: {}",
            messages(&outcome)
        );
        assert_eq!(got[0].0, "stage/stage.ron", "{backgrounds}");
        assert_eq!(got[0].1, path, "{backgrounds}");
        assert_eq!(got[0].2, "stage.parse", "{backgrounds}");
    }
}

/// Spec §6: an optional `focus` gives the brightness and saturation the
/// sprites that are not speaking draw with; a plugin without one has no focus.
#[test]
fn a_focus_entry_loads_its_brightness_and_saturation() {
    let without = stage_file(&reference_positions(), AUTO);
    let outcome = stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", without.as_str())],
    ));
    assert_eq!(reported(&outcome), [], "{}", messages(&outcome));
    assert_eq!(outcome.stage().expect("the plugin loads").focus, None);

    let text = stage_with_focus("(brightness: 0.6, saturation: 0.4)");
    let outcome = stage::load_from(&stage::MemorySource::from_text(
        &stage::FOLDER,
        &[("stage.ron", text.as_str())],
    ));
    assert_eq!(reported(&outcome), [], "{}", messages(&outcome));
    assert_eq!(
        outcome.stage().expect("the plugin loads").focus,
        Some(stage::Focus {
            brightness: 0.6,
            saturation: 0.4,
        })
    );
}

/// A `focus` whose values are not finite numbers, misses a field or names an
/// unknown one is `stage.parse`.
#[test]
fn an_invalid_focus_entry_is_stage_parse() {
    for (focus, path) in [
        ("(brightness: NaN, saturation: 0.5)", "focus.brightness"),
        ("(brightness: 0.5, saturation: NaN)", "focus.saturation"),
        ("(brightness: 0.5)", ""),
        ("(brightness: 0.5, saturation: 0.5, contrast: 1.0)", ""),
        ("5.0", ""),
    ] {
        let text = stage_with_focus(focus);
        let outcome = stage::load_from(&stage::MemorySource::from_text(
            &stage::FOLDER,
            &[("stage.ron", text.as_str())],
        ));
        let got = reported(&outcome);
        assert_eq!(
            got.len(),
            1,
            "{focus}: expected one finding: {}",
            messages(&outcome)
        );
        assert_eq!(got[0].0, "stage/stage.ron", "{focus}");
        assert_eq!(got[0].1, path, "{focus}");
        assert_eq!(got[0].2, "stage.parse", "{focus}");
    }
}

/// A background `image` is confined to `stage/` (`stage.path.escape`), must be
/// a file the folder holds (`stage.file.read`), and must be a PNG
/// (`stage.image.format`).
#[test]
fn a_background_image_obeys_the_stage_path_file_and_png_rules() {
    let escaped = stage_with_bytes(&[(
        "stage.ron",
        stage_with_backgrounds(r#""gate": (image: "../outside.png"),"#).into_bytes(),
    )]);
    assert_eq!(
        reported(&escaped),
        [(
            "stage/stage.ron",
            "backgrounds.gate.image".to_string(),
            "stage.path.escape"
        )],
        "{}",
        messages(&escaped)
    );

    let missing = stage_with_bytes(&[(
        "stage.ron",
        stage_with_backgrounds(r#""gate": (image: "missing.png"),"#).into_bytes(),
    )]);
    assert_eq!(
        reported(&missing),
        [(
            "stage/stage.ron",
            "backgrounds.gate.image".to_string(),
            "stage.file.read"
        )],
        "{}",
        messages(&missing)
    );

    let jpeg = stage_with_backgrounds(r#""gate": (image: "art.jpg"),"#);
    let outcome = stage_with_bytes(&[
        ("stage.ron", jpeg.into_bytes()),
        ("art.jpg", b"\xFF\xD8\xFF\xE0 not a png".to_vec()),
    ]);
    assert_eq!(
        reported(&outcome),
        [("stage/art.jpg", String::new(), "stage.image.format")],
        "{}",
        messages(&outcome)
    );

    let manifest_as_image = stage_with_backgrounds(r#""gate": (image: "stage.ron"),"#);
    assert_eq!(
        reported(&stage_with_bytes(&[(
            "stage.ron",
            manifest_as_image.into_bytes()
        )])),
        [(
            "stage/stage.ron",
            "backgrounds.gate.image".to_string(),
            "stage.image.format"
        )]
    );
}

/// The `backgrounds` map is capped at 128 entries; the 129th is `stage.cap`.
#[test]
fn the_background_entries_cap_passes_at_the_limit_and_fails_one_over() {
    let entries = |count: usize| -> String {
        (0..count)
            .map(|index| format!("\"bg_{index}\": (fit: \"stretch\"),"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let at_cap = stage_with_bytes(&[(
        "stage.ron",
        stage_with_backgrounds(&entries(stage::MAX_BACKGROUND_ENTRIES)).into_bytes(),
    )]);
    assert_eq!(reported(&at_cap), [], "{}", messages(&at_cap));

    let over = stage_with_bytes(&[(
        "stage.ron",
        stage_with_backgrounds(&entries(stage::MAX_BACKGROUND_ENTRIES + 1)).into_bytes(),
    )]);
    assert_eq!(
        reported(&over),
        [("stage/stage.ron", String::new(), "stage.cap")],
        "{}",
        messages(&over)
    );
}

/// The pack facts rule: a `backgrounds` key no script's `bg` uses is
/// `stage.background.unknown`, a warning; a key that one uses is silent.
#[test]
fn a_background_key_no_script_uses_warns_and_keeps_the_plugin_loaded() {
    let backgrounds = r#"
        "gate": (fit: "cover"),
        "unused": (vignette: 0.5),
    "#;
    let dir = pack(&[
        (
            "stage/stage.ron",
            stage_with_backgrounds(backgrounds).as_bytes(),
        ),
        ("stage/gate_blur.png", &png_header(2)),
    ]);
    fs::write(
        dir.path().join("scenes/main.unmei"),
        "bg gate\nNarrator: A clean line.\n",
    )
    .expect("the scene");
    let loaded = unmei_engine::load_pack(dir.path()).expect("the pack loads");
    let stage = loaded.stage.stage().expect("the stage plugin loads");
    assert_eq!(
        stage.backgrounds.style("gate").fit,
        stage::Fit::Cover,
        "the warning does not drop the plugin"
    );
    let findings = unmei_engine::stage::background_findings(stage, &loaded.pack);
    assert_eq!(
        findings
            .iter()
            .map(|finding| (
                finding.file.as_str(),
                finding.path.to_string(),
                finding.rule.as_str(),
                finding.severity
            ))
            .collect::<Vec<_>>(),
        [(
            "stage/stage.ron",
            "backgrounds.unused".to_string(),
            "stage.background.unknown",
            unmei_engine::Severity::Warning
        )]
    );
}

/// Spec §6: a `looks` entry is a named stage-wide treatment, with the same
/// fields and ranges as a background's, and the reference stage has none.
#[test]
fn looks_entries_load_a_named_stage_treatment() {
    let text = stage_with_sections(
        r#"    looks: {
        "sepia": (
            tint: (r: 1.0, g: 0.9, b: 0.7, a: 1.0),
            brightness: 0.9,
            saturation: 0.3,
            vignette: 0.4,
        ),
        "plain": (),
    },
"#,
    );
    let outcome = stage_with_bytes(&[("stage.ron", text.into_bytes())]);
    assert_eq!(reported(&outcome), [], "{}", messages(&outcome));
    let stage = outcome.stage().expect("the plugin loads");
    assert_eq!(stage.looks.len(), 2);
    let sepia = stage.looks.get("sepia").copied().expect("sepia is defined");
    assert_eq!((sepia.tint.r, sepia.tint.g, sepia.tint.b), (1.0, 0.9, 0.7));
    assert_eq!((sepia.brightness, sepia.saturation), (0.9, 0.3));
    assert_eq!(sepia.vignette, 0.4);
    assert_eq!(stage.looks.active(Some("sepia")), sepia);
    assert_eq!(stage.looks.active(Some("dusk")), stage::Treatment::NEUTRAL);
    assert_eq!(stage.looks.active(None), stage::Treatment::NEUTRAL);
    assert_eq!(stage::Stage::reference().looks.len(), 0);
}

#[test]
fn an_invalid_look_and_the_looks_cap_are_reported() {
    for (looks, path, rule) in [
        (
            r#"{ "sepia": (vignette: 1.5) }"#,
            "looks.sepia.vignette",
            "stage.parse",
        ),
        (
            r#"{ "sepia": (tint: (r: 1.0, g: 1.0, b: 1.0, a: 2.0)) }"#,
            "looks.sepia.tint.a",
            "stage.parse",
        ),
        (r#"{ "sepia": (glow: 1.0) }"#, "looks.sepia", "stage.parse"),
    ] {
        let text = stage_with_sections(&format!("    looks: {looks},\n"));
        let outcome = stage_with_bytes(&[("stage.ron", text.into_bytes())]);
        let got = reported(&outcome);
        assert_eq!(got.len(), 1, "{looks}: {}", messages(&outcome));
        assert_eq!(got[0].0, "stage/stage.ron", "{looks}");
        assert_eq!(got[0].1, path, "{looks}");
        assert_eq!(got[0].2, rule, "{looks}");
    }

    let entries: Vec<String> = (0..=64)
        .map(|index| format!("\"look{index}\": ()"))
        .collect();
    let text = stage_with_sections(&format!("    looks: {{ {} }},\n", entries.join(", ")));
    let outcome = stage_with_bytes(&[("stage.ron", text.into_bytes())]);
    let got = reported(&outcome);
    assert_eq!(got.len(), 1, "{}", messages(&outcome));
    assert_eq!(got[0].1, "looks");
    assert_eq!(got[0].2, "stage.cap");
}

/// Spec §5, §6: a look combines with a background's own treatment by
/// multiplying tint, brightness and saturation, and screening the vignettes so
/// the result stays within 0..1.
#[test]
fn a_look_combines_with_a_treatment_by_multiplying_and_screening() {
    let background = stage::Treatment {
        tint: stage::Color {
            r: 1.0,
            g: 0.5,
            b: 0.5,
            a: 0.8,
        },
        brightness: 0.5,
        saturation: 0.5,
        vignette: 0.5,
    };
    let look = stage::Treatment {
        tint: stage::Color {
            r: 0.5,
            g: 1.0,
            b: 0.5,
            a: 1.0,
        },
        brightness: 0.75,
        saturation: 0.5,
        vignette: 0.5,
    };
    let combined = background.combine(look);
    assert_eq!(
        combined.tint,
        stage::Color {
            r: 0.5,
            g: 0.5,
            b: 0.25,
            a: 0.8,
        }
    );
    assert_eq!(combined.brightness, 0.375);
    assert_eq!(combined.saturation, 0.25);
    assert!((combined.vignette - 0.75).abs() < 1e-6, "{combined:?}");
    assert_eq!(
        background.combine(stage::Treatment::NEUTRAL),
        background,
        "the neutral treatment leaves a treatment unchanged"
    );
    assert_eq!(
        stage::Treatment::NEUTRAL.combine(background),
        background,
        "combining is commutative"
    );
}

/// Spec §9, §11: an `ambients` entry names a PNG inside `stage/` and a loop;
/// the background's `ambient` list must name entries the map defines.
#[test]
fn ambients_entries_load_their_image_and_loop_and_backgrounds_list_them() {
    let text = stage_with_sections(
        r#"    ambients: {
        "rain": (
            image: "rain.png",
            period_ms: 800,
            easing: "ease-in-out",
            keyframes: [(opacity: 0.4), (opacity: 1.0)],
        ),
    },
    backgrounds: {
        "gate": (fit: "cover", ambient: ["rain"]),
    },
"#,
    );
    let outcome = stage_with_bytes(&[
        ("stage.ron", text.into_bytes()),
        ("rain.png", png_header(2)),
    ]);
    assert_eq!(reported(&outcome), [], "{}", messages(&outcome));
    let stage = outcome.stage().expect("the plugin loads");
    let rain = stage.ambients.get("rain").expect("rain is defined");
    assert_eq!(rain.image, "rain.png");
    assert_eq!(rain.motion.period_ms, 800);
    assert_eq!(
        rain.motion.easing,
        unmei_engine::motion::Easing::EaseInOut
    );
    assert_eq!(rain.motion.keyframes.len(), 2);
    assert_eq!(stage.backgrounds.style("gate").ambient, ["rain"]);
    assert_eq!(
        stage::Stage::reference().ambients.len(),
        0,
        "the reference stage has no ambients"
    );
}

#[test]
fn an_ambient_image_and_a_backgrounds_ambient_name_are_checked() {
    let text = stage_with_sections(
        r#"    ambients: {
        "rain": (image: "missing.png", period_ms: 800, easing: "linear", keyframes: [()]),
    },
"#,
    );
    let outcome = stage_with_bytes(&[("stage.ron", text.into_bytes())]);
    let got = reported(&outcome);
    assert_eq!(got.len(), 1, "{}", messages(&outcome));
    assert_eq!(got[0].1, "ambients.rain.image");
    assert_eq!(got[0].2, "stage.file.read");

    let text = stage_with_sections(
        r#"    ambients: {
        "rain": (image: "../rain.png", period_ms: 800, easing: "linear", keyframes: [()]),
    },
"#,
    );
    let outcome = stage_with_bytes(&[("stage.ron", text.into_bytes())]);
    let got = reported(&outcome);
    assert_eq!(got.len(), 1, "{}", messages(&outcome));
    assert_eq!(got[0].1, "ambients.rain.image");
    assert_eq!(got[0].2, "stage.path.escape");

    let text = stage_with_sections(
        r#"    ambients: {
        "rain": (image: "rain.png", period_ms: 800, easing: "linear", keyframes: [()]),
    },
    backgrounds: {
        "gate": (ambient: ["snow"]),
    },
"#,
    );
    let outcome = stage_with_bytes(&[
        ("stage.ron", text.into_bytes()),
        ("rain.png", png_header(2)),
    ]);
    let got = reported(&outcome);
    assert_eq!(got.len(), 1, "{}", messages(&outcome));
    assert_eq!(got[0].1, "backgrounds.gate.ambient");
    assert_eq!(got[0].2, "stage.parse");
}

/// Spec §9, §11, rule 20: a loop's period floor, keyframe cap and flash cap
/// are judged for both an ambient's loop and an NPC's idle loop.
#[test]
fn an_ambient_or_idle_loop_obeys_the_period_keyframe_and_flash_rules() {
    let text = stage_with_sections(
        r#"    ambients: {
        "short": (image: "rain.png", period_ms: 200, easing: "linear", keyframes: [(opacity: 0.5), ()]),
    },
"#,
    );
    let outcome = stage_with_bytes(&[
        ("stage.ron", text.into_bytes()),
        ("rain.png", png_header(2)),
    ]);
    let got = reported(&outcome);
    assert_eq!(got.len(), 1, "{}", messages(&outcome));
    assert_eq!(got[0].1, "ambients.short.period_ms");
    assert_eq!(got[0].2, "stage.parse");

    let text = stage_with_sections(
        r#"    ambients: {
        "strobe": (
            image: "rain.png",
            period_ms: 1000,
            easing: "linear",
            keyframes: [(opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0)],
        ),
    },
"#,
    );
    let outcome = stage_with_bytes(&[
        ("stage.ron", text.into_bytes()),
        ("rain.png", png_header(2)),
    ]);
    let got = reported(&outcome);
    assert_eq!(got.len(), 1, "{}", messages(&outcome));
    assert_eq!(got[0].1, "ambients.strobe");
    assert_eq!(got[0].2, "stage.motion.flash");

    let text = stage_with_sections(
        r#"    npcs: {
        "ace": (
            offset: (x: 0.0, y: 0.0),
            idle: (
                period_ms: 1000,
                easing: "linear",
                keyframes: [(opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0), (opacity: 0.0), (opacity: 1.0)],
            ),
        ),
    },
"#,
    );
    let outcome = stage_with_bytes(&[("stage.ron", text.into_bytes())]);
    let got = reported(&outcome);
    assert_eq!(got.len(), 1, "{}", messages(&outcome));
    assert_eq!(got[0].1, "npcs.ace.idle");
    assert_eq!(got[0].2, "stage.motion.flash");
}

/// Spec §9: an NPC's `idle` entry is an inline loop on the NPC entry, and the
/// stage exposes it by NPC id; an NPC with no entry has no idle loop.
#[test]
fn an_npcs_idle_entry_loads_a_loop_on_that_npc() {
    let npcs = r#"{
        "ace": (
            idle: (
                period_ms: 1200,
                easing: "ease-in-out",
                keyframes: [(y: 4.0), (), (y: 4.0)],
            ),
        ),
        "mira": (offset: (x: 10.0, y: 0.0)),
    }"#;
    let outcome = stage_with_npcs(&reference_positions(), npcs);
    assert_eq!(reported(&outcome), [], "{}", messages(&outcome));
    let stage = outcome.stage().expect("the plugin loads");
    let idle = stage.idle("ace").expect("ace has an idle loop");
    assert_eq!(idle.period_ms, 1200);
    assert_eq!(idle.keyframes.len(), 3);
    assert!(stage.idle("mira").is_none());
    assert!(stage.idle("zed").is_none());
    assert_eq!(stage.npc("ace").offset, stage::Offset { x: 0.0, y: 0.0 });
}
