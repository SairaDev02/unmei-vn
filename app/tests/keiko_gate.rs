//! The Keiko gate: the built binary runs the demo pack's cases on every push
//! (spec §14), plus the binary-level rules that need a real process — usage
//! errors, isolation, determinism, invalid cases and sandbox cleanup.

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

/// A pack that breaks one family of rules, shared with the check gate.
fn fixture_pack(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/check")
        .join(name)
        .canonicalize()
        .unwrap_or_else(|error| panic!("fixture pack `{name}` exists: {error}"))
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

/// The gate: the demo pack's cases pass under the built binary.
#[test]
fn the_demo_packs_cases_pass() {
    let pack = demo_pack();
    let output = run(&[pack.to_str().unwrap(), "--take"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&output),
        stderr(&output)
    );
    assert!(
        stdout(&output).contains("PASS opening"),
        "{}",
        stdout(&output)
    );
}

/// UI plugin spec §10: every Keiko mode says once per run which look it drew. A
/// walk over a pack whose plugin failed would otherwise look clean while it
/// tested the reference plugin rather than the pack's own tree.
#[test]
fn every_keiko_mode_reports_a_dropped_look() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("broken-look");
    copy_dir(&demo_pack(), &pack);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/preview/failed-look/ui"),
        &pack.join("ui"),
    );
    std::fs::create_dir_all(pack.join("tests")).unwrap();
    std::fs::write(
        pack.join("tests/zz-draws.keiko"),
        "keiko 1

expect surface title
frame title
activate title.settings
expect surface settings
frame settings
",
    )
    .unwrap();
    let pack = pack.to_str().unwrap().to_string();

    for (mode, rest) in [
        ("--observe", vec!["zz-draws"]),
        ("--explore", vec!["--budget", "20"]),
        ("--explore", vec!["--menus", "--budget", "30"]),
        ("--step", vec!["zz-stepped", "expect surface title"]),
    ] {
        let mut args = vec![pack.as_str(), mode];
        args.extend(rest.iter().copied());
        let output = run(&args);
        let text = stdout(&output);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{mode} {rest:?} over a dropped look:
{text}
{}",
            stderr(&output)
        );
        assert!(
            text.starts_with("plugin: the pack's look failed to load"),
            "{mode} {rest:?} says which look it drew:
{text}"
        );
        assert_eq!(
            text.matches("plugin:").count(),
            1,
            "{mode} {rest:?} reports once per run:
{text}"
        );
        assert!(
            text.contains("ui.layout.outside"),
            "{mode} {rest:?} names the rule:
{text}"
        );

        let mut json_args = args.clone();
        json_args.extend(["--format", "json"]);
        let document: serde_json::Value =
            serde_json::from_slice(&run(&json_args).stdout).expect("one document");
        assert_eq!(
            document["plugin"][0]["rule"], "ui.layout.outside",
            "{mode} {rest:?} carries the plugin array: {document}"
        );
    }
}

/// UI plugin spec §15 rule 17: a pack whose plugin failed still plays and its
/// cases pass, because every take draws the look the player draws — the
/// reference plugin — and the run says so once, naming the rule. A drawing case
/// is the one that can tell: over the pack's own tree its title control sits at
/// x 1404 and the drawn check fails (that is `cfc9083`'s behaviour).
#[test]
fn a_pack_whose_plugin_failed_still_passes_its_drawing_cases() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("broken-look");
    copy_dir(&demo_pack(), &pack);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/preview/failed-look/ui"),
        &pack.join("ui"),
    );
    std::fs::create_dir_all(pack.join("tests")).unwrap();
    std::fs::write(
        pack.join("tests/zz-draws.keiko"),
        "keiko 1

expect surface title
frame title
activate title.settings
expect surface settings
frame settings
",
    )
    .unwrap();

    let output = run(&[pack.to_str().unwrap(), "--take"]);
    let text = stdout(&output);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:
{text}
stderr:
{}",
        stderr(&output)
    );
    assert!(text.contains("PASS zz-draws"), "{text}");
    assert!(text.contains("PASS opening"), "{text}");
    assert!(
        text.starts_with(
            "plugin: the pack's look failed to load, so every take draws the reference plugin
"
        ),
        "the run says which look it drew, once:
{text}"
    );
    assert_eq!(
        text.matches("plugin:").count(),
        1,
        "reported once per run, not once per case:
{text}"
    );
    assert!(
        text.contains("ui.layout.outside"),
        "the report names the rule:
{text}"
    );
    assert!(
        dir.path()
            .join("broken-look.keiko/frames/zz-draws/1-title.png")
            .exists(),
        "the drawing case wrote its title frame"
    );

    let json = run(&[
        pack.to_str().unwrap(),
        "--take",
        "zz-draws",
        "--format",
        "json",
    ]);
    let document: serde_json::Value = serde_json::from_slice(&json.stdout).expect("one document");
    assert_eq!(document["takes"][0]["result"], "pass", "{document}");
    let plugin = document["plugin"].as_array().expect("a plugin array");
    assert_eq!(plugin.len(), 1, "{document}");
    assert_eq!(plugin[0]["rule"], "ui.layout.outside", "{document}");
}

