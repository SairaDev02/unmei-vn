//! The preview gate: the built binary draws the demo pack on the software
//! rasterizer (check and preview spec §11, §13 rules 21-27).
//!
//! Every rendered take costs seconds, so the cases below assert what a frame is —
//! its name, its folder and its 1280×720 size — and read pixels only where the
//! rule is about them (rule 18's fallback, compared pixel for pixel).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_unmei-play"))
}

fn demo_pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/demo-pack")
        .canonicalize()
        .expect("the demo pack exists")
}

fn showcase_pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/language-pack-showcase")
        .canonicalize()
        .expect("the showcase pack exists")
}

/// A fixture pack that breaks one family of rules, shared with the check gate.
fn fixture_pack(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/check")
        .join(name)
        .canonicalize()
        .unwrap_or_else(|error| panic!("fixture pack `{name}` exists: {error}"))
}

/// A fixture pack for the slate's unreachable states.
fn slate_pack(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/preview")
        .join(name)
        .canonicalize()
        .unwrap_or_else(|error| panic!("fixture pack `{name}` exists: {error}"))
}

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .env_remove("NANOGPT_API_KEY")
        .output()
        .expect("the binary runs")
}

/// Run with extra environment, so a test can take the fallback adapter away
/// with no product hook.
fn run_env(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut command = Command::new(binary());
    command.args(args).env_remove("NANOGPT_API_KEY");
    for (key, value) in envs {
        command.env(key, value);
    }
    command.output().expect("the binary runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Every `.png` in a folder, by name, sorted.
fn written(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "png"))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The frame's size, read back from the PNG header.
fn size(path: &Path) -> (u32, u32) {
    let image =
        image::open(path).unwrap_or_else(|error| panic!("{} decodes: {error}", path.display()));
    (image.width(), image.height())
}

// Spec §13 rule 1, preview part: one mode per invocation, its own flags, and a
// folder that is never inside the pack

#[test]
fn preview_usage_errors_exit_two_before_startup() {
    let pack = demo_pack();
    let pack = pack.to_str().expect("a pack path");
    let inside = demo_pack().join("frames");
    let inside = inside.to_str().expect("a folder path");
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let out = out.to_str().expect("a folder path");
    for args in [
        // Two modes together.
        vec![pack, "--check", "--preview", out, "--at", "reunion:7"],
        vec![pack, "--preview", out, "--at", "reunion:7", "--check"],
        vec![pack, "--preview", out, "--take"],
        vec![pack, "--take", "--preview", out],
        // `--dev` with the mode.
        vec![pack, "--dev", "--preview", out, "--at", "reunion:7"],
        // A preview-only flag with no preview.
        vec![pack, "--scene", "reunion"],
        vec![pack, "--at", "reunion:7"],
        vec![pack, "--state", "high.ron"],
        vec![pack, "--pick", "2"],
        // The selectors exclude each other.
        vec![
            pack,
            "--preview",
            out,
            "--scene",
            "reunion",
            "--at",
            "reunion:7",
        ],
        // The output folder may not lie inside the pack.
        vec![pack, "--preview", inside, "--at", "reunion:7"],
    ] {
        let output = run(&args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            stderr(&output)
        );
    }
    assert!(
        !demo_pack().join("frames").exists(),
        "a refused folder is never created"
    );
}

/// With no selector the preview writes §12's fixture states without any help,
/// one 1280×720 PNG per state it reaches, and a folder it is given is created
/// when missing — spec §15 rule 24. A state a pack cannot reach is a warning that
/// leaves the exit code at 0. The demo pack declares no scene order, so the
/// Timeline has no card, and it carries no legacy save, so its Save page offers
/// no import.
#[test]
fn the_preview_alone_writes_the_demo_packs_fixture_states() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let output = run(&[
        demo_pack().to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    let states: Vec<&str> = SLATE_STATES
        .iter()
        .copied()
        .filter(|name| !UNREACHABLE.contains(name))
        .collect();
    assert_eq!(written(&out), expected(&states));
    for name in states {
        assert_eq!(size(&out.join(name)), (1280, 720), "{name}");
    }
    let text = stdout(&output);
    assert!(text.contains("preview: 0 errors, 2 warnings"), "{text}");
    for state in ["confirm-timeline-jump", "legacy-picker"] {
        assert!(
            text.contains(&format!("preview: {state}: ")),
            "the warning names the state:\n{text}"
        );
    }
    assert_eq!(
        text.matches("[preview.state.unreachable]").count(),
        2,
        "{text}"
    );
}

/// A pack that reaches only some of the states writes the rest, reports the
/// others as warnings naming them, and still exits 0 (spec §12, §13 rule 24).
#[test]
fn a_pack_with_only_unreachable_states_exits_zero() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let output = run(&[
        slate_pack("sparse").to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    const SPARSE_STATES: [&str; 19] = [
        "title-fresh.png",
        "title-continue.png",
        "title-settings.png",
        "narration.png",
        "scene-end.png",
        "contents-save.png",
        "contents-load.png",
        "contents-timeline.png",
        "contents-gallery.png",
        "contents-settings.png",
        "confirm-overwrite.png",
        "confirm-load.png",
        "confirm-reset-audio.png",
        "confirm-reset-play.png",
        "confirm-new-game.png",
        "confirm-quit.png",
        "confirm-exit-to-title.png",
        "confirm-clear-key.png",
        "confirm-timeline-jump.png",
    ];
    assert_eq!(written(&out), expected(&SPARSE_STATES));
    let text = stdout(&output);
    assert!(text.contains("preview: 0 errors, 5 warnings"), "{text}");
    for state in ["say", "choice", "decision", "still", "legacy-picker"] {
        assert!(
            text.contains(&format!("preview: {state}: ")),
            "the warning names `{state}`:\n{text}"
        );
        assert!(!out.join(format!("{state}.png")).exists(), "{state}");
    }
    assert_eq!(
        text.matches("[preview.state.unreachable]").count(),
        5,
        "{text}"
    );
}

/// The slate's states in §12's order, as the file names they write.
const SLATE_STATES: [&str; 24] = [
    "title-fresh.png",
    "title-continue.png",
    "title-settings.png",
    "say.png",
    "narration.png",
    "choice.png",
    "decision.png",
    "scene-end.png",
    "contents-save.png",
    "contents-load.png",
    "contents-timeline.png",
    "contents-gallery.png",
    "contents-settings.png",
    "still.png",
    "legacy-picker.png",
    "confirm-overwrite.png",
    "confirm-load.png",
    "confirm-reset-audio.png",
    "confirm-reset-play.png",
    "confirm-new-game.png",
    "confirm-quit.png",
    "confirm-exit-to-title.png",
    "confirm-clear-key.png",
    "confirm-timeline-jump.png",
];

/// The states the pack's own plugin draws, so rule 18 expects them to differ.
const PLAY_STATES: [&str; 5] = [
    "say.png",
    "narration.png",
    "choice.png",
    "decision.png",
    "scene-end.png",
];

/// The frames whose words carry a value that changes between two runs, so they
/// cannot compare two looks: `confirm-overwrite` and `confirm-load` draw a slot's
/// saved-at stamp, and `confirm-clear-key` names the take's own credential path.
const VOLATILE: [&str; 3] = [
    "confirm-overwrite.png",
    "confirm-load.png",
    "confirm-clear-key.png",
];

/// The two states the demo pack cannot reach: the Timeline confirm needs a
/// declared scene order and the demo pack has none, and the legacy picker needs
/// a one-time legacy save beside the pack.
const UNREACHABLE: [&str; 2] = ["confirm-timeline-jump.png", "legacy-picker.png"];

/// A one-time legacy save in the shape a slice-0 player wrote it: the engine's
/// own `SaveFile`, in the entry scene, with nothing parked.
const LEGACY_SAVE: &str = "(
    version: 1,
    state: {},
    scene_id: \"first_meeting\",
    pc: 0,
    wait: None,
    staging: (background: None, sprites: {}, bgm: None),
)";

/// A fixture folder under `tests/preview`, for a plugin a test lends a pack.
fn preview_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/preview")
        .join(name)
}

/// Copy a pack tree, so a test can give the same pack two different `ui/`
/// folders.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("a folder");
    for entry in std::fs::read_dir(from).expect("a readable folder") {
        let entry = entry.expect("an entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("a file type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("a copied file");
        }
    }
}

