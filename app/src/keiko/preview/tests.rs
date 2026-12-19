use super::*;
use crate::keiko::take::{self, TakeRequest};
use unmei_engine::keiko::Step;

#[test]
fn parse_state_reads_the_state_ron_form() {
    assert_eq!(parse_state("1"), Some(StateValue::Num(1.0)));
    assert_eq!(parse_state("true"), Some(StateValue::Bool(true)));
    assert_eq!(
        parse_state("\"high\""),
        Some(StateValue::Str("high".to_string()))
    );
    assert_eq!(parse_state("high"), None);
}

/// A scene whose loop parks only while `met_ace` holds: with the declared
/// `false` it spins, a cycle pack load cannot see because it passes through
/// an `if`.
const SPINNING_SCENE: &str = "A: entry.\nlabel top\nif met_ace\nA: met.\nendif\njump top\n";

fn spinning_pack() -> (tempfile::TempDir, Pack) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = dir.path().join("spin");
    std::fs::create_dir_all(root.join("scenes")).unwrap();
    std::fs::create_dir_all(root.join("npcs")).unwrap();
    std::fs::write(root.join("pack.ron"), "(name: \"spin\", entry: \"a\")").unwrap();
    std::fs::write(root.join("state.ron"), "(met_ace: false,)").unwrap();
    std::fs::write(root.join("scenes/a.unmei"), SPINNING_SCENE).unwrap();
    let loaded = unmei_engine::load_pack(&root).expect("the pack loads");
    (dir, loaded.pack)
}

/// Two options that land on different say-lines, so a settled line names
/// which option the replay took.
const CHOICE_SCENE: &str = "Narrator: entry.
choice
  \"Left\" -> left
  \"Right\" -> right
end
label left
Narrator: the left line.
jump done
label right
Narrator: the right line.
label done
Narrator: done.
";

/// Lines 7 and 10 are the two options' say-lines.
const LEFT_LINE: u32 = 7;
const RIGHT_LINE: u32 = 10;

fn choice_pack() -> (tempfile::TempDir, std::path::PathBuf, Pack) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = dir.path().join("pick");
    std::fs::create_dir_all(root.join("scenes")).unwrap();
    std::fs::create_dir_all(root.join("npcs")).unwrap();
    std::fs::write(root.join("pack.ron"), "(name: \"pick\", entry: \"a\")").unwrap();
    std::fs::write(root.join("state.ron"), "(met: false,)").unwrap();
    std::fs::write(root.join("scenes/a.unmei"), CHOICE_SCENE).unwrap();
    let loaded = unmei_engine::load_pack(&root).expect("the pack loads");
    (dir, root, loaded.pack)
}

/// The steps the replay generates settle at the line the request names. The
/// `frame` step is dropped so this stays a unit test with no rasterizer; the
/// binary gate proves the frame itself.
fn settled_line(pack: &Pack, root: &std::path::Path, request: &PreviewRequest) -> u32 {
    let mut case = build_case(pack, request).expect("the replay reaches the line");
    case.steps
        .retain(|line| !matches!(line.step, Step::Frame(_)));
    let result = take::run(TakeRequest {
        case: &case,
        case_file: "preview".to_string(),
        original_pack: root,
        pack,
        take_index: 1,
        keep: false,
        live: None,
        frames: None,
        draw: false,
        reference_look: false,
        layout: false,
        sample: None,
        stage_background: None,
        stage_positions: None,
    });
    assert_eq!(result.outcome, Ok(()), "{:?}", result.outcome);
    result.observation.line.expect("a parked line")
}

/// `--pick` decides which option the replay takes, and a line the picks
/// cannot reach is a reference finding (spec §9.1, §13 rule 23).
#[test]
fn the_picks_select_the_branch_the_replay_takes() {
    let (_dir, root, pack) = choice_pack();
    let second = PreviewRequest {
        at: Some(("a".to_string(), RIGHT_LINE)),
        picks: vec![2],
        ..PreviewRequest::default()
    };
    assert_eq!(settled_line(&pack, &root, &second), RIGHT_LINE);

    let first = PreviewRequest {
        at: Some(("a".to_string(), LEFT_LINE)),
        ..PreviewRequest::default()
    };
    assert_eq!(settled_line(&pack, &root, &first), LEFT_LINE);

    let unreachable = PreviewRequest {
        at: Some(("a".to_string(), LEFT_LINE)),
        picks: vec![2],
        ..PreviewRequest::default()
    };
    let error = build_case(&pack, &unreachable).expect_err("the pick cannot reach it");
    assert_eq!(
        error.rule,
        unmei_engine::keiko::rules::CASE_REFERENCE,
        "{error:?}"
    );
    assert!(
        error.message.contains("reaches no park at line 7"),
        "{error:?}"
    );
}

#[test]
fn a_pick_outside_the_choices_range_is_a_reference_finding_naming_it() {
    let (_dir, _root, pack) = choice_pack();
    for pick in [0, 3, 12] {
        let request = PreviewRequest {
            at: Some(("a".to_string(), LEFT_LINE)),
            picks: vec![pick],
            ..PreviewRequest::default()
        };
        let error = build_case(&pack, &request).expect_err("the pick is out of range");
        assert_eq!(
            error.rule,
            unmei_engine::keiko::rules::CASE_REFERENCE,
            "{error:?}"
        );
        assert!(
            error.message.contains(&format!("--pick {pick}")),
            "{error:?}"
        );
        assert!(error.message.contains("2 options"), "{error:?}");
    }
}

