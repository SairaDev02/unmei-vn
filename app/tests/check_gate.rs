//! The check gate: the built binary checks the demo pack and every fixture
//! pack under `app/tests/check/` on every push (spec §11).
//!
//! A fixture pack breaks one family of rules. Adding one means adding the pack
//! folder and one row to [`EXPECTATIONS`]; the scaffolding, the exit code and
//! the order assertions stay here.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_unmei-play"))
}

fn demo_pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/demo-pack")
        .canonicalize()
        .expect("the demo pack exists")
}

/// `app/tests/check/<name>`, canonical so the child sees an absolute pack.
fn fixture_pack(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/check")
        .join(name)
        .canonicalize()
        .unwrap_or_else(|error| panic!("fixture pack `{name}` exists: {error}"))
}

/// The showcase pack: its two translations exercise complete and partial
/// languages, CJK fallback faces and the multi-language layout check.
fn showcase_pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/language-pack-showcase")
        .canonicalize()
        .expect("the showcase pack exists")
}

fn pack(name: &str) -> PathBuf {
    match name {
        "demo" => demo_pack(),
        "showcase" => showcase_pack(),
        _ => fixture_pack(name),
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .output()
        .expect("the binary runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn check_json(pack: &Path) -> Output {
    run(&[
        pack.to_str().expect("a pack path"),
        "--check",
        "--format",
        "json",
    ])
}

/// One fixture's expected report: its JSON counts and its findings as
/// `(file, rule)` in the spec's §3 order.
struct Expectation {
    /// `demo`, or a folder under `app/tests/check/`.
    pack: &'static str,
    errors: usize,
    warnings: usize,
    findings: &'static [(&'static str, &'static str)],
}

impl Expectation {
    /// Exit 0 with no error finding, 1 with at least one (§8).
    fn exit(&self) -> i32 {
        if self.errors == 0 {
            0
        } else {
            1
        }
    }
}

/// The check's whole report for each pack. A later rule family adds its fixture
/// folder and one row here.
///
/// A pack with no `ui/` is the `demo` row: no plugin, no finding. The demo pack
/// ships the authoring profile its scenes are clean under, so that row also
/// proves a valid `author/`: a style guide, one voice keyed to its NPC and one
/// rule of each of the five lint kinds, with no `author.*` finding from the
/// scenes as they stand (authoring-profile spec §9, §11 rules 16 and 17). Each `ui-*`
/// pack loads and fails one family of the plugin's folder rules (ui-plugin spec
/// §2, §7, §15 rules 1–3); `ui-path-escape`'s three findings are a font's license
/// text, a shipped image and a sound, each reported at `ui/plugin.ron`, and
/// `ui-unloaded` still reports its plugin, which needs nothing from the failed
/// load (§8).
///
/// The sound packs are the `sounds` map's (sounds and speaker style spec §2, §3,
/// §11). `ui-sound-unknown` names `pick.choice`, which is no interface event, and
/// ships no file behind its key: an entry whose key names no event is judged once,
/// at the manifest field, so a second finding here would mean the key rule stopped
/// standing alone. In `ui-sound-format` the `.ogg` file behind `choice.pick` holds
/// prose rather than an Ogg Vorbis stream, so the format finding names the file.
///
/// The speaker packs are the `speakers` map's (sounds and speaker style spec §4,
/// §5, §9, §10, §11). `ui-speaker-ok` is the pass half: one key per match — an
/// NPC's id, its `name`, and the raw speaker text `Teacher` and `Narrator` — with
/// a `pace` at each end of the range and a real Ogg Vorbis blip, and no finding.
/// `ui-speaker-invalid` writes one speaker twice and `ui-speaker-pace` puts a
/// `pace` outside 0.5–2.0 on each side, so each reports alone and fails the
/// plugin. `ui-speaker-token` gives a name colour no token holds and a name tab
/// no component holds; `ui-speaker-blip`'s `.ogg` holds prose, so its format
/// finding names the file. `ui-speaker-cap` is the 129th entry. The two warnings
/// are the pairs that must exit 0 with the plugin loaded: `ui-speaker-no-tab`
/// gives the narrator a name tab — a style with no name at all — and
/// `ui-speaker-unmatched` styles an NPC no say-line speaks.
///
/// The two per-speaker layout fixtures (sounds and speaker style spec §10, §14
/// rule 13) give the `play` surface one speaker's style whose words fail one
/// rule: `ui-speaker-contrast` paints the prose the same dark tone as the
/// dialogue box behind it, and `ui-speaker-size` sets its prose face below the
/// 12 px floor. Each reports one finding at `ui/tokens.ron` `speakers.ace`.
///
/// The two Voice blips fixtures are spec §7 and §14 rule 11's conditional
/// control. Both ship a plugin whose `speakers` entry sets a `blip` and the
/// reference Settings tree: `ui-voice-blips-missing` leaves
/// `settings.voice-blips` out, so the one finding is `ui.slot.missing` at
/// `ui/surfaces/settings.ron`, and `ui-voice-blips-ok` draws the control and has
/// no plugin finding of its own; its two warnings are the reference Settings
/// tree's words over the demo pack's backdrop, which the reference plugin
/// reports the same way.
///
/// `ui-reduce-motion-missing` is stage plugin spec §16 rule 19's unconditional
/// control: its Settings tree leaves out `settings.reduce-motion`, so the one
/// finding is `ui.slot.missing` at `ui/surfaces/settings.ron`.
///
/// `layout-rules` is §9 at the binary, one acceptance case per node:
/// `title.new-game` sits 1300 px in (rule 14's own case, through the title's row
/// list), `title.gallery` has no area, `title.tagline` is 11 px,
/// `settings.reset-audio` sits 1300 px in inside the Settings body's scrolling
/// viewport, `settings.mute` hangs under an opacity-0 box, `settings.auto` is
/// covered by an opaque box drawn after it, and the Timeline's drawn card label
/// is #777 on #888 at 1.26:1. The ornament drawn across half of
/// `settings.fullscreen` and the 24 px explanation on the same #888 band pass
/// silently, and words over the pack's art are §9's unknown warning. `confirm`'s
/// own panel paints over its Yes button and its label: a dialog's dimmer excuses
/// the page behind it, not the controls it holds.
///
/// The `author-*` packs are the profile's (authoring-profile spec §1, §2, §3,
/// §7). In `author-voice-unmatched` three voices meet three say-lines: one keys
/// its NPC by id, one keys a speaker with no NPC by its text, and the third
/// matches nothing, so warnings alone still exit 0. In `author-voice-escape` the
/// first voice names a file outside `author/`, which is judged before any read,
/// and the second is unmatched — an author error reports no unmatched voice
/// (spec §11 rule 10). In `author-lint-kinds` four rules break one hand-written
/// line each, `Narrator`'s included, and the same profile's `in_check: false`
/// rule and its `speakers` and `scenes` filters add nothing while the
/// `scenes`-filtered one breaks `extra`'s line and not `main`'s. In
/// `author-rule-invalid` a `max: 0` rule reports alone, so the banned rule
/// beside it lints none of the line that breaks it (rules 7 and 10). In
/// `author-lint-pattern` four `pattern` rules meet five hand-written lines: the
/// unfiltered one breaks `main`'s second line, the `speakers`-filtered one breaks
/// `extra`'s `Teacher` line while `main`'s Ace line carries `very` and stays
/// clean — so the row distinguishes the filter applied from the filter inverted —
/// the `scenes`-filtered one breaks `extra`'s other line and not `main`'s, and the
/// rule set `in_check: false` breaks neither (rules 7 and 9). Where a family's
/// rows sit: `author-cap` is §7's caps, reported before any rule is read, so its
/// one finding is the cap alone, and `author-unloaded` is a pack whose manifest
/// does not decode beside a profile at the wrong format version: the profile's
/// finding still reports (spec §6). `npc-reserved-id` names its NPC `all`, which
/// is reserved by `hide all`, so `pack.npc` reports at `npcs/all.ron` (stage
/// plugin spec §16 rule 7).
///
/// The `stage-*` packs are the stage plugin's folder rules (stage plugin spec
/// §1, §2, §11, §13). Each fails the stage plugin alone with one finding while
/// the pack itself still loads: `stage-no-manifest` has a valid image but no
/// `stage.ron`, `stage-parse` omits the `far_right` position, `stage-version`
/// writes `format_version: 2`, `stage-cap` ships a PNG header claiming
/// 4097x4097 and `stage-image-format` ships a `.jpg`. `stage-path-escape`'s
/// folder is clean in the repository, because a committed symlink does not
/// survive a Windows checkout (`core.symlinks=false`); the escape case adds the
/// link to a temp copy below. `stage-motion-rest` gives `appear` a last
/// keyframe that is not neutral, and `stage-motion-flash` flashes four times in
/// one second (stage plugin spec §7, §10, §13); `stage-motion-flash-ambient`
/// does the same in an ambient loop (stage plugin spec §9, §10). `stage-fx-unknown` names an
/// effect the plugin defines and `stage-fx-unknown-no-stage` names one in a
/// pack with no `stage/` folder; `stage-fx-target` gives a `stage` effect an
/// NPC argument, a `sprite` effect none, and a `sprite` effect two, while
/// `stage-fx-target-off-stage` targets a sprite that is not on stage in the
/// straight run that holds it (stage plugin spec §8, §13).
/// `stage-transition-unknown` scripts `bg gate with slow` while its stage
/// plugin defines only `fade` (stage plugin spec §8, §13).
const EXPECTATIONS: &[Expectation] = &[
    Expectation {
        pack: "demo",
        errors: 0,
        warnings: 0,
        findings: &[],
    },
    Expectation {
        pack: "warnings",
        errors: 0,
        warnings: 1,
        findings: &[("pack.ron", "pack.manifest.tagline-length")],
    },
    Expectation {
        pack: "npc-reserved-id",
        errors: 1,
        warnings: 0,
        findings: &[("npcs/all.ron", "pack.npc")],
    },
    Expectation {
        pack: "cases",
        errors: 5,
        warnings: 0,
        findings: &[
            ("tests/bad-version.keiko", "keiko.case.version"),
            ("tests/findings/reference.keiko", "keiko.case.reference"),
            ("tests/multi.keiko", "keiko.case.reference"),
            ("tests/multi.keiko", "keiko.case.reference"),
            ("tests/unknown-scene.keiko", "keiko.case.reference"),
        ],
    },
    // The pack does not load, so only the case parser runs: the case that names
    // a missing scene reports nothing, and the bad version still reports. The
    // orphan scene's flow finding is not reported either (§8), and neither are
    // the scene's missing assets (rule 28).
    Expectation {
        pack: "unloaded",
        errors: 2,
        warnings: 0,
        findings: &[
            ("pack.ron", "pack.manifest"),
            ("tests/bad-version.keiko", "keiko.case.version"),
        ],
    },
    // Rule 3 at the binary: an undecodable `pack.ron` beside a scene with a
    // syntax error reports both at once, and the manifest rules stay silent
    // rather than inventing a finding for a manifest that never decoded. The
    // pack never loads, so its missing assets, its unreachable scene and its
    // case naming an unknown scene report nothing (§8, rule 28).
    Expectation {
        pack: "broken-manifest-and-scene",
        errors: 2,
        warnings: 0,
        findings: &[
            ("pack.ron", "pack.file.ron"),
            ("scenes/broken.unmei", "pack.scene.syntax"),
        ],
    },
    // §6's three flow warnings, one fixture each. Rule 13's decision-landing
    // scenes are reachable beside an orphan; rule 14's skipped label sits beside
    // a fall-through one; rule 15's looping scene sits beside a leaving option.
    Expectation {
        pack: "flow-unreachable-scene",
        errors: 0,
        warnings: 1,
        findings: &[("scenes/orphan.unmei", "flow.unreachable-scene")],
    },
    Expectation {
        pack: "flow-unreachable-label",
        errors: 0,
        warnings: 1,
        findings: &[("scenes/main.unmei", "flow.unreachable-label")],
    },
    Expectation {
        pack: "flow-no-exit",
        errors: 0,
        warnings: 1,
        findings: &[("scenes/loop.unmei", "flow.no-exit")],
    },
    // Rule 9: each `bg`, `sprite`, `play` and the manifest's `title_backdrop`
    // is one reference, including those in both `if` arms and after a `choice`;
    // each missing file reports once.
    Expectation {
        pack: "missing",
        errors: 9,
        warnings: 0,
        findings: &[
            ("pack.ron", "pack.asset.missing"),
            ("scenes/main.unmei", "pack.asset.missing"),
            ("scenes/main.unmei", "pack.asset.missing"),
            ("scenes/main.unmei", "pack.asset.missing"),
            ("scenes/main.unmei", "pack.asset.missing"),
            ("scenes/main.unmei", "pack.asset.missing"),
            ("scenes/main.unmei", "pack.asset.missing"),
            ("scenes/main.unmei", "pack.asset.missing"),
            ("scenes/main.unmei", "pack.asset.missing"),
        ],
    },
    // Rule 10: the sprite is referenced in `scenes/b.unmei` and twice in
    // `scenes/main.unmei`, and reports once, at its first reference.
    Expectation {
        pack: "repeated",
        errors: 1,
        warnings: 0,
        findings: &[("scenes/b.unmei", "pack.asset.missing")],
    },
    // Rule 11: a truncated PNG and a text file named `.ogg` each report
    // `pack.asset.decode`, at the first reference to each path; the valid
    // background, sprite and title backdrop report nothing.
    Expectation {
        pack: "decode",
        errors: 2,
        warnings: 0,
        findings: &[
            ("scenes/main.unmei", "pack.asset.decode"),
            ("scenes/main.unmei", "pack.asset.decode"),
        ],
    },
    // Rule 12: a file in `assets/` that nothing references reports nothing.
    Expectation {
        pack: "unreferenced",
        errors: 0,
        warnings: 0,
        findings: &[],
    },
    Expectation {
        pack: "author-no-profile",
        errors: 1,
        warnings: 0,
        findings: &[("author/profile.ron", "author.file.read")],
    },
    Expectation {
        pack: "author-parse",
        errors: 1,
        warnings: 0,
        findings: &[("author/profile.ron", "author.parse")],
    },
    Expectation {
        pack: "author-version",
        errors: 1,
        warnings: 0,
        findings: &[("author/profile.ron", "author.version")],
    },
    Expectation {
        pack: "author-path-escape",
        errors: 1,
        warnings: 0,
        findings: &[("author/profile.ron", "author.path.escape")],
    },
    Expectation {
        pack: "author-voice-unmatched",
        errors: 0,
        warnings: 2,
        findings: &[
            ("author/profile.ron", "author.voice.unmatched"),
            ("scenes/main.unmei", "author.lint.banned"),
        ],
    },
    Expectation {
        pack: "author-voice-escape",
        errors: 1,
        warnings: 0,
        findings: &[("author/profile.ron", "author.path.escape")],
    },
    Expectation {
        pack: "author-lint-kinds",
        errors: 0,
        warnings: 5,
        findings: &[
            ("scenes/extra.unmei", "author.lint.banned"),
            ("scenes/main.unmei", "author.lint.length"),
            ("scenes/main.unmei", "author.lint.banned"),
            ("scenes/main.unmei", "author.lint.speaker"),
            ("scenes/main.unmei", "author.lint.punctuation"),
        ],
    },
    Expectation {
        pack: "author-lint-pattern",
        errors: 0,
        warnings: 3,
        findings: &[
            ("scenes/extra.unmei", "author.lint.pattern"),
            ("scenes/extra.unmei", "author.lint.pattern"),
            ("scenes/main.unmei", "author.lint.pattern"),
        ],
    },
    Expectation {
        pack: "author-cap",
        errors: 1,
        warnings: 0,
        findings: &[("author/profile.ron", "author.cap")],
    },
    Expectation {
        pack: "author-unloaded",
        errors: 2,
        warnings: 0,
        findings: &[
            ("author/profile.ron", "author.version"),
            ("pack.ron", "pack.file.ron"),
        ],
    },
    Expectation {
        pack: "author-rule-invalid",
        errors: 1,
        warnings: 0,
        findings: &[("author/profile.ron", "author.rule.invalid")],
    },
    Expectation {
        pack: "ui-no-manifest",
        errors: 1,
        warnings: 0,
        findings: &[("ui/plugin.ron", "ui.file.read")],
    },
    Expectation {
        pack: "ui-version",
        errors: 1,
        warnings: 0,
        findings: &[("ui/plugin.ron", "ui.version")],
    },
    Expectation {
        pack: "ui-parse",
        errors: 1,
        warnings: 0,
        findings: &[("ui/plugin.ron", "ui.parse")],
    },
    Expectation {
        pack: "ui-path-escape",
        errors: 3,
        warnings: 0,
        findings: &[
            ("ui/plugin.ron", "ui.path.escape"),
            ("ui/plugin.ron", "ui.path.escape"),
            ("ui/plugin.ron", "ui.path.escape"),
        ],
    },
    Expectation {
        pack: "ui-sound-unknown",
        errors: 1,
        warnings: 0,
        findings: &[("ui/plugin.ron", "ui.sound.unknown")],
    },
    Expectation {
        pack: "ui-sound-format",
        errors: 1,
        warnings: 0,
        findings: &[("ui/sfx/pick.ogg", "ui.sound.format")],
    },
    Expectation {
        pack: "ui-speaker-ok",
        errors: 0,
        warnings: 0,
        findings: &[],
    },
    Expectation {
        pack: "ui-speaker-invalid",
        errors: 1,
        warnings: 0,
        findings: &[("ui/tokens.ron", "ui.speaker.invalid")],
    },
    Expectation {
        pack: "ui-speaker-pace",
        errors: 2,
        warnings: 0,
        findings: &[
            ("ui/tokens.ron", "ui.speaker.invalid"),
            ("ui/tokens.ron", "ui.speaker.invalid"),
        ],
    },
    Expectation {
        pack: "ui-speaker-token",
        errors: 2,
        warnings: 0,
        findings: &[
            ("ui/tokens.ron", "ui.token.unknown"),
            ("ui/tokens.ron", "ui.token.unknown"),
        ],
    },
    Expectation {
        pack: "ui-speaker-blip",
        errors: 1,
        warnings: 0,
        findings: &[("ui/sfx/blip.ogg", "ui.sound.format")],
    },
    Expectation {
        pack: "ui-speaker-cap",
        errors: 1,
        warnings: 0,
        findings: &[("ui/tokens.ron", "ui.cap")],
    },
    Expectation {
        pack: "ui-speaker-no-tab",
        errors: 0,
        warnings: 1,
        findings: &[("ui/tokens.ron", "ui.speaker.no_tab")],
    },
    Expectation {
        pack: "ui-speaker-unmatched",
        errors: 0,
        warnings: 1,
        findings: &[("ui/tokens.ron", "ui.speaker.unmatched")],
    },
    Expectation {
        pack: "ui-speaker-contrast",
        errors: 1,
        warnings: 0,
        findings: &[("ui/tokens.ron", "ui.contrast")],
    },
    Expectation {
        pack: "ui-speaker-size",
        errors: 1,
        warnings: 0,
        findings: &[("ui/tokens.ron", "ui.text.size")],
    },
    Expectation {
        pack: "ui-voice-blips-missing",
        errors: 1,
        warnings: 0,
        findings: &[("ui/surfaces/settings.ron", "ui.slot.missing")],
    },
    Expectation {
        pack: "ui-voice-blips-ok",
        errors: 0,
        warnings: 2,
        findings: &[
            ("ui/surfaces/settings.ron", "ui.contrast.unknown"),
            ("ui/surfaces/settings.ron", "ui.contrast.unknown"),
        ],
    },
    Expectation {
        pack: "ui-reduce-motion-missing",
        errors: 1,
        warnings: 0,
        findings: &[("ui/surfaces/settings.ron", "ui.slot.missing")],
    },
    Expectation {
        pack: "layout-rules",
        errors: 9,
        warnings: 7,
        findings: &[
            ("ui/surfaces/confirm.ron", "ui.layout.covered"),
            ("ui/surfaces/confirm.ron", "ui.layout.covered"),
            ("ui/surfaces/settings.ron", "ui.contrast.unknown"),
            ("ui/surfaces/settings.ron", "ui.contrast.unknown"),
            ("ui/surfaces/settings.ron", "ui.contrast.unknown"),
            ("ui/surfaces/settings.ron", "ui.layout.covered"),
            ("ui/surfaces/settings.ron", "ui.layout.hidden"),
            ("ui/surfaces/settings.ron", "ui.layout.outside"),
            ("ui/surfaces/timeline.ron", "ui.contrast"),
            ("ui/surfaces/title.ron", "ui.contrast.unknown"),
            ("ui/surfaces/title.ron", "ui.contrast.unknown"),
            ("ui/surfaces/title.ron", "ui.contrast.unknown"),
            ("ui/surfaces/title.ron", "ui.contrast.unknown"),
            ("ui/surfaces/title.ron", "ui.layout.empty"),
            ("ui/surfaces/title.ron", "ui.layout.outside"),
            ("ui/surfaces/title.ron", "ui.text.size"),
        ],
    },
    Expectation {
        pack: "ui-unloaded",
        errors: 2,
        warnings: 0,
        findings: &[
            ("pack.ron", "pack.manifest"),
            ("ui/plugin.ron", "ui.version"),
        ],
    },
    Expectation {
        pack: "stage-no-manifest",
        errors: 1,
        warnings: 0,
        findings: &[("stage/stage.ron", "stage.file.read")],
    },
    Expectation {
        pack: "stage-parse",
        errors: 1,
        warnings: 0,
        findings: &[("stage/stage.ron", "stage.parse")],
    },
    Expectation {
        pack: "stage-version",
        errors: 1,
        warnings: 0,
        findings: &[("stage/stage.ron", "stage.version")],
    },
    Expectation {
        pack: "stage-cap",
        errors: 1,
        warnings: 0,
        findings: &[("stage/wide.png", "stage.cap")],
    },
    Expectation {
        pack: "stage-image-format",
        errors: 1,
        warnings: 0,
        findings: &[("stage/art.jpg", "stage.image.format")],
    },
    Expectation {
        pack: "stage-path-escape",
        errors: 0,
        warnings: 0,
        findings: &[],
    },
    Expectation {
        pack: "stage-background-unknown",
        errors: 0,
        warnings: 1,
        findings: &[("stage/stage.ron", "stage.background.unknown")],
    },
    Expectation {
        pack: "stage-position-shared",
        errors: 0,
        warnings: 1,
        findings: &[("scenes/main.unmei", "stage.position.shared")],
    },
    Expectation {
        pack: "stage-npc-unknown",
        errors: 0,
        warnings: 1,
        findings: &[("stage/stage.ron", "stage.npc.unknown")],
    },
    Expectation {
        pack: "stage-motion-rest",
        errors: 1,
        warnings: 0,
        findings: &[("stage/stage.ron", "stage.motion.rest")],
    },
    Expectation {
        pack: "stage-motion-flash",
        errors: 1,
        warnings: 0,
        findings: &[("stage/stage.ron", "stage.motion.flash")],
    },
    Expectation {
        pack: "stage-motion-flash-ambient",
        errors: 1,
        warnings: 0,
        findings: &[("stage/stage.ron", "stage.motion.flash")],
    },
    Expectation {
        pack: "stage-fx-unknown",
        errors: 1,
        warnings: 0,
        findings: &[("scenes/main.unmei", "stage.fx.unknown")],
    },
    Expectation {
        pack: "stage-fx-unknown-no-stage",
        errors: 1,
        warnings: 0,
        findings: &[("scenes/main.unmei", "stage.fx.unknown")],
    },
    Expectation {
        pack: "stage-fx-target",
        errors: 3,
        warnings: 0,
        findings: &[
            ("scenes/main.unmei", "stage.fx.target"),
            ("scenes/main.unmei", "stage.fx.target"),
            ("scenes/main.unmei", "stage.fx.target"),
        ],
    },
    Expectation {
        pack: "stage-fx-target-off-stage",
        errors: 0,
        warnings: 1,
        findings: &[("scenes/main.unmei", "stage.fx.target")],
    },
    Expectation {
        pack: "stage-transition-unknown",
        errors: 1,
        warnings: 0,
        findings: &[("scenes/main.unmei", "stage.transition.unknown")],
    },
    Expectation {
        pack: "lang-source-tag-invalid",
        errors: 1,
        warnings: 0,
        findings: &[("pack.ron", "pack.manifest")],
    },
    Expectation {
        pack: "lang-file-read",
        errors: 1,
        warnings: 0,
        findings: &[("lang/ja/lang.ron", "lang.file.read")],
    },
    Expectation {
        pack: "lang-parse",
        errors: 1,
        warnings: 0,
        findings: &[("lang/ja/lang.ron", "lang.parse")],
    },
    Expectation {
        pack: "lang-version",
        errors: 1,
        warnings: 0,
        findings: &[("lang/ja/lang.ron", "lang.version")],
    },
    Expectation {
        pack: "lang-path-escape",
        errors: 0,
        warnings: 0,
        findings: &[],
    },
    Expectation {
        pack: "lang-cap",
        errors: 1,
        warnings: 0,
        findings: &[("lang/ja/lang.ron", "lang.cap")],
    },
    Expectation {
        pack: "lang-cap-limit",
        errors: 0,
        warnings: 0,
        findings: &[],
    },
    Expectation {
        pack: "lang-tag-invalid",
        errors: 1,
        warnings: 0,
        findings: &[("lang/EN_us/", "lang.tag.invalid")],
    },
    Expectation {
        pack: "lang-tag-duplicate-source",
        errors: 1,
        warnings: 0,
        findings: &[("lang/en-US/", "lang.tag.duplicate-source")],
    },
    Expectation {
        pack: "lang-copy-unknown",
        errors: 1,
        warnings: 0,
        findings: &[("lang/ja/lang.ron", "lang.copy.unknown")],
    },
    Expectation {
        pack: "lang-placeholder",
        errors: 1,
        warnings: 0,
        findings: &[("lang/ja/scenes/main.ron", "lang.placeholder")],
    },
    Expectation {
        pack: "lang-partial",
        errors: 0,
        warnings: 1,
        findings: &[("lang/ja/lang.ron", "lang.partial")],
    },
    Expectation {
        pack: "lang-stale",
        errors: 0,
        warnings: 7,
        findings: &[
            ("lang/ja/lang.ron", "lang.stale"),
            ("lang/ja/lang.ron", "lang.stale"),
            ("lang/ja/lang.ron", "lang.stale"),
            ("lang/ja/lang.ron", "lang.stale"),
            ("lang/ja/scenes/ghost.ron", "lang.stale"),
            ("lang/ja/scenes/main.ron", "lang.stale"),
            ("lang/ja/scenes/main.ron", "lang.stale"),
        ],
    },
    Expectation {
        pack: "lang-author-lint",
        errors: 0,
        warnings: 2,
        findings: &[
            ("lang/ja/scenes/main.ron", "author.lint.banned"),
            ("scenes/main.unmei", "author.lint.banned"),
        ],
    },
    Expectation {
        pack: "lang-layout-overflow",
        errors: 1,
        warnings: 0,
        findings: &[("ui/surfaces/title.ron", "ui.layout.outside")],
    },
    Expectation {
        pack: "showcase",
        errors: 0,
        warnings: 1,
        findings: &[("lang/es/lang.ron", "lang.partial")],
    },
];

#[test]
fn the_check_reports_each_packs_findings_in_order() {
    for expectation in EXPECTATIONS {
        let pack = pack(expectation.pack);
        let output = check_json(&pack);
        let text = stdout(&output);
        assert_eq!(
            output.status.code(),
            Some(expectation.exit()),
            "{}: stdout:\n{text}\nstderr:\n{}",
            expectation.pack,
            stderr(&output)
        );

        let document: Value = serde_json::from_str(&text).unwrap_or_else(|error| {
            panic!("{}: one JSON document: {error}\n{text}", expectation.pack)
        });
        assert_eq!(
            document["errors"].as_u64(),
            Some(expectation.errors as u64),
            "{}: {text}",
            expectation.pack
        );
        assert_eq!(
            document["warnings"].as_u64(),
            Some(expectation.warnings as u64),
            "{}: {text}",
            expectation.pack
        );

        let findings = document["findings"]
            .as_array()
            .unwrap_or_else(|| panic!("{}: a findings list: {text}", expectation.pack));
        let got: Vec<(&str, &str)> = findings
            .iter()
            .map(|finding| {
                for field in ["file", "path", "rule", "severity", "message"] {
                    assert!(
                        finding.get(field).is_some_and(Value::is_string),
                        "{}: finding without `{field}`: {finding}",
                        expectation.pack
                    );
                }
                (
                    finding["file"].as_str().expect("a file"),
                    finding["rule"].as_str().expect("a rule"),
                )
            })
            .collect();
        assert_eq!(
            got, expectation.findings,
            "{}: findings are in §3 order: {text}",
            expectation.pack
        );

        let errors = findings
            .iter()
            .filter(|finding| finding["severity"] == "error")
            .count();
        let warnings = findings
            .iter()
            .filter(|finding| finding["severity"] == "warning")
            .count();
        assert_eq!(
            (errors, warnings),
            (expectation.errors, expectation.warnings),
            "{}: severities match the counts: {text}",
            expectation.pack
        );
    }
}

/// Rule 11's finding sits on the reference's own line, not on the file's first
/// line and not on the manifest: the truncated PNG and the text `.ogg` are
/// reported where the scene names them. The loader's wording is never asserted;
/// it belongs to the decoder, not to this contract.
/// ui-plugin spec §9 and rule 22: the reference plugin passes every layout rule
/// in every fixture state of §12. Its own `ui/` folder is lent to a copy of the
/// demo pack, so the check draws all ten of its surfaces and judges each one —
/// placement, visibility, coverage, contrast and text size.
#[test]
fn the_reference_plugin_passes_every_layout_rule() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("demo-pack");
    copy_dir(&demo_pack(), &pack);
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("reference-plugin");
    copy_dir(&reference, &pack.join("ui"));

    let output = check_json(&pack);
    let text = stdout(&output);
    let document: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("one JSON document: {error}"));
    let layout: Vec<&Value> = document["findings"]
        .as_array()
        .unwrap_or_else(|| panic!("a findings list: {text}"))
        .iter()
        .filter(|finding| {
            finding["rule"].as_str().is_some_and(|rule| {
                rule.starts_with("ui.layout") || rule == "ui.contrast" || rule == "ui.text.size"
            })
        })
        .collect();
    assert!(
        layout.is_empty(),
        "the reference look breaks no layout rule: {text}"
    );
    assert_eq!(document["errors"], 0, "{text}");
}