/// The demo pack in a fresh folder, so a test can write beside it or lend it a
/// `ui/`.
fn copied_demo() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let pack = dir.path().join("demo-pack");
    copy_dir(&demo_pack(), &pack);
    (dir, pack)
}

/// A pack that carries a one-time legacy save beside it reaches the import
/// dialog, so `legacy-picker` is a frame and not a warning (spec §12).
#[test]
fn a_legacy_save_beside_the_pack_previews_the_import_picker() {
    let (dir, pack) = copied_demo();
    std::fs::write(dir.path().join("demo-pack.save.ron"), LEGACY_SAVE).expect("the legacy save");
    let out = dir.path().join("out");
    let output = run(&[
        pack.to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    let picker = out.join("legacy-picker.png");
    assert_eq!(size(&picker), (1280, 720), "the import dialog's frame");
    let text = stdout(&output);
    assert!(
        !text.contains("preview: legacy-picker: "),
        "the state is reached, so it is not a warning:\n{text}"
    );
    assert!(text.contains("preview: 0 errors, 1 warnings"), "{text}");
}

/// A plugin that restyles only `play` draws its own play frames and the
/// reference plugin's every other surface (spec §15 rule 18).
///
/// The comparison is pixel for pixel, past only [`NOISE_PIXELS`] of rasterizer
/// noise, so a fallback that quietly drifts fails it.
/// It covers every state the slate lists, so one added later is compared without
/// editing a list here. The fixture is the reference plugin's files with one
/// surface and two colours moved, so a reference edit that never reached the
/// fixture fails here instead of leaving a stale snapshot that still passes; a
/// legacy save beside each pack brings the import dialog — the one surface this
/// slate added — into both runs. Three confirms are left out because their words
/// carry a value that changes between two runs: `confirm-overwrite` and
/// `confirm-load` draw the slot's saved-at stamp, and `confirm-clear-key` names
/// the take's own credential path, so they cannot compare a plugin's look.
#[test]
fn a_plugin_that_restyles_only_play_keeps_the_reference_elsewhere() {
    let (restyled_dir, restyled_pack) = copied_demo();
    copy_dir(&preview_fixture("play-only/ui"), &restyled_pack.join("ui"));
    let (plain_dir, plain_pack) = copied_demo();
    std::fs::write(restyled_dir.path().join("demo-pack.save.ron"), LEGACY_SAVE)
        .expect("the legacy save");
    std::fs::write(plain_dir.path().join("demo-pack.save.ron"), LEGACY_SAVE)
        .expect("the legacy save");

    let preview = |dir: &tempfile::TempDir, pack: &Path| -> PathBuf {
        let out = dir.path().join("out");
        let output = run(&[
            pack.to_str().expect("a pack path"),
            "--preview",
            out.to_str().expect("a folder path"),
        ]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "stdout:\n{}\nstderr:\n{}",
            stdout(&output),
            stderr(&output)
        );
        out
    };
    let restyled = preview(&restyled_dir, &restyled_pack);
    let plain = preview(&plain_dir, &plain_pack);
    let frame = |out: &Path, name: &str| {
        std::fs::read(out.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
    };

    for name in [
        "say.png",
        "narration.png",
        "choice.png",
        "decision.png",
        "scene-end.png",
    ] {
        assert_ne!(
            frame(&restyled, name),
            frame(&plain, name),
            "the pack's own `{name}`"
        );
    }
    let compared: Vec<&str> = SLATE_STATES
        .iter()
        .copied()
        .filter(|name| {
            !PLAY_STATES.contains(name) && !VOLATILE.contains(name) && !UNREACHABLE.contains(name)
        })
        .collect();
    assert!(compared.len() > 10, "the comparison covers the slate");
    for name in &compared {
        assert!(
            plain.join(name).exists(),
            "`{name}` is a state both runs reach"
        );
    }
    assert_same_frames(
        "a_plugin_that_restyles_only_play_keeps_the_reference_elsewhere",
        &restyled,
        &plain,
        &compared,
    );
    let ui = |path: &str| {
        std::fs::read(preview_fixture("play-only/ui").join(path))
            .unwrap_or_else(|error| panic!("{path}: {error}"))
    };
    let reference = |path: &str| {
        std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("reference-plugin")
                .join(path),
        )
        .unwrap_or_else(|error| panic!("{path}: {error}"))
    };
    assert_eq!(ui("surfaces/play.ron"), reference("surfaces/play.ron"));
    assert_ne!(ui("tokens.ron"), reference("tokens.ron"));
}

/// §10, rule 24: a plugin that fails a rule is a failed plugin. The preview
/// exits 1 naming the rule, writes its frames anyway, and draws the reference
/// look the player would draw — never the pack's broken tree.
#[test]
fn a_pack_whose_plugin_fails_a_rule_previews_in_the_reference_look() {
    let (failed_dir, failed_pack) = copied_demo();
    copy_dir(&preview_fixture("failed-look/ui"), &failed_pack.join("ui"));
    let (plain_dir, plain_pack) = copied_demo();

    let preview = |dir: &tempfile::TempDir, pack: &Path| -> (PathBuf, String, i32) {
        let out = dir.path().join("out");
        let output = run(&[
            pack.to_str().expect("a pack path"),
            "--preview",
            out.to_str().expect("a folder path"),
        ]);
        (
            out,
            format!(
                "{}
{}",
                stdout(&output),
                stderr(&output)
            ),
            output.status.code().expect("the preview exits"),
        )
    };
    let (failed, report, code) = preview(&failed_dir, &failed_pack);
    assert_eq!(
        code, 1,
        "a failed plugin fails the preview:
{report}"
    );
    assert!(
        report.contains("[ui.layout.outside]"),
        "the report names the rule:
{report}"
    );
    let (plain, plain_report, plain_code) = preview(&plain_dir, &plain_pack);
    assert_eq!(
        plain_code, 0,
        "the same pack without a `ui/`:
{plain_report}"
    );

    let states: Vec<&str> = SLATE_STATES
        .iter()
        .copied()
        .filter(|name| !VOLATILE.contains(name) && !UNREACHABLE.contains(name))
        .collect();
    assert!(states.len() > 15, "the comparison covers the slate");
    for name in &states {
        assert!(
            plain.join(name).exists(),
            "`{name}` is a state the plain pack reaches"
        );
    }
    assert_same_frames(
        "a_pack_whose_plugin_fails_a_rule_previews_in_the_reference_look",
        &failed,
        &plain,
        &states,
    );
    assert_eq!(
        written(&failed),
        written(&plain),
        "the same frames the plain pack writes"
    );
}

/// A frame comparison that fails keeps its evidence: it names how many pixels
/// differ and where, and leaves both frames and a diff image where CI uploads
/// them, so an intermittent mismatch can be read rather than guessed (#273).
#[test]
fn a_frame_mismatch_keeps_both_frames_and_names_the_differing_pixels() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (left, right) = (dir.path().join("left"), dir.path().join("right"));
    for side in [&left, &right] {
        std::fs::create_dir_all(side).expect("a folder");
        image::RgbaImage::from_pixel(4, 3, image::Rgba([10, 20, 30, 255]))
            .save(side.join("same.png"))
            .expect("a frame");
    }
    let mut drifted = image::RgbaImage::from_pixel(4, 3, image::Rgba([10, 20, 30, 255]));
    image::RgbaImage::from_pixel(4, 3, image::Rgba([10, 20, 30, 255]))
        .save(left.join("drifted.png"))
        .expect("a frame");
    drifted.put_pixel(2, 1, image::Rgba([10, 27, 30, 255]));
    drifted.save(right.join("drifted.png")).expect("a frame");

    let test = "a_frame_mismatch_keeps_both_frames_and_names_the_differing_pixels";
    assert_same_frames(test, &left, &right, &["same.png"]);
    let failure = std::panic::catch_unwind(|| {
        assert_same_frames(test, &left, &right, &["same.png", "drifted.png"]);
    })
    .expect_err("a drifted frame fails the comparison");
    let message = failure
        .downcast_ref::<String>()
        .expect("a formatted panic message");

    assert!(
        message.contains("`drifted.png`: 1 of 12 pixels differ, first at (2, 1)"),
        "{message}"
    );
    assert!(message.contains("largest channel delta 7"), "{message}");
    assert!(!message.contains("`same.png`"), "{message}");
    let kept = mismatch_dir(test);
    for file in ["drifted.left.png", "drifted.right.png", "drifted.diff.png"] {
        assert!(
            kept.join(file).exists(),
            "`{file}` is kept in {}",
            kept.display()
        );
    }
    assert!(
        !kept.join("same.left.png").exists(),
        "an equal frame is not kept"
    );
    std::fs::remove_dir_all(&kept).expect("this test's own evidence stays out of CI's upload");
}

/// The software rasterizer can draw a glyph's antialiased edge one level apart
/// between two runs: #273's evidence was one pixel, green 189 against 188. A
/// comparison passes noise within [`NOISE_PIXELS`] and [`NOISE_DELTA`], and a
/// drift past either bound still fails it.
#[test]
fn rasterizer_noise_passes_and_a_drift_past_the_bound_fails() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (left, right) = (dir.path().join("left"), dir.path().join("right"));
    std::fs::create_dir_all(&left).expect("a folder");
    std::fs::create_dir_all(&right).expect("a folder");
    let base = image::RgbaImage::from_pixel(8, 4, image::Rgba([10, 20, 30, 255]));
    let frame = |name: &str, changed: usize, delta: u8| {
        base.save(left.join(name)).expect("a frame");
        let mut other = base.clone();
        for pixel in other.pixels_mut().take(changed) {
            pixel.0[1] += delta;
        }
        other.save(right.join(name)).expect("a frame");
    };
    frame("noise.png", NOISE_PIXELS, NOISE_DELTA);
    frame("too-deep.png", 1, NOISE_DELTA + 1);
    frame("too-wide.png", NOISE_PIXELS + 1, 1);

    let test = "rasterizer_noise_passes_and_a_drift_past_the_bound_fails";
    assert_same_frames(test, &left, &right, &["noise.png"]);
    for name in ["too-deep.png", "too-wide.png"] {
        let failure = std::panic::catch_unwind(|| {
            assert_same_frames(test, &left, &right, &[name]);
        });
        assert!(failure.is_err(), "`{name}` is past the bound and fails");
    }
    std::fs::remove_dir_all(mismatch_dir(test))
        .expect("this test's own evidence stays out of CI's upload");
}