#[test]
fn a_pick_above_nine_is_refused_even_when_the_choice_has_more_options() {
    let options: String = (1..=10).map(|n| format!("  \"O{n}\" -> end\n")).collect();
    let scene = format!("Narrator: entry.\nchoice\n{options}end\nlabel end\nNarrator: done.\n");
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = dir.path().join("wide");
    std::fs::create_dir_all(root.join("scenes")).unwrap();
    std::fs::create_dir_all(root.join("npcs")).unwrap();
    std::fs::write(root.join("pack.ron"), "(name: \"wide\", entry: \"a\")").unwrap();
    std::fs::write(root.join("state.ron"), "(met: false,)").unwrap();
    std::fs::write(root.join("scenes/a.unmei"), scene).unwrap();
    let pack = unmei_engine::load_pack(&root).expect("the pack loads").pack;
    let request = PreviewRequest {
        scene: Some("a".to_string()),
        picks: vec![10],
        ..PreviewRequest::default()
    };
    let error = build_case(&pack, &request).expect_err("a pick step takes 1 to 9");
    assert_eq!(
        error.rule,
        unmei_engine::keiko::rules::CASE_REFERENCE,
        "{error:?}"
    );
    assert!(error.message.contains("--pick 10"), "{error:?}");
    assert!(error.message.contains("10 options"), "{error:?}");
}

/// The replay stops on the runner's wait-free cycle. It must report why in
/// the preview's own finding shape, not return a silently shortened case.
#[test]
fn a_replay_that_closes_a_wait_free_cycle_reports_the_runner_error() {
    let (_dir, pack) = spinning_pack();
    let request = PreviewRequest {
        at: Some(("a".to_string(), 5)),
        ..PreviewRequest::default()
    };
    let error = build_case(&pack, &request).expect_err("the replay cannot reach line 5");
    assert_eq!(
        error.rule,
        unmei_engine::keiko::rules::DEFENSIVE,
        "{error:?}"
    );
    assert!(
        error
            .message
            .contains("closes a cycle that reaches no say-line"),
        "{error:?}"
    );
    assert!(
        error.message.contains("`jump top` in scene `a`"),
        "{error:?}"
    );
}

/// A scene whose say-line loops back to itself never leaves the scene, so
/// the walk stops with the defensive rule rather than hand back a case
/// holding ten thousand frames.
#[test]
fn a_scene_that_never_ends_reports_the_defensive_rule() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = dir.path().join("loop");
    std::fs::create_dir_all(root.join("scenes")).unwrap();
    std::fs::create_dir_all(root.join("npcs")).unwrap();
    std::fs::write(root.join("pack.ron"), "(name: \"loop\", entry: \"a\")").unwrap();
    std::fs::write(root.join("state.ron"), "(met: false,)").unwrap();
    std::fs::write(
        root.join("scenes/a.unmei"),
        "label top\nNarrator: again.\njump top\n",
    )
    .unwrap();
    let loaded = unmei_engine::load_pack(&root).expect("the pack loads");
    let request = PreviewRequest {
        scene: Some("a".to_string()),
        ..PreviewRequest::default()
    };
    let error = build_case(&loaded.pack, &request).expect_err("the scene never ends");
    assert_eq!(
        error.rule,
        unmei_engine::keiko::rules::DEFENSIVE,
        "{error:?}"
    );
    assert!(
        error.message.contains("did not end within 10000 parks"),
        "{error:?}"
    );
}

/// A decision point whose NPC the pack no longer declares has no fallback to
/// land on. The replay must report that, with a line or a whole scene.
#[test]
fn a_replay_that_cannot_land_a_decision_reports_why() {
    let mut pack = unmei_engine::load_pack(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/demo-pack"),
    )
    .expect("the pack loads")
    .pack;
    pack.npcs.remove("ace");
    let requests = [
        PreviewRequest {
            at: Some(("reunion".to_string(), 24)),
            ..PreviewRequest::default()
        },
        PreviewRequest {
            scene: Some("reunion".to_string()),
            ..PreviewRequest::default()
        },
    ];
    for request in requests {
        let error = build_case(&pack, &request).expect_err("the decision cannot land");
        assert_eq!(
            error.rule,
            unmei_engine::keiko::rules::DEFENSIVE,
            "{error:?}"
        );
        assert!(
            error
                .message
                .contains("`ace.greet` has no fallback to land"),
            "{error:?}"
        );
    }
}

/// A request for a language carries `setting language <tag>` in the generated
/// case, and a source-language request carries no language header.
#[test]
fn a_requested_language_is_a_setting_header_on_the_generated_case() {
    let (_dir, _root, pack) = choice_pack();
    let translated = PreviewRequest {
        at: Some(("a".to_string(), LEFT_LINE)),
        language: Some("ja".to_string()),
        ..PreviewRequest::default()
    };
    let case = build_case(&pack, &translated).expect("the case builds");
    assert_eq!(
        case.headers.first().map(|line| &line.header),
        Some(&unmei_engine::keiko::Header::Setting {
            key: "language".to_string(),
            value: "ja".to_string(),
        })
    );

    let source = PreviewRequest {
        at: Some(("a".to_string(), LEFT_LINE)),
        ..PreviewRequest::default()
    };
    let case = build_case(&pack, &source).expect("the case builds");
    assert!(case.headers.iter().all(|line| !matches!(
        &line.header,
        unmei_engine::keiko::Header::Setting { key, .. } if key == "language"
    )));
}