#[test]
fn a_decode_finding_lands_on_the_reference_line() {
    let output = check_json(&fixture_pack("decode"));
    let text = stdout(&output);
    let document: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("one JSON document: {error}"));
    let paths: Vec<(&str, &str)> = document["findings"]
        .as_array()
        .unwrap_or_else(|| panic!("a findings list: {text}"))
        .iter()
        .map(|finding| {
            (
                finding["file"].as_str().expect("a file"),
                finding["path"].as_str().expect("a path"),
            )
        })
        .collect();
    assert_eq!(
        paths,
        [
            ("scenes/main.unmei", "line 2"),
            ("scenes/main.unmei", "line 3")
        ],
        "each decode finding names its first reference: {text}"
    );
}

/// Rule 26 for slice 3's moods: each mood's `ui/` folder lends the demo pack its
/// look, and the check judges it exactly as it judges the reference look over the
/// same pack. A mood may carry the `ui.contrast.unknown` warnings the pack's art
/// gives every look, and nothing else: any error, or any finding the reference
/// look does not also report, fails here. A mood may resolve one of the pack's
/// warnings: the settings root's own fill makes the title door's headings a
/// judged contrast, where the reference look can only report them as unknown.
#[test]
fn each_mood_checks_with_no_finding_of_its_own() {
    let baseline = check_with_ui(&reference_ui());
    assert_eq!(baseline.errors, 0, "{}", baseline.text);
    for mood in MOODS {
        let report = check_with_ui(&mood_ui(mood));
        assert_eq!(
            report.errors, 0,
            "{mood} draws a plugin error:\n{}",
            report.text
        );
        for finding in &report.findings {
            assert!(
                baseline.findings.contains(finding),
                "{mood} finds {finding:?}, which the reference look does not:\n{}",
                report.text
            );
        }
    }
}