/// The most pixels two reference-look frames may differ in and still compare
/// equal.
const NOISE_PIXELS: usize = 16;

/// The largest channel difference those pixels may have.
const NOISE_DELTA: u8 = 2;

/// Where a failed frame comparison leaves its evidence. The `check` workflow
/// uploads `target/tmp/frame-mismatch/` when its test step fails.
fn mismatch_dir(test: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("frame-mismatch")
        .join(test)
}

/// Compare each named frame in `left` and `right` pixel for pixel, passing
/// rasterizer noise within [`NOISE_PIXELS`] and [`NOISE_DELTA`]. Every frame
/// past that bound is kept under [`mismatch_dir`] with a diff image, and the
/// test fails once, listing each with how its pixels differ.
fn assert_same_frames(test: &str, left: &Path, right: &Path, names: &[&str]) {
    let kept = mismatch_dir(test);
    if kept.exists() {
        std::fs::remove_dir_all(&kept).expect("an earlier run's evidence is cleared");
    }
    let mut mismatches = Vec::new();
    for name in names {
        let read = |side: &Path| {
            std::fs::read(side.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
        };
        let (left_bytes, right_bytes) = (read(left), read(right));
        if left_bytes == right_bytes {
            continue;
        }
        let difference = pixel_difference(&left_bytes, &right_bytes);
        if difference
            .as_ref()
            .is_ok_and(|diff| diff.differing <= NOISE_PIXELS && diff.max_delta <= NOISE_DELTA)
        {
            continue;
        }
        std::fs::create_dir_all(&kept).expect("a folder for the evidence");
        let stem = name.trim_end_matches(".png");
        std::fs::write(kept.join(format!("{stem}.left.png")), &left_bytes).expect("kept");
        std::fs::write(kept.join(format!("{stem}.right.png")), &right_bytes).expect("kept");
        let description = match difference {
            Ok(diff) => {
                diff.marked
                    .save(kept.join(format!("{stem}.diff.png")))
                    .expect("the diff image");
                diff.describe()
            }
            Err(reason) => reason,
        };
        mismatches.push(format!("`{name}`: {description}"));
    }
    assert!(
        mismatches.is_empty(),
        "{} of {} frames differ; both sides of each are kept in {}\n{}",
        mismatches.len(),
        names.len(),
        kept.display(),
        mismatches.join("\n")
    );
}

/// How two same-sized frames differ, pixel by pixel.
struct PixelDifference {
    differing: usize,
    total: u32,
    first: Option<(u32, u32)>,
    bounds: (u32, u32, u32, u32),
    max_delta: u8,
    /// Differing pixels in red over a dimmed copy of the left frame.
    marked: image::RgbaImage,
}

impl PixelDifference {
    fn describe(&self) -> String {
        let (min_x, min_y, max_x, max_y) = self.bounds;
        match self.first {
            None => "the encodings differ but every pixel is equal".to_string(),
            Some((x, y)) => format!(
                "{} of {} pixels differ, first at ({x}, {y}), \
                 within x {min_x}..={max_x} y {min_y}..={max_y}, largest channel delta {}",
                self.differing, self.total, self.max_delta
            ),
        }
    }
}

/// Decode two encoded frames and measure how their pixels differ, or say why
/// they cannot be compared pixel for pixel.
fn pixel_difference(left: &[u8], right: &[u8]) -> Result<PixelDifference, String> {
    let decode = |bytes: &[u8]| image::load_from_memory(bytes).map(|image| image.to_rgba8());
    let (left, right) = match (decode(left), decode(right)) {
        (Ok(left), Ok(right)) => (left, right),
        (left, right) => {
            return Err(format!(
                "a frame does not decode (left: {:?}, right: {:?})",
                left.err(),
                right.err()
            ))
        }
    };
    if left.dimensions() != right.dimensions() {
        return Err(format!(
            "sizes differ: {:?} against {:?}",
            left.dimensions(),
            right.dimensions()
        ));
    }
    let mut marked = image::RgbaImage::new(left.width(), left.height());
    let (mut differing, mut first, mut max_delta) = (0usize, None, 0u8);
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, pixel) in left.enumerate_pixels() {
        let other = right.get_pixel(x, y);
        if pixel == other {
            let [r, g, b, _] = pixel.0;
            let grey = ((u16::from(r) + u16::from(g) + u16::from(b)) / 6) as u8;
            marked.put_pixel(x, y, image::Rgba([grey, grey, grey, 255]));
            continue;
        }
        marked.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
        differing += 1;
        first.get_or_insert((x, y));
        (min_x, min_y, max_x, max_y) = (min_x.min(x), min_y.min(y), max_x.max(x), max_y.max(y));
        for (a, b) in pixel.0.iter().zip(other.0) {
            max_delta = max_delta.max(a.abs_diff(b));
        }
    }
    Ok(PixelDifference {
        differing,
        total: left.width() * left.height(),
        first,
        bounds: (min_x, min_y, max_x, max_y),
        max_delta,
        marked,
    })
}