// Spec §15 rule 1: the launch grammar

#[test]
fn keiko_usage_errors_exit_two_before_startup() {
    let pack = demo_pack();
    let pack = pack.to_str().unwrap();
    for args in [
        vec![pack, "--take", "--observe", "opening"],
        vec![pack, "--observe", "opening", "--live"],
        vec![pack, "--take", "--budget", "5"],
        vec![pack, "--dev", "--take"],
        vec![pack, "--step", "opening"],
        vec![pack, "--take", "Bad"],
        vec![pack, "--keep"],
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

// Spec §15 rule 2: a take never touches the user's files

#[test]
fn a_take_never_reads_or_writes_the_users_files() {
    let dir = tempfile::tempdir().unwrap();
    let canary = dir.path().join("appdata");
    std::fs::create_dir_all(canary.join("unmei")).unwrap();
    std::fs::write(canary.join("unmei/credentials"), "sk-nano-canary\n").unwrap();

    // A copy of the demo pack, so the original's sidecars are not the subject.
    let pack = dir.path().join("demo-pack");
    copy_dir(&demo_pack(), &pack);
    let before = sidecars(&dir.path().join("demo-pack"));

    let output = Command::new(binary())
        .args([pack.to_str().unwrap(), "--take"])
        .env("APPDATA", &canary)
        .env("XDG_CONFIG_HOME", &canary)
        .env_remove("NANOGPT_API_KEY")
        .output()
        .expect("the binary runs");
    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));

    assert_eq!(
        sidecars(&pack),
        before,
        "the real pack's folder gained no sidecar"
    );
    assert_eq!(
        std::fs::read_to_string(canary.join("unmei/credentials")).unwrap(),
        "sk-nano-canary\n",
        "the credential file is untouched"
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

// Spec §15 rules 3 and 4: version, header order and references

fn case_pack(dir: &Path, case: &str) -> PathBuf {
    let pack = dir.join(format!("pack-{}", case.len()));
    copy_dir(&demo_pack(), &pack);
    std::fs::create_dir_all(pack.join("tests")).unwrap();
    std::fs::write(pack.join("tests/bad.keiko"), case).unwrap();
    pack
}

#[test]
fn a_bad_version_fails_with_its_rule_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    for case in [
        "",
        "keiko 2\nnew-game\n",
        "keiko x\nnew-game\n",
        "new-game\n",
    ] {
        let pack = case_pack(dir.path(), case);
        let output = run(&[pack.to_str().unwrap(), "--take", "bad"]);
        assert_eq!(output.status.code(), Some(1), "{case:?}");
        assert!(
            stdout(&output).contains("keiko.case.version"),
            "{case:?}: {}",
            stdout(&output)
        );
    }
}

#[test]
fn a_header_after_a_step_fails_with_header_order() {
    let dir = tempfile::tempdir().unwrap();
    let pack = case_pack(dir.path(), "keiko 1\nnew-game\ndev\n");
    let output = run(&[pack.to_str().unwrap(), "--take", "bad"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output).contains("keiko.case.header-order"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn an_unknown_reference_fails_before_a_take() {
    let dir = tempfile::tempdir().unwrap();
    for (case, rule) in [
        (
            "keiko 1\ndecide nobody.greet cold\nnew-game\n",
            "keiko.case.reference",
        ),
        ("keiko 1\nstart nowhere\nnew-game\n", "keiko.case.reference"),
        (
            "keiko 1\nsetting play.nope 1\nnew-game\n",
            "keiko.case.reference",
        ),
        (
            "keiko 1\nactivate title.nope\nnew-game\n",
            "keiko.case.reference",
        ),
        ("keiko 1\npress KeyZ\nnew-game\n", "keiko.case.syntax"),
    ] {
        let pack = case_pack(dir.path(), case);
        let output = run(&[pack.to_str().unwrap(), "--take", "bad"]);
        assert_eq!(output.status.code(), Some(1), "{case:?}");
        assert!(
            stdout(&output).contains(rule),
            "{case:?}: {}",
            stdout(&output)
        );
    }
}

// Spec §15 rule 5: determinism

#[test]
fn the_same_case_run_twice_is_byte_identical() {
    let pack = demo_pack();
    let first = run(&[pack.to_str().unwrap(), "--take", "--format", "json"]);
    let second = run(&[pack.to_str().unwrap(), "--take", "--format", "json"]);
    assert_eq!(first.status.code(), Some(0));
    assert_eq!(second.status.code(), Some(0));
    assert_eq!(stdout(&first), stdout(&second));
}

// Spec §15 rule 22: the sandbox is cleaned up

#[test]
fn a_take_leaves_no_sandbox_unless_kept() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("demo-pack");
    copy_dir(&demo_pack(), &pack);
    // A private temp root for the child, so a parallel test's take cannot show
    // up in this test's inventory.
    let temp = dir.path().join("temp");
    std::fs::create_dir_all(&temp).unwrap();

    let output = Command::new(binary())
        .args([pack.to_str().unwrap(), "--take"])
        .env("TEMP", &temp)
        .env("TMP", &temp)
        .env("TMPDIR", &temp)
        .output()
        .expect("the binary runs");
    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    assert_eq!(
        sandboxes(&temp),
        Vec::<PathBuf>::new(),
        "no sandbox folder is left behind"
    );

    let output = Command::new(binary())
        .args([pack.to_str().unwrap(), "--take", "--keep"])
        .env("TEMP", &temp)
        .env("TMP", &temp)
        .env("TMPDIR", &temp)
        .output()
        .expect("the binary runs");
    assert_eq!(output.status.code(), Some(0));
    let kept = sandboxes(&temp);
    assert_eq!(kept.len(), 1, "exactly one kept take folder: {kept:?}");
    let take = kept[0].join("take-1");
    assert!(take.exists(), "the kept folder holds the take: {take:?}");
    assert!(
        stdout(&output).contains(&take.display().to_string()),
        "a kept take prints its path: {}",
        stdout(&output)
    );
}

fn sandboxes(temp: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(temp) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("unmei-keiko-") {
            out.push(entry.path());
        }
    }
    out.sort();
    out
}

/// The gate's menu walk (spec §14, §15 rule 47): `--explore --menus` over the
/// demo pack and every fixture pack saves no finding. Each walk runs over a
/// copy, so a finding could never land in the repository's packs. `WGPU_BACKEND`
/// names no backend, so the walks find no fallback adapter and do not draw: the
/// drawn walk is the `drawn-menu-walk` CI job's, which has its own time budget.
#[test]
fn the_menu_walk_finds_nothing_in_the_demo_or_any_fixture_pack() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/keiko");
    let mut packs = vec![("demo", demo_pack())];
    for name in ["b", "d", "e", "g", "l"] {
        packs.push((name, fixtures.join(name)));
    }
    let dir = tempfile::tempdir().unwrap();
    let copies: Vec<(&str, PathBuf)> = packs
        .into_iter()
        .map(|(name, source)| {
            let pack = dir.path().join(name);
            copy_dir(&source, &pack);
            let _ = std::fs::remove_dir_all(pack.join("tests"));
            (name, pack)
        })
        .collect();
    let outputs: Vec<(&str, Output)> = std::thread::scope(|scope| {
        let walks: Vec<_> = copies
            .iter()
            .map(|(name, pack)| {
                scope.spawn(move || {
                    let args = [
                        pack.to_str().unwrap(),
                        "--explore",
                        "--menus",
                        "--budget",
                        "10000",
                    ];
                    let output = Command::new(binary())
                        .args(args)
                        .env("WGPU_BACKEND", "none")
                        .output()
                        .expect("the binary runs");
                    (*name, output)
                })
            })
            .collect();
        walks
            .into_iter()
            .map(|walk| walk.join().expect("the walk ran"))
            .collect()
    });
    for (name, output) in outputs {
        assert_eq!(
            output.status.code(),
            Some(0),
            "pack `{name}`:
{}
{}",
            stdout(&output),
            stderr(&output)
        );
    }
}

/// Authoring-profile spec §11 rule 15: a pack's boot and a take never read
/// `author/`. The check is the one mode that reports the profile, so a pack
/// whose profile cannot be parsed still boots and plays its case.
#[test]
fn a_pack_whose_author_profile_is_invalid_still_boots_and_takes() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("invalid-profile");
    copy_dir(&fixture_pack("author-parse"), &pack);

    let output = run(&[pack.to_str().unwrap(), "--take"]);
    let text = stdout(&output);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{text}\nstderr:\n{}",
        stderr(&output)
    );
    assert!(text.contains("PASS opening"), "{text}");
    assert!(
        !text.contains("author."),
        "a take never reads the profile: {text}"
    );
}