/// §12's slice-1 showcase: the Gothic mood's `sounds` map names several of the
/// eleven events, and every file it names sits under the mood's `ui/` folder and
/// passes the plugin's own Ogg Vorbis header check. `load_from` reports a missing
/// file as `ui.file.read` and a non-Vorbis one as `ui.sound.format`, so a clean
/// load is the header check passing for every declared sound.
#[test]
fn the_gothic_mood_declares_and_ships_its_sound_set() {
    let ui = mood_ui("mood-gothic");
    let source = unmei_engine::ui::DirSource::open(&ui)
        .unwrap_or_else(|findings| panic!("mood-gothic: the folder opens: {findings:?}"));
    let plugin = match unmei_engine::ui::load_from(&source) {
        unmei_engine::ui::PluginOutcome::Loaded(plugin) => plugin,
        other => panic!("mood-gothic: the plugin loads: {other:?}"),
    };
    let events: Vec<&str> = plugin.manifest.sounds.keys().map(String::as_str).collect();
    assert_eq!(
        events,
        [
            "choice.pick",
            "confirm.show",
            "control.press",
            "focus.move",
            "menu.close",
            "menu.open",
        ],
        "the Gothic mood sets six interface sound events"
    );
    for (event, file) in &plugin.manifest.sounds {
        assert!(
            file.ends_with(".ogg"),
            "{event}: `{file}` is an `.ogg` file"
        );
        assert!(
            ui.join(file).is_file(),
            "{event}: `{file}` is beside the manifest"
        );
    }
}