/// A list of names in the order [`written`] returns them.
fn expected(names: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
    names.sort();
    names
}

/// The `play-speaker-*.png` frames a pack's `speakers` entries add to the
/// slate, named by the preview's own rule (sounds and speaker style spec §10).
fn speaker_states(pack_root: &Path) -> Vec<String> {
    let outcome = unmei_engine::ui::load(pack_root);
    let Some(plugin) = outcome.plugin() else {
        return Vec::new();
    };
    let keys: Vec<String> = plugin.tokens.speakers.keys().cloned().collect();
    unmei_app::states::frame_stems(&keys)
        .into_iter()
        .map(|stem| format!("{stem}.png"))
        .collect()
}

/// The `stage-bg-<id>.png` frames a pack's stage plugin `backgrounds` entries
/// add to the slate (stage plugin spec §12 rule 23).
fn stage_background_states(pack_root: &Path) -> Vec<String> {
    let outcome = unmei_engine::stage::load(pack_root);
    let Some(stage) = outcome.stage() else {
        return Vec::new();
    };
    let ids: Vec<String> = stage.backgrounds.ids().cloned().collect();
    unmei_app::states::stage_frame_stems(&ids)
        .into_iter()
        .map(|stem| format!("{stem}.png"))
        .collect()
}

fn pixel(image: &image::RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let [r, g, b, _] = image.get_pixel(x, y).0;
    [r, g, b]
}

fn frame_image(path: &Path) -> image::RgbaImage {
    image::open(path)
        .unwrap_or_else(|error| panic!("{} decodes: {error}", path.display()))
        .to_rgba8()
}

// Rule 21: `--at` writes the one frame its line's park shows

/// `reunion:19` is the say-line the authored fallback lands on, so the frame
/// also proves the replay walked past the decide point at line 10.
#[test]
fn an_at_line_writes_one_1280_by_720_frame_named_for_the_line() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let output = run(&[
        demo_pack().to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
        "--at",
        "reunion:19",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    assert_eq!(written(&out), ["at-reunion-19.png"]);
    assert_eq!(size(&out.join("at-reunion-19.png")), (1280, 720));
}

#[test]
fn an_at_line_that_is_no_park_reports_the_reference_rule_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let output = run(&[
        demo_pack().to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
        "--at",
        "reunion:9",
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("keiko.case.reference"),
        "{}",
        stdout(&output)
    );
    assert!(written(&out).is_empty(), "no frame is written");
}

// Rule 22: `--scene` writes one frame per park, and stops at the scene's edge

/// `first_meeting` parks twice on say-lines, once on its choice and once on the
/// first option's say-line; the jump to `reunion` ends the walk.
#[test]
fn a_scene_writes_one_frame_at_every_park_it_meets() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let output = run(&[
        demo_pack().to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
        "--scene",
        "first_meeting",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    let names = [
        "scene-first_meeting-7.png",
        "scene-first_meeting-10.png",
        "scene-first_meeting-12.png",
        "scene-first_meeting-21.png",
    ];
    let mut expected: Vec<&str> = names.to_vec();
    expected.sort_unstable();
    assert_eq!(
        written(&out),
        expected,
        "one frame per park, no scene cross"
    );
    for name in names {
        assert_eq!(size(&out.join(name)), (1280, 720), "{name}");
    }
}

/// `reunion` parks on a say-line, on its decide point and on the say-line the
/// authored fallback lands, so a decision park is framed like any other.
#[test]
fn a_scene_frames_the_decide_park_and_the_fallback_it_lands_on() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let output = run(&[
        demo_pack().to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
        "--scene",
        "reunion",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    assert_eq!(
        written(&out),
        [
            "scene-reunion-10.png",
            "scene-reunion-19.png",
            "scene-reunion-7.png",
        ]
    );
}

// Rule 23: `--pick` and `--state` choose the branch the replay walks

/// `first_meeting:28` is the second option's say-line, so the frame proves the
/// pick reached that branch, and the default picks cannot reach it at all.
#[test]
fn a_pick_reaches_the_second_options_branch() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let pack = demo_pack();
    let pack = pack.to_str().expect("a pack path");
    let out_arg = out.to_str().expect("a folder path");

    let missed = run(&[pack, "--preview", out_arg, "--at", "first_meeting:28"]);
    assert_eq!(missed.status.code(), Some(1), "{}", stdout(&missed));
    assert!(
        stdout(&missed).contains("keiko.case.reference"),
        "{}",
        stdout(&missed)
    );
    assert!(written(&out).is_empty(), "no frame is written");

    let picked = run(&[
        pack,
        "--preview",
        out_arg,
        "--at",
        "first_meeting:28",
        "--pick",
        "2",
    ]);
    assert_eq!(
        picked.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&picked),
        stderr(&picked)
    );
    assert_eq!(written(&out), ["at-first_meeting-28.png"]);
}

/// `epilogue:10` is the say-line in the `affinity_level == "high"` arm, which
/// the pack's own initial state skips (spec §13 rule 23).
#[test]
fn a_state_file_reaches_the_if_arm_the_initial_state_skips() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let state = dir.path().join("high.ron");
    std::fs::write(&state, "(affinity_level: \"high\",)").expect("the state file");
    let pack = demo_pack();
    let args = [
        pack.to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
        "--at",
        "epilogue:10",
        "--state",
        state.to_str().expect("a state path"),
    ];

    let skipped = run(&args[..5]);
    assert_eq!(skipped.status.code(), Some(1), "{}", stdout(&skipped));
    assert!(
        stdout(&skipped).contains("keiko.case.reference"),
        "{}",
        stdout(&skipped)
    );
    assert!(written(&out).is_empty(), "no frame is written");

    let reached = run(&args);
    assert_eq!(
        reached.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&reached),
        stderr(&reached)
    );
    assert_eq!(written(&out), ["at-epilogue-10.png"]);
}

// Rule 1's `--format` half: the preview reports its finding in the check's
// JSON shape too

#[test]
fn a_preview_finding_has_the_checks_json_shape() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let output = run(&[
        demo_pack().to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
        "--at",
        "reunion:9",
        "--format",
        "json",
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    let document: serde_json::Value =
        serde_json::from_str(stdout(&output).trim()).expect("one JSON document");
    assert_eq!(document["errors"], 1, "{document}");
    assert_eq!(document["findings"][0]["rule"], "keiko.case.reference");
    assert_eq!(document["findings"][0]["severity"], "error");
    assert!(written(&out).is_empty(), "no frame is written");
}

// Rule 25: a pack that fails to load writes no frame

#[test]
fn a_pack_that_fails_to_load_reports_its_findings_and_writes_no_frame() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let pack = fixture_pack("unloaded");
    let output = run(&[
        pack.to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
        "--at",
        "main:1",
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    let text = stdout(&output);
    assert!(text.contains("pack.manifest"), "{text}");
    assert!(
        !text.contains("keiko.case.version"),
        "the preview runs no part of the check: {text}"
    );
    assert!(written(&out).is_empty(), "no frame is written");
}

// Rule 26: no fallback adapter fails the preview before any frame

#[test]
fn without_a_fallback_adapter_the_preview_fails_before_any_frame() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    // `metal` is not a backend this platform compiles, so the probe finds no
    // fallback adapter.
    let output = run_env(
        &[
            demo_pack().to_str().expect("a pack path"),
            "--preview",
            out.to_str().expect("a folder path"),
            "--at",
            "reunion:19",
        ],
        &[("WGPU_BACKEND", "metal")],
    );
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("keiko.render.unavailable"),
        "{}",
        stdout(&output)
    );
    assert!(written(&out).is_empty(), "no frame is written");
}