/// §12's slice-2 showcase: the Gothic mood styles Ace and the Narrator. Ace's
/// entry sets a name colour, face, tab component, pace and blip; the Narrator's
/// sets its prose face and pace, and no name-tab field. Both Settings trees draw
/// `settings.voice-blips`, which a loading plugin with a blip already proves;
/// the two mutations below show that a missing blip or slot fails it.
#[test]
fn the_gothic_mood_styles_ace_and_narrator_with_a_blip() {
    let ui = mood_ui("mood-gothic");
    let plugin = gothic_plugin(&ui);
    let keys: Vec<&str> = plugin.tokens.speakers.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        ["Narrator", "ace"],
        "the Gothic mood styles two speakers"
    );
    let ace = &plugin.tokens.speakers["ace"];
    assert!(ace.name_color.is_some(), "Ace sets a name-tab colour");
    assert!(ace.name_face.is_some(), "Ace sets a name-tab face");
    assert_eq!(ace.tab.as_deref(), Some("name-tab-ace"));
    assert!(plugin.tokens.components.contains_key("name-tab-ace"));
    assert_eq!(ace.pace, 1.5);
    assert_eq!(ace.blip.as_deref(), Some("sfx/blip-ace.ogg"));
    assert!(ui.join("sfx/blip-ace.ogg").is_file());
    let narrator = &plugin.tokens.speakers["Narrator"];
    assert!(
        narrator.prose_face.is_some(),
        "the Narrator sets a prose face"
    );
    assert_eq!(narrator.pace, 1.2);
    assert!(narrator.name_color.is_none());
    assert!(narrator.name_face.is_none());
    assert!(narrator.tab.is_none());
    assert!(narrator.blip.is_none());

    let dir = tempfile::tempdir().unwrap();
    let copied = dir.path().join("ui");
    copy_dir(&ui, &copied);
    std::fs::remove_file(copied.join("sfx/blip-ace.ogg")).unwrap();
    let source = unmei_engine::ui::DirSource::open(&copied).unwrap();
    let outcome = unmei_engine::ui::load_from(&source);
    let rules: Vec<&str> = outcome
        .findings()
        .iter()
        .map(|finding| finding.rule.as_str())
        .collect();
    assert_eq!(rules, ["ui.file.read"], "a missing blip fails the plugin");

    let dir = tempfile::tempdir().unwrap();
    let copied = dir.path().join("ui");
    copy_dir(&ui, &copied);
    let without_control = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/check/ui-voice-blips-missing/ui/surfaces/settings.ron");
    std::fs::copy(&without_control, copied.join("surfaces/settings.ron")).unwrap();
    let source = unmei_engine::ui::DirSource::open(&copied).unwrap();
    let outcome = unmei_engine::ui::load_from(&source);
    let missing: Vec<(&str, &str)> = outcome
        .findings()
        .iter()
        .map(|finding| (finding.file.as_str(), finding.rule.as_str()))
        .collect();
    assert_eq!(
        missing,
        [("ui/surfaces/settings.ron", "ui.slot.missing")],
        "a Settings tree without `settings.voice-blips` fails the blipping plugin"
    );
}