// Rule 27: a rerun overwrites its own files and leaves the rest alone

#[test]
fn a_rerun_overwrites_its_files_and_leaves_another_file_alone() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).expect("the folder");
    std::fs::write(out.join("keep.txt"), "not a frame").expect("the other file");
    let pack = demo_pack();
    let args = [
        pack.to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
        "--at",
        "reunion:7",
    ];

    let first = run(&args);
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    let frame = out.join("at-reunion-7.png");
    assert_eq!(size(&frame), (1280, 720));

    // A rerun replaces the frame it names, whatever is there now.
    std::fs::write(&frame, b"not a png any more").expect("the corrupted frame");
    let second = run(&args);
    assert_eq!(second.status.code(), Some(0), "{}", stderr(&second));
    assert_eq!(size(&frame), (1280, 720), "the frame is written again");
    assert_eq!(
        std::fs::read_to_string(out.join("keep.txt")).expect("the other file"),
        "not a frame",
        "every other file in the folder is left alone"
    );
    assert_eq!(written(&out), ["at-reunion-7.png"]);
}

/// Rule 23: `--preview` writes `stage-positions.png` for a pack with a
/// loaded stage plugin, and a pack without one writes no stage frame.
#[test]
fn a_stage_plugin_preview_writes_the_positions_frame() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let pack = slate_pack("stage-positions");
    let output = run(&[
        pack.to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    assert!(
        written(&out).contains(&"stage-positions.png".to_string()),
        "the stage frame is written: {:?}",
        written(&out)
    );
    assert_eq!(size(&out.join("stage-positions.png")), (1280, 720));
    assert!(
        !written(&out).contains(&"stage-bg-school_gate.png".to_string()),
        "background frames belong to the later look ticket"
    );
}

/// Rule 26 for slice 3's moods: each mood's `ui/` folder draws every reachable
/// state of §12, at the frame's size, with a legacy save beside the pack so the
/// import dialog is one of them. The Timeline confirm stays unreachable, as it is
/// for the pack without a scene order.
#[test]
fn each_mood_previews_every_reachable_state() {
    for mood in ["mood-gothic", "mood-cottagecore", "mood-aero"] {
        let (dir, pack) = copied_demo();
        copy_dir(&preview_fixture(&format!("{mood}/ui")), &pack.join("ui"));
        let mood_stage = preview_fixture(&format!("{mood}/stage"));
        if mood_stage.is_dir() {
            copy_dir(&mood_stage, &pack.join("stage"));
        }
        std::fs::write(dir.path().join("demo-pack.save.ron"), LEGACY_SAVE)
            .expect("the legacy save");
        let out = dir.path().join("out");
        let output = run(&[
            pack.to_str().expect("a pack path"),
            "--preview",
            out.to_str().expect("a folder path"),
        ]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{mood}: stdout:\n{}\nstderr:\n{}",
            stdout(&output),
            stderr(&output)
        );
        if mood == "mood-gothic" {
            let mut speakers = speaker_states(&preview_fixture(mood));
            speakers.sort();
            assert_eq!(
                speakers,
                ["play-speaker-ace.png", "play-speaker-narrator.png"],
                "the Gothic mood renders one frame per speaker entry"
            );
        }
        let mut states: Vec<String> = SLATE_STATES
            .iter()
            .copied()
            .filter(|name| *name != "confirm-timeline-jump.png")
            .map(str::to_string)
            .collect();
        states.extend(speaker_states(&preview_fixture(mood)));
        states.extend(stage_background_states(&pack));
        if unmei_engine::stage::load(&pack).stage().is_some() {
            states.push("stage-positions.png".to_string());
        }
        states.sort();
        assert_eq!(written(&out), states, "{mood}");
        if mood == "mood-gothic" {
            assert!(
                states.contains(&"stage-positions.png".to_string()),
                "the Gothic mood renders its positions frame"
            );
            assert!(
                states.contains(&"stage-bg-school-gate.png".to_string()),
                "the Gothic mood renders its background frame"
            );
        }
        for name in &states {
            assert_eq!(size(&out.join(name)), (1280, 720), "{mood}: {name}");
        }
        let text = stdout(&output);
        assert!(
            text.contains("preview: 0 errors, 1 warnings"),
            "{mood}: {text}"
        );
    }
}

/// Stage plugin spec §12 rule 23 and rule 9: a pack with a stage plugin writes
/// one `stage-bg-<id>.png` per `backgrounds` entry, at 1280×720, rendered
/// through the real play renderer. Each entry's fit, image override, tint,
/// brightness, saturation and vignette changes the background, while the
/// gallery still draws the pack's own image for the overridden id.
#[test]
fn a_stage_plugin_previews_one_frame_per_background_entry() {
    let pack_root = slate_pack("stage");
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let output = run(&[
        pack_root.to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    const UNREACHABLE_FOR_STAGE: [&str; 5] = [
        "say.png",
        "choice.png",
        "decision.png",
        "legacy-picker.png",
        "confirm-timeline-jump.png",
    ];
    let mut states: Vec<String> = SLATE_STATES
        .iter()
        .copied()
        .filter(|name| !UNREACHABLE_FOR_STAGE.contains(name))
        .map(str::to_string)
        .collect();
    states.extend(stage_background_states(&pack_root));
    states.push("stage-positions.png".to_string());
    states.sort();
    assert_eq!(
        written(&out),
        states,
        "the slate plus one stage-bg frame per entry and stage-positions"
    );
    assert_eq!(size(&out.join("stage-positions.png")), (1280, 720));

    let background = |name: &str| {
        let path = out.join(format!("stage-bg-{name}.png"));
        assert_eq!(size(&path), (1280, 720), "{name}");
        frame_image(&path)
    };

    let plain = background("plain");
    let top = pixel(&plain, 640, 100);
    assert!(
        top[2] > 160 && top[0] < 100 && top[1] < 120,
        "neutral stretch draws the pack's blue background: {top:?}"
    );

    let overridden = background("override");
    let top = pixel(&overridden, 640, 100);
    assert!(
        top[1] > 160 && top[0] < 80 && top[2] < 80,
        "the stage/ image draws instead of the pack's red asset: {top:?}"
    );

    let cover = background("cover");
    let edge = pixel(&cover, 20, 100);
    assert!(
        edge[1] > 160 && edge[0] < 80 && edge[2] < 80,
        "cover fills the stage edge with the tall green image: {edge:?}"
    );

    let contain = background("contain");
    let clear = pixel(&contain, 20, 100);
    let centre = pixel(&contain, 640, 100);
    assert!(
        clear.iter().all(|channel| *channel < 90),
        "contain letterboxes on the stage's clear colour: {clear:?}"
    );
    assert!(
        centre[1] > 150 && centre[2] > 150 && centre[0] < 80,
        "contain draws the square cyan image in the centre: {centre:?}"
    );

    let tinted = background("tint");
    let top = pixel(&tinted, 640, 100);
    assert!(
        top[0] > 180 && top[1] < 170 && top[2] < 170 && top[0] > top[1] + 30,
        "the red tint lowers green and blue: {top:?}"
    );

    let bright = background("bright");
    let top = pixel(&bright, 640, 100);
    assert!(
        top.iter().all(|channel| (95..=140).contains(channel)),
        "brightness 0.5 darkens the mid-grey asset from 160: {top:?}"
    );

    let grey = background("grey");
    let top = pixel(&grey, 640, 100);
    let spread = *top.iter().max().unwrap() - *top.iter().min().unwrap();
    assert!(
        spread <= 2,
        "saturation 0 draws the orange asset greyscale: {top:?}"
    );

    let vignette = background("vignette");
    let centre = pixel(&vignette, 640, 300);
    let corner = pixel(&vignette, 20, 20);
    let luma = |pixel: [u8; 3]| -> i32 { pixel.iter().map(|channel| i32::from(*channel)).sum() };
    assert!(
        luma(centre) > luma(corner) + 60,
        "the vignette darkens the corners: centre {centre:?}, corner {corner:?}"
    );

    let ambient = background("ambient");
    let top = pixel(&ambient, 640, 100);
    assert!(
        top[0] < 80 && top[1] > 160 && top[2] > 90,
        "the background's ambient overlay draws at its first keyframe over the plain background: {top:?}"
    );

    let gallery = frame_image(&out.join("contents-gallery.png"));
    let red_pixels = gallery
        .pixels()
        .filter(|pixel| pixel.0[0] > 150 && pixel.0[1] < 100 && pixel.0[2] < 100)
        .count();
    assert!(
        red_pixels > 200,
        "the gallery still draws the pack's red image for the overridden id: {red_pixels} red pixels"
    );
}

/// Rule 16: `--preview` writes one `play-speaker-<key>.png` per `speakers`
/// entry, naming it by the file-name rule: lowercased, every character outside
/// `a`–`z` and `0`–`9` replaced by `-`, and a repeated name suffixed `-2` in key
/// order (sounds and speaker style spec §10, §14 rule 16).
#[test]
fn a_preview_writes_one_frame_per_speaker_entry_with_its_file_name_rule() {
    let (dir, pack) = copied_demo();
    copy_dir(&preview_fixture("speaker-style/ui"), &pack.join("ui"));
    let out = dir.path().join("out");
    let output = run(&[
        pack.to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    let speaker_frames = [
        "play-speaker-ace.png",
        "play-speaker-ghost.png",
        "play-speaker-mira-voss.png",
        "play-speaker-mira-voss-2.png",
    ];
    let mut states: Vec<String> = SLATE_STATES
        .iter()
        .copied()
        .filter(|name| !UNREACHABLE.contains(name))
        .map(str::to_string)
        .collect();
    states.extend(speaker_frames.iter().map(|name| (*name).to_string()));
    states.sort();
    let mut derived: Vec<String> = SLATE_STATES
        .iter()
        .copied()
        .filter(|name| !UNREACHABLE.contains(name))
        .map(str::to_string)
        .chain(speaker_states(&pack))
        .collect();
    derived.sort();
    assert_eq!(
        states, derived,
        "the expected states follow the speakers entries"
    );
    assert_eq!(written(&out), states);
    for name in speaker_frames {
        assert_eq!(size(&out.join(name)), (1280, 720), "{name}");
    }
}

/// A preview writes the frames it is asked for and nothing else: the pack's
/// folder gains no frames folder and no session log, and the user's credential
/// folder is untouched (spec §1).
#[test]
fn a_preview_writes_only_the_frames_it_is_asked_for() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let canary = dir.path().join("config");
    std::fs::create_dir_all(canary.join("unmei")).expect("the canary folder");
    let key = canary.join("unmei").join("credential.ron");
    std::fs::write(&key, "(api_key: \"canary\")").expect("the canary key");
    let out = dir.path().join("out");
    let canary_path = canary.to_str().expect("a canary path");
    let output = run_env(
        &[
            demo_pack().to_str().expect("a pack path"),
            "--preview",
            out.to_str().expect("a folder path"),
            "--at",
            "reunion:7",
        ],
        &[
            ("APPDATA", canary_path),
            ("XDG_CONFIG_HOME", canary_path),
            ("HOME", canary_path),
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    assert_eq!(written(&out), ["at-reunion-7.png"]);
    assert_eq!(
        std::fs::read_to_string(&key).expect("the canary key"),
        "(api_key: \"canary\")",
        "the user's credential file is untouched"
    );
    let parent = demo_pack()
        .parent()
        .expect("the pack's folder")
        .to_path_buf();
    assert!(
        !parent.join("demo-pack.keiko").exists(),
        "no frames folder beside the pack"
    );
    assert!(
        !parent.join("demo-pack.log").exists(),
        "no session log beside the pack"
    );
}

/// Authoring-profile spec §11 rule 15: `--preview` never reads `author/`. A pack
/// whose profile cannot be parsed previews its frame, and the check is the one
/// mode that reports the profile.
#[test]
fn a_pack_whose_author_profile_is_invalid_still_previews() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let pack = dir.path().join("invalid-profile");
    copy_dir(&fixture_pack("author-parse"), &pack);
    let out = dir.path().join("out");

    let output = run(&[
        pack.to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
        "--at",
        "main:1",
    ]);
    let text = stdout(&output);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{text}\nstderr:\n{}",
        stderr(&output)
    );
    assert_eq!(written(&out), ["at-main-1.png"], "the pack's frame");
    assert!(
        !text.contains("author."),
        "a preview never reads the profile: {text}"
    );
}

/// Language-pack spec §10 and §14 rule 12: `--lang` names a language pack the
/// loaded pack offers, and an invalid, absent or failed tag is one
/// `keiko.case.reference` diagnostic with exit 1 and no frame.
#[test]
fn preview_language_rejects_invalid_absent_and_failed_tags() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let out_arg = out.to_str().expect("a folder path");
    let showcase = showcase_pack();
    let pack = showcase.to_str().expect("a pack path");

    for (tag, needle) in [
        ("EN_us", "is not a language tag"),
        ("fr", "no `lang/fr/` language pack"),
    ] {
        let output = run(&[
            pack,
            "--preview",
            out_arg,
            "--lang",
            tag,
            "--at",
            "arrival:3",
        ]);
        assert_eq!(
            output.status.code(),
            Some(1),
            "{tag}: stdout:\n{}\nstderr:\n{}",
            stdout(&output),
            stderr(&output)
        );
        assert!(
            stdout(&output).contains(needle),
            "{tag}: the diagnostic names the reason: {}",
            stdout(&output)
        );
        assert!(!out.exists(), "{tag}: no frame folder is created");
    }

    let broken = dir.path().join("showcase");
    copy_dir(&showcase, &broken);
    let failed = broken.join("lang/xx");
    std::fs::create_dir_all(&failed).expect("a language folder");
    std::fs::write(
        failed.join("lang.ron"),
        "(format_version: 99, name: \"Broken\")",
    )
    .expect("a broken language pack");
    let output = run(&[
        broken.to_str().expect("a pack path"),
        "--preview",
        out_arg,
        "--lang",
        "xx",
        "--at",
        "arrival:3",
    ]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    let text = stdout(&output);
    assert!(text.contains("failed validation"), "{text}");
    assert!(text.contains("format_version is 99"), "{text}");
    assert!(!out.exists(), "a failed tag writes no frame");
}

/// Language-pack spec §14 rule 11: `--preview --lang ja` renders the showcase
/// pack's CJK text headlessly, deterministically and differently from the
/// source language; the partial Spanish language renders its translated line
/// too.
#[test]
fn preview_language_renders_cjk_and_latin_deterministically_headlessly() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let showcase = showcase_pack();
    let pack = showcase.to_str().expect("a pack path");
    let frame = "at-arrival-3.png";

    let mut outputs = Vec::new();
    for name in ["ja-1", "ja-2", "source", "es"] {
        let out = dir.path().join(name);
        let mut args = vec![
            pack,
            "--preview",
            out.to_str().expect("a folder path"),
            "--at",
            "arrival:3",
        ];
        match name {
            "ja-1" | "ja-2" => args.extend(["--lang", "ja"]),
            "es" => args.extend(["--lang", "es"]),
            _ => {}
        }
        let output = run(&args);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{name}: stdout:\n{}\nstderr:\n{}",
            stdout(&output),
            stderr(&output)
        );
        assert_eq!(written(&out), [frame], "{name}");
        assert_eq!(size(&out.join(frame)), (1280, 720), "{name}");
        assert!(
            !stderr(&output).contains("No segmentation model for complex script"),
            "{name}: ICU segmentation warning reached stderr:\n{}",
            stderr(&output)
        );
        outputs.push(out);
    }
    assert_same_frames("preview_language_cjk", &outputs[0], &outputs[1], &[frame]);
    for (name, out) in [("ja", &outputs[0]), ("es", &outputs[3])] {
        let source = std::fs::read(outputs[2].join(frame)).expect("the source frame");
        let translated = std::fs::read(out.join(frame)).expect("the translated frame");
        let difference = pixel_difference(&source, &translated)
            .unwrap_or_else(|error| panic!("{name}: the frames decode: {error}"));
        assert!(
            difference.differing > 200,
            "{name}: the rendered text changes the frame: {}",
            difference.describe()
        );
    }
}

/// Language-pack spec §14 rules 11 and 12: the showcase pack renders cleanly
/// under `--preview --lang ja` across every reachable §9.2 fixture state, with
/// its two unreachable states reported as the only warnings.
#[test]
fn the_showcase_pack_previews_every_reachable_state_in_cjk() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out");
    let output = run(&[
        showcase_pack().to_str().expect("a pack path"),
        "--preview",
        out.to_str().expect("a folder path"),
        "--lang",
        "ja",
        "--format",
        "json",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    assert!(
        !stderr(&output).contains("No segmentation model for complex script"),
        "ICU segmentation warning reached stderr:\n{}",
        stderr(&output)
    );
    let states: Vec<&str> = SLATE_STATES
        .iter()
        .copied()
        .filter(|name| !["legacy-picker.png", "still.png"].contains(name))
        .collect();
    assert_eq!(written(&out), expected(&states));
    for name in states {
        assert_eq!(size(&out.join(name)), (1280, 720), "{name}");
    }
    let document: serde_json::Value =
        serde_json::from_str(&stdout(&output)).expect("one JSON document");
    let warnings: Vec<&str> = document["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .filter(|finding| finding["rule"] == "preview.state.unreachable")
        .filter_map(|finding| finding["message"].as_str())
        .collect();
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings
        .iter()
        .any(|text| text.starts_with("legacy-picker: ")));
    assert!(warnings.iter().any(|text| text.starts_with("still: ")));
}