/// The Gothic mood's stage plugin loads with its mirroring, focus, blurred
/// background, rain ambient, sepia look, crossfade, idle loop and two effects.
#[test]
fn the_gothic_mood_ships_a_stage_plugin() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(
        &mood_ui("mood-gothic").with_file_name("stage"),
        &dir.path().join("stage"),
    );
    let outcome = unmei_engine::stage::load(dir.path());
    let stage = outcome
        .stage()
        .unwrap_or_else(|| panic!("mood-gothic stage: {:?}", outcome.findings()));
    assert!(stage.positions.of(unmei_engine::stage::Position::Left).flip);
    assert!(
        !stage
            .positions
            .of(unmei_engine::stage::Position::Center)
            .flip
    );
    assert!(stage.focus.is_some());
    assert!(stage
        .backgrounds
        .get("school_gate")
        .is_some_and(|background| background.ambient == ["rain"]));
    assert!(stage.ambients.get("rain").is_some());
    assert!(stage.looks.get("sepia").is_some());
    assert!(stage.transitions.default_entry().is_some());
    assert!(stage.idle("ace").is_some());
    assert_eq!(stage.effects.len(), 2);
}

fn gothic_plugin(ui: &Path) -> unmei_engine::ui::UiPlugin {
    let source = unmei_engine::ui::DirSource::open(ui)
        .unwrap_or_else(|findings| panic!("mood-gothic: the folder opens: {findings:?}"));
    match unmei_engine::ui::load_from(&source) {
        unmei_engine::ui::PluginOutcome::Loaded(plugin) => plugin,
        other => panic!("mood-gothic: the plugin loads: {other:?}"),
    }
}

/// The slice's mood fixtures, each a `ui/` folder beside the check fixtures.
const MOODS: [&str; 3] = ["mood-gothic", "mood-cottagecore", "mood-aero"];

fn mood_ui(mood: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/preview")
        .join(mood)
        .join("ui")
}

fn reference_ui() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("reference-plugin")
}

/// The check's report for the demo pack with `ui` lent to it, as the mood's own
/// look.
struct Report {
    errors: u64,
    findings: Vec<(String, String)>,
    text: String,
}

fn check_with_ui(ui: &Path) -> Report {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("demo-pack");
    copy_dir(&demo_pack(), &pack);
    copy_dir(ui, &pack.join("ui"));
    if let Some(stage) = ui.parent().map(|folder| folder.join("stage")) {
        if stage.is_dir() {
            copy_dir(&stage, &pack.join("stage"));
        }
    }
    let output = check_json(&pack);
    let text = stdout(&output);
    let document: Value = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("one JSON document: {error}\n{text}"));
    let findings: Vec<(String, String)> = document["findings"]
        .as_array()
        .unwrap_or_else(|| panic!("a findings list: {text}"))
        .iter()
        .map(|finding| {
            (
                finding["file"].as_str().expect("a file").to_string(),
                finding["rule"].as_str().expect("a rule").to_string(),
            )
        })
        .collect();
    Report {
        errors: document["errors"].as_u64().expect("a count"),
        findings,
        text,
    }
}

/// §7's per-file cap through the binary. A committed fixture would have to hold
/// 16 MiB, so the pack is built here: the cap reads a file's size, never its
/// body, so the oversized file stays sparse and costs no disk.
#[test]
fn a_file_over_the_cap_exits_one() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("ui-cap");
    write_plugin_pack(&pack);
    let padding = pack.join("ui/padding.bin");

    resize(&padding, unmei_engine::ui::MAX_FILE_BYTES);
    let output = check_json(&pack);
    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));

    resize(&padding, unmei_engine::ui::MAX_FILE_BYTES + 1);
    let output = check_json(&pack);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert_eq!(
        reported(&output),
        [("ui/padding.bin".to_string(), "ui.cap".to_string())],
        "the finding names the file over the cap"
    );
}

/// §7's image cap through the binary, on real PNGs: the engine reads the header,
/// so a frame the player's own `image` crate writes at the cap passes and one
/// pixel over it fails.
#[test]
fn an_image_over_the_cap_exits_one() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("ui-image");
    write_plugin_pack(&pack);
    let art = pack.join("ui/ornament.png");

    write_png(&art, unmei_engine::ui::MAX_IMAGE_SIDE);
    let output = check_json(&pack);
    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));

    write_png(&art, unmei_engine::ui::MAX_IMAGE_SIDE + 1);
    let output = check_json(&pack);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert_eq!(
        reported(&output),
        [("ui/ornament.png".to_string(), "ui.cap".to_string())]
    );
}

/// A pack that loads on its own, holding a clean `ui/` plugin.
fn write_plugin_pack(root: &Path) {
    for (rel, text) in [
        ("pack.ron", "(name: \"check ui cap\", entry: \"main\")"),
        ("state.ron", "(met_ace: false,)"),
        ("scenes/main.unmei", "Narrator: A clean line.\n"),
        ("ui/plugin.ron", "(format_version: 1, name: \"Cap\")"),
    ] {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().expect("a parent")).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::fs::create_dir_all(root.join("npcs")).unwrap();
}

/// A file of `size` bytes, with none of them written.
fn resize(path: &Path, size: u64) {
    std::fs::File::create(path).unwrap().set_len(size).unwrap();
}

/// A real, valid `side`x`side` PNG.
fn write_png(path: &Path, side: u32) {
    let pixels = vec![0u8; side as usize * side as usize];
    image::save_buffer(path, &pixels, side, side, image::ExtendedColorType::L8)
        .expect("a PNG the image crate writes");
}

/// The check's JSON findings as `(file, rule)`, in the order reported.
fn reported(output: &Output) -> Vec<(String, String)> {
    let text = stdout(output);
    let document: Value = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("one JSON document: {error}\n{text}"));
    document["findings"]
        .as_array()
        .unwrap_or_else(|| panic!("a findings list: {text}"))
        .iter()
        .map(|finding| {
            (
                finding["file"].as_str().expect("a file").to_string(),
                finding["rule"].as_str().expect("a rule").to_string(),
            )
        })
        .collect()
}

#[test]
fn the_text_form_names_each_finding_and_summarizes() {
    let pack = fixture_pack("cases");
    let output = run(&[pack.to_str().unwrap(), "--check"]);
    let text = stdout(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(
        text.contains("error: tests/bad-version.keiko:1: "),
        "a finding is `<severity>: <display> [<rule>]`: {text}"
    );
    assert!(
        text.contains("[keiko.case.version]"),
        "a finding names its rule: {text}"
    );
    assert!(
        text.trim_end().ends_with("check: 5 errors, 0 warnings"),
        "the summary closes the report: {text}"
    );

    let pack = demo_pack();
    let output = run(&[pack.to_str().unwrap(), "--check"]);
    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    assert_eq!(
        stdout(&output).trim(),
        "check: 0 errors, 0 warnings",
        "a clean pack prints the summary only"
    );
}

#[test]
fn two_runs_over_the_same_pack_give_byte_identical_json() {
    for name in [
        "demo",
        "cases",
        "warnings",
        "unloaded",
        "broken-manifest-and-scene",
        "flow-unreachable-scene",
        "flow-unreachable-label",
        "flow-no-exit",
        "missing",
        "repeated",
        "decode",
        "unreferenced",
        "author-voice-unmatched",
        "author-voice-escape",
        "author-lint-kinds",
        "author-lint-pattern",
        "author-rule-invalid",
        "author-unloaded",
        "lang-author-lint",
        "lang-layout-overflow",
        "showcase",
        "ui-no-manifest",
        "ui-version",
        "ui-parse",
        "ui-path-escape",
        "ui-sound-unknown",
        "ui-sound-format",
        "ui-speaker-ok",
        "ui-speaker-invalid",
        "ui-speaker-pace",
        "ui-speaker-token",
        "ui-speaker-blip",
        "ui-speaker-cap",
        "ui-speaker-no-tab",
        "ui-speaker-unmatched",
        "ui-speaker-contrast",
        "ui-speaker-size",
        "ui-voice-blips-missing",
        "ui-voice-blips-ok",
        "ui-reduce-motion-missing",
        "ui-unloaded",
        "stage-no-manifest",
        "stage-parse",
        "stage-version",
        "stage-cap",
        "stage-image-format",
        "stage-path-escape",
        "stage-npc-unknown",
        "stage-background-unknown",
        "stage-position-shared",
        "stage-motion-rest",
        "stage-motion-flash",
        "stage-motion-flash-ambient",
        "stage-fx-unknown",
        "stage-fx-unknown-no-stage",
        "stage-fx-target",
        "stage-fx-target-off-stage",
        "stage-transition-unknown",
    ] {
        let pack = pack(name);
        let first = check_json(&pack);
        let second = check_json(&pack);
        assert_eq!(
            stdout(&first),
            stdout(&second),
            "{name}: two runs are byte-identical"
        );
    }
}

#[test]
fn check_usage_errors_exit_two() {
    let demo = demo_pack();
    let demo = demo.to_str().unwrap();
    for args in [
        vec![demo, "--check", "--take"],
        vec![demo, "--check", "--observe", "opening"],
        vec![demo, "--dev", "--check"],
        vec![demo, "--check", "--keep"],
    ] {
        let output = run(&args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            stderr(&output)
        );
    }
}

/// Rule 2: no window, no sidecar and no credential access. The process runs
/// with a canary config folder and a copy of the demo pack, and neither gains a
/// file.
#[test]
fn a_check_never_reads_or_writes_the_users_files() {
    let dir = tempfile::tempdir().unwrap();
    let canary = dir.path().join("appdata");
    std::fs::create_dir_all(canary.join("unmei")).unwrap();
    std::fs::write(canary.join("unmei/credentials"), "sk-nano-canary\n").unwrap();

    let pack = dir.path().join("demo-pack");
    copy_dir(&demo_pack(), &pack);
    let before = sidecars(&pack);

    let output = Command::new(binary())
        .args([pack.to_str().unwrap(), "--check"])
        .env("APPDATA", &canary)
        .env("XDG_CONFIG_HOME", &canary)
        .env_remove("NANOGPT_API_KEY")
        .output()
        .expect("the binary runs");
    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));

    assert_eq!(
        sidecars(&pack),
        before,
        "the pack's folder gained no sidecar"
    );
    assert_eq!(
        std::fs::read_to_string(canary.join("unmei/credentials")).unwrap(),
        "sk-nano-canary\n",
        "the credential file is untouched"
    );
    let mut canary_entries = std::fs::read_dir(canary.join("unmei"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    canary_entries.sort();
    assert_eq!(
        canary_entries,
        ["credentials"],
        "the config folder is untouched"
    );
}

/// Every sidecar sibling of a pack folder: `<name>.*`.
fn sidecars(pack: &Path) -> Vec<(String, u64)> {
    let parent = pack.parent().unwrap();
    let name = pack.file_name().unwrap().to_string_lossy().into_owned();
    let mut out = Vec::new();
    for entry in std::fs::read_dir(parent).unwrap() {
        let entry = entry.unwrap();
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if file_name.starts_with(&format!("{name}.")) {
            out.push((file_name, entry.metadata().unwrap().len()));
        }
    }
    out.sort();
    out
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Rule 13: a per-speaker contrast or text-size failure is reported at the
/// entry's own field, `speakers.<key>`, in the token file (sounds and speaker
/// style spec §10, §14 rule 13).
#[test]
fn a_speaker_style_failure_is_reported_at_its_tokens_entry() {
    for (name, rule) in [
        ("ui-speaker-contrast", "ui.contrast"),
        ("ui-speaker-size", "ui.text.size"),
    ] {
        let output = check_json(&fixture_pack(name));
        let text = stdout(&output);
        let document: Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("one JSON document: {error}"));
        let findings = document["findings"]
            .as_array()
            .unwrap_or_else(|| panic!("a findings list: {text}"));
        assert_eq!(findings.len(), 1, "{name}: {text}");
        assert_eq!(findings[0]["file"], "ui/tokens.ron", "{name}: {text}");
        assert_eq!(findings[0]["path"], "speakers.ace", "{name}: {text}");
        assert_eq!(findings[0]["rule"], rule, "{name}: {text}");
    }
}

#[test]
fn translation_lint_warnings_point_at_the_translation_key() {
    let output = check_json(&fixture_pack("lang-author-lint"));
    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    let text = stdout(&output);
    let document: Value = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("one JSON document: {error}\n{text}"));
    let warning = document["findings"]
        .as_array()
        .unwrap_or_else(|| panic!("a findings list: {text}"))
        .iter()
        .find(|finding| finding["file"] == "lang/ja/scenes/main.ron")
        .unwrap_or_else(|| panic!("a translation lint finding: {text}"));
    assert_eq!(warning["path"], "say[\"Ace Tanaka\", \"Say okay to me.\"]");
    assert_eq!(warning["rule"], "author.lint.banned");
    assert_eq!(warning["severity"], "warning");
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

/// Stage plugin spec §11's confinement rule at the binary: a link out of
/// `stage/` is `stage.path.escape`, and the stage plugin fails alone while the
/// pack still checks otherwise clean. The fixture pack's own folder is clean,
/// so the link is added to a temp copy; the link target is a valid PNG outside
/// the pack, so a build that read it would report no image finding either.
#[test]
fn a_stage_link_out_of_the_folder_escapes() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("stage-path-escape");
    copy_dir(&fixture_pack("stage-path-escape"), &pack);
    let outside = dir.path().join("outside.png");
    let png = [
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0,
        0, 2, 0, 0, 0, 2, 8, 6, 0, 0, 0, 0, 0, 0, 0,
    ];
    std::fs::write(&outside, png).unwrap();
    let link = pack.join("stage/escaped.png");
    if let Err(error) = symlink(&outside, &link) {
        eprintln!("skipped: the platform refused a symlink: {error}");
        return;
    }

    let output = check_json(&pack);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert_eq!(
        reported(&output),
        [(
            "stage/escaped.png".to_string(),
            "stage.path.escape".to_string()
        )],
        "only the escape is reported, so the file behind it was never read"
    );
}

/// Language-pack spec §8's confinement rule at the binary: a link out of
/// `lang/<tag>/` is `lang.path.escape`, and the language is dropped alone.
#[test]
fn a_lang_link_out_of_its_folder_escapes() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("lang-path-escape");
    copy_dir(&fixture_pack("lang-path-escape"), &pack);
    let bait = dir.path().join("bait.ron");
    std::fs::write(&bait, "(this is not valid ron").unwrap();
    let link = pack.join("lang/ja/scenes/escaped.ron");
    if let Err(error) = symlink(&bait, &link) {
        eprintln!("skipped: the platform refused a symlink: {error}");
        return;
    }

    let output = check_json(&pack);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert_eq!(
        reported(&output),
        [(
            "lang/ja/scenes/escaped.ron".to_string(),
            "lang.path.escape".to_string()
        )],
        "only the escape is reported, so the file behind it was never read"
    );
}

/// Language-pack spec §14 rule 12: the layout-overflow fixture is clean in its
/// source language and fails only when the Japanese translation expands the
/// title's `pack.name` past the 1280×720 frame.
#[test]
fn the_cross_language_layout_fixture_fails_only_in_its_translation() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("lang-layout-overflow");
    copy_dir(&fixture_pack("lang-layout-overflow"), &pack);
    std::fs::remove_dir_all(pack.join("lang")).unwrap();
    let output = check_json(&pack);
    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    assert_eq!(reported(&output), []);

    let overflow = check_json(&fixture_pack("lang-layout-overflow"));
    assert_eq!(overflow.status.code(), Some(1), "{}", stdout(&overflow));
    let text = stdout(&overflow);
    let document: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("one JSON document: {error}"));
    let findings = document["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{text}");
    assert_eq!(findings[0]["file"], "ui/surfaces/title.ron", "{text}");
    assert_eq!(findings[0]["path"], "pack.name", "{text}");
    assert_eq!(findings[0]["rule"], "ui.layout.outside", "{text}");
    assert!(
        findings[0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("1280×720")),
        "{text}"
    );
}

/// Language-pack spec §14 rule 12: the showcase pack's partial Spanish
/// translation is one `lang.partial` warning and no error; its complete
/// Japanese translation adds no finding.
#[test]
fn the_showcase_pack_reports_only_its_partial_language() {
    let output = check_json(&showcase_pack());
    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    let text = stdout(&output);
    let document: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("one JSON document: {error}"));
    assert_eq!(document["errors"], 0, "{text}");
    assert_eq!(document["warnings"], 1, "{text}");
    let findings = document["findings"].as_array().unwrap();
    assert_eq!(findings[0]["file"], "lang/es/lang.ron", "{text}");
    assert_eq!(findings[0]["rule"], "lang.partial", "{text}");
    assert!(
        findings[0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("6/15 entries translated (40%)")),
        "{text}"
    );
}
