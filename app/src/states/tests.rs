//! §12's slate planning, proved on the demo pack and on a pack with no park
//! four of the states need (check and preview spec §13 rule 24).

use super::*;
use std::path::PathBuf;
use unmei_engine::keiko::Pick;
use unmei_engine::StateValue;

/// The repository's demo pack: a say-line, a narration, a choice, a decide
/// point, three gallery cards and every confirmation dialog.
fn demo() -> Pack {
    load(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/demo-pack"))
}

/// A pack whose one scene is all narration and which declares no art.
fn sparse() -> Pack {
    load(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/preview/sparse"))
}

fn load(root: PathBuf) -> Pack {
    unmei_engine::load_pack(&root).expect("the pack loads").pack
}

/// The steps of a state the slate planned a case for.
fn steps(slate: &[Fixture], name: &str) -> Vec<Step> {
    match &find(slate, name).outcome {
        Outcome::Case(case) => case.steps.iter().map(|line| line.step.clone()).collect(),
        Outcome::Unreachable(reason) => panic!("`{name}` is unreachable: {reason}"),
    }
}

fn find<'a>(slate: &'a [Fixture], name: &str) -> &'a Fixture {
    slate
        .iter()
        .find(|fixture| fixture.name == name)
        .unwrap_or_else(|| panic!("the slate holds `{name}`"))
}

/// The demo pack copied beside a one-time legacy save: the slate reads the file
/// beside the pack's root, and the pack's own text is what is in memory already.
fn demo_with_legacy() -> (Pack, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = dir.path().join("demo-pack");
    std::fs::create_dir_all(&root).expect("the pack folder");
    std::fs::write(
        dir.path().join("demo-pack.save.ron"),
        "(
    version: 1,
    state: {},
    scene_id: \"first_meeting\",
    pc: 0,
    wait: None,
    staging: (background: None, sprites: {}, bgm: None),
)",
    )
    .expect("the legacy save");
    let mut pack = demo();
    pack.root = root;
    (pack, dir)
}

/// §12's table in its order. The demo pack reaches every state but the
/// Timeline's confirm, which needs a declared scene order it does not have, and
/// the legacy picker, which needs a legacy save beside the pack.
#[test]
fn the_demo_pack_reaches_every_fixture_state_it_has_a_park_for() {
    let slate = slate(&demo(), &Plan::default());
    let names: Vec<&str> = slate.iter().map(|fixture| fixture.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "title-fresh",
            "title-continue",
            "title-settings",
            "say",
            "narration",
            "choice",
            "decision",
            "scene-end",
            "contents-save",
            "contents-load",
            "contents-timeline",
            "contents-gallery",
            "contents-settings",
            "still",
            "legacy-picker",
            "confirm-overwrite",
            "confirm-load",
            "confirm-reset-audio",
            "confirm-reset-play",
            "confirm-new-game",
            "confirm-quit",
            "confirm-exit-to-title",
            "confirm-clear-key",
            "confirm-timeline-jump",
        ]
    );
    for fixture in &slate {
        if fixture.name == "confirm-timeline-jump" {
            let Outcome::Unreachable(reason) = &fixture.outcome else {
                panic!("the demo pack declares no scene order")
            };
            assert!(reason.contains("no scene order"), "{reason}");
            continue;
        }
        if fixture.name == "legacy-picker" {
            let Outcome::Unreachable(reason) = &fixture.outcome else {
                panic!("the demo pack carries no legacy save")
            };
            assert!(reason.contains("legacy save"), "{reason}");
            continue;
        }
        let Outcome::Case(case) = &fixture.outcome else {
            let Outcome::Unreachable(reason) = &fixture.outcome else {
                unreachable!()
            };
            panic!("`{}` should be reachable: {reason}", fixture.name);
        };
        // Every state asserts the surface it reached, then frames itself.
        assert_eq!(
            case.steps.last().map(|line| line.step.clone()),
            Some(frame(&fixture.name)),
            "{}",
            fixture.name
        );
        assert!(
            case.steps
                .iter()
                .any(|line| matches!(line.step, Step::Expect(_))),
            "`{}` asserts what it reached",
            fixture.name
        );
    }
}

/// The two title states boot on the title, and the one with a live session
/// leaves play through the overlay's own rail so Continue is enabled.
#[test]
fn the_title_states_assert_continues_row() {
    let slate = slate(&demo(), &Plan::default());
    assert_eq!(
        steps(&slate, "title-fresh"),
        [
            Step::Expect(surface("title")),
            Step::Expect(enabled("title.continue", ControlCondition::Disabled)),
            frame("title-fresh"),
        ]
    );
    let continuing = steps(&slate, "title-continue");
    assert_eq!(continuing.first(), Some(&Step::NewGame));
    assert!(continuing.contains(&activate("overlay.exit-to-title")));
    assert_eq!(
        continuing[continuing.len() - 3..].to_vec(),
        vec![
            Step::Expect(surface("title")),
            Step::Expect(enabled("title.continue", ControlCondition::Enabled)),
            frame("title-continue"),
        ]
    );
}

/// The play states walk the pack's own path: the first character's
/// say-line, the first `Narrator` line, the first choice and the first
/// decide point, each from a fresh take.
#[test]
fn a_play_state_walks_the_packs_own_path() {
    let slate = slate(&demo(), &Plan::default());
    assert_eq!(
        steps(&slate, "say"),
        [
            Step::NewGame,
            Step::Advance(1),
            Step::Expect(surface("play")),
            Step::Expect(Expect::Speaker(Some("Ace".to_string()))),
            Step::Expect(Expect::Revealed(true)),
            frame("say"),
        ]
    );
    assert_eq!(
        steps(&slate, "narration"),
        [
            Step::NewGame,
            Step::Expect(surface("play")),
            Step::Expect(Expect::Speaker(Some("Narrator".to_string()))),
            Step::Expect(Expect::Revealed(true)),
            frame("narration"),
        ]
    );
    assert_eq!(
        steps(&slate, "choice"),
        [
            Step::NewGame,
            Step::Advance(2),
            Step::Expect(surface("play")),
            Step::Expect(Expect::Choices(vec![
                "Ask about the letter".to_string(),
                "Stay silent".to_string(),
            ])),
            frame("choice"),
        ]
    );
    assert_eq!(
        steps(&slate, "decision"),
        [
            Step::NewGame,
            Step::Advance(2),
            Step::Pick(Pick::Index(1)),
            Step::Advance(2),
            Step::Expect(surface("play")),
            Step::Expect(Expect::Decision(DecisionState::Pending)),
            frame("decision"),
        ]
    );
    // The `decision-hold` is what parks the point, so the case carries the
    // point it holds (spec §9.2).
    let Outcome::Case(case) = &find(&slate, "decision").outcome else {
        panic!("a case")
    };
    let holds: Vec<&Header> = case
        .headers
        .iter()
        .filter(|line| matches!(line.header, Header::Fault { .. }))
        .map(|line| &line.header)
        .collect();
    assert_eq!(
        holds,
        [&Header::Fault {
            fault: Fault::DecisionHold {
                point: "ace.greet".to_string()
            }
        }]
    );
}

/// A scene end follows the whole path to the script's own end, where no
/// line is parked.
#[test]
fn a_scene_end_walks_past_the_last_park() {
    let slate = slate(&demo(), &Plan::default());
    let steps = steps(&slate, "scene-end");
    assert_eq!(steps.first(), Some(&Step::NewGame));
    assert_eq!(
        steps[steps.len() - 3..].to_vec(),
        vec![
            Step::Expect(surface("play")),
            Step::Expect(Expect::Speaker(None)),
            frame("scene-end"),
        ]
    );
}

/// The `advance` runs are split at the `decide` park: the walk resolves the
/// point synchronously while it plans, but the take's decision task lands a
/// frame or more after the park is reached, so one `advance` across the park
/// loses a tap to the pending point and parks on the line before the end
/// (#324).
#[test]
fn a_scene_end_settles_on_the_decide_point_before_the_lines_after_it() {
    let slate = slate(&demo(), &Plan::default());
    assert_eq!(
        steps(&slate, "scene-end"),
        [
            Step::NewGame,
            Step::Advance(2),
            Step::Pick(Pick::Index(1)),
            Step::Advance(2),
            Step::Advance(4),
            Step::Expect(surface("play")),
            Step::Expect(Expect::Speaker(None)),
            frame("scene-end"),
        ]
    );
}

/// `--state` seeds the walk, so an override that moves a branch moves the
/// steps and rides the take's `start` header.
#[test]
fn a_state_override_seeds_the_take_through_the_start_header() {
    let pack = demo();
    let request = Plan {
        state: vec![(
            "affinity_level".to_string(),
            StateValue::Str("high".to_string()),
        )],
        ..Plan::default()
    };
    let seeded = slate(&pack, &request);
    let Outcome::Case(case) = &find(&seeded, "say").outcome else {
        panic!("a case")
    };
    assert_eq!(case.start_scene(), Some("first_meeting"));
    assert_eq!(case.state_overrides(), [("affinity_level", "\"high\"")]);
    assert!(
        !case.steps.iter().any(|line| line.step == Step::NewGame),
        "a `start` header enters play itself"
    );

    // The second option's path draws one fewer epilogue line, so the
    // request's picks reach the states the walk plans (spec §9.1).
    let advances = |slate: &[Fixture]| {
        steps(slate, "scene-end")
            .iter()
            .map(|step| match step {
                Step::Advance(count) => *count,
                _ => 0,
            })
            .sum::<u32>()
    };
    let default = slate(&pack, &Plan::default());
    let second = slate(
        &pack,
        &Plan {
            picks: vec![2],
            ..Plan::default()
        },
    );
    assert_eq!(advances(&second), advances(&default) - 1);
}

/// The Timeline's one confirm needs a declared scene order and a card the take
/// has read. The sparse pack declares its entry, so the first card raises it;
/// the demo pack declares none, so it is reported instead.
#[test]
fn a_declared_scene_order_gives_the_timeline_confirm_a_card() {
    let planned = slate(&sparse(), &Plan::default());
    assert_eq!(
        steps(&planned, "confirm-timeline-jump"),
        [
            Step::NewGame,
            Step::Menu,
            Step::Press("Tab".to_string()),
            Step::Press("Tab".to_string()),
            Step::Press("Tab".to_string()),
            Step::Press("Tab".to_string()),
            Step::Press("Enter".to_string()),
            activate("timeline.card.1"),
            Step::Expect(surface("confirm")),
            frame("confirm-timeline-jump"),
        ]
    );
    let demo_states = slate(&demo(), &Plan::default());
    let Outcome::Unreachable(reason) = &find(&demo_states, "confirm-timeline-jump").outcome else {
        panic!("the demo pack declares no scene order")
    };
    assert!(reason.contains("no scene order"), "{reason}");
}

/// The title's own Settings door is reached from the boot, and the back control
/// only that door draws is what tells the two Settings states apart.
#[test]
fn the_title_settings_state_opens_the_titles_door() {
    let slate = slate(&demo(), &Plan::default());
    assert_eq!(
        steps(&slate, "title-settings"),
        [
            activate("title.settings"),
            Step::Expect(surface("settings")),
            Step::Expect(enabled("settings.back", ControlCondition::Enabled)),
            frame("title-settings"),
        ]
    );
}

/// A pack carrying a legacy save reaches the import dialog on its Save page.
#[test]
fn a_legacy_save_reaches_the_import_picker() {
    let (pack, _dir) = demo_with_legacy();
    let slate = slate(&pack, &Plan::default());
    assert_eq!(
        steps(&slate, "legacy-picker"),
        [
            Step::NewGame,
            Step::Menu,
            activate("overlay.legacy"),
            Step::Expect(surface("menu")),
            Step::Expect(enabled("legacy.target.1", ControlCondition::Focused)),
            frame("legacy-picker"),
        ]
    );
}

/// Each `contents-<section>` state opens the page at the first say-line and
/// selects its own section with the page's own walk (spec §12). Save is the
/// page's opening section, so every later one is opened by Enter on its rail
/// control. Save and Load share the page's own surface, so their focus is what
/// tells them apart.
#[test]
fn each_contents_state_selects_its_section() {
    let slate = slate(&demo(), &Plan::default());
    let sections = [
        (
            "contents-save",
            0,
            enabled("overlay.slot.1", ControlCondition::Focused),
        ),
        ("contents-load", LOAD_TABS, surface("menu")),
        ("contents-timeline", TIMELINE_TABS, surface("timeline")),
        ("contents-gallery", GALLERY_TABS, surface("gallery")),
        ("contents-settings", SETTINGS_TABS, surface("settings")),
    ];
    for (name, tabs, reached) in sections {
        let steps = steps(&slate, name);
        assert_eq!(steps.first(), Some(&Step::NewGame), "{name} enters play");
        let pressed = steps
            .iter()
            .filter(|step| **step == Step::Press(TAB.to_string()))
            .count();
        assert_eq!(pressed, tabs, "{name} presses Tab to its section");
        assert_eq!(
            steps.contains(&Step::Press(ENTER.to_string())),
            tabs > 0,
            "{name} opens its section with Enter when it has to walk there"
        );
        assert!(
            steps.contains(&Step::Expect(reached)),
            "{name} asserts the surface it opened"
        );
        assert_eq!(steps.last(), Some(&frame(name)), "{name} frames itself");
    }
}

/// A pack with no character say-line, no choice, no decide point and no
/// declared art cannot reach those four states, and says why.
#[test]
fn a_pack_without_a_park_reports_that_state_unreachable() {
    let slate = slate(&sparse(), &Plan::default());
    for name in ["say", "choice", "decision", "still"] {
        let Outcome::Unreachable(reason) = &find(&slate, name).outcome else {
            panic!("`{name}` should be unreachable")
        };
        assert!(!reason.is_empty(), "{name} says why");
    }
    let Outcome::Unreachable(reason) = &find(&slate, "still").outcome else {
        panic!("no gallery card")
    };
    assert!(reason.contains("no gallery art"), "{reason}");
    for name in [
        "title-fresh",
        "title-continue",
        "title-settings",
        "narration",
        "scene-end",
        "contents-save",
        "contents-timeline",
        "contents-settings",
        "confirm-overwrite",
        "confirm-load",
        "confirm-clear-key",
    ] {
        assert!(
            matches!(find(&slate, name).outcome, Outcome::Case(_)),
            "`{name}` needs no park the pack lacks"
        );
    }
}

/// Each `speakers` entry adds one sample-line fixture, named by its key and
/// spokes by the NPC's display name when the key names one (sounds and speaker
/// style spec §10).
#[test]
fn a_plan_with_speakers_adds_one_sample_fixture_per_entry() {
    let plan = Plan {
        speakers: vec!["Ace".to_string(), "Ghost".to_string()],
        ..Plan::default()
    };
    let slate = slate(&demo(), &plan);
    let names: Vec<&str> = slate
        .iter()
        .rev()
        .take(2)
        .map(|fixture| fixture.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(names, ["play-speaker-ghost", "play-speaker-ace"]);
    let ace = find(&slate, "play-speaker-ace");
    let sample = ace.speaker.as_ref().expect("the sample speaker");
    assert_eq!(sample.key, "Ace");
    assert_eq!(sample.speaker, "Ace");
    assert_eq!(
        steps(&slate, "play-speaker-ace").last(),
        Some(&frame("play-speaker-ace"))
    );
    let ghost = find(&slate, "play-speaker-ghost");
    assert_eq!(
        ghost.speaker.as_ref().map(|sample| sample.speaker.as_str()),
        Some("Ghost"),
        "a key with no NPC speaks as its raw text"
    );
}

/// A planned language adds `setting language <tag>` to every reachable
/// fixture case, keeping each case's step lines unchanged.
#[test]
fn a_plan_language_sets_the_language_header_on_every_case() {
    let plan = Plan {
        language: Some("ja".to_string()),
        ..Plan::default()
    };
    let planned = slate(&demo(), &plan);
    let plain = slate(&demo(), &Plan::default());
    for (fixture, plain_fixture) in planned.iter().zip(&plain) {
        let (Outcome::Case(with), Outcome::Case(without)) =
            (&fixture.outcome, &plain_fixture.outcome)
        else {
            continue;
        };
        assert_eq!(
            with.headers.first().map(|line| (&line.header, line.line)),
            Some((
                &Header::Setting {
                    key: "language".to_string(),
                    value: "ja".to_string(),
                },
                2
            )),
            "{}",
            fixture.name
        );
        let with_header_lines: Vec<_> = with.headers[1..].iter().map(|line| line.line).collect();
        let plain_header_lines: Vec<_> = without.headers.iter().map(|line| line.line + 1).collect();
        assert_eq!(with_header_lines, plain_header_lines, "{}", fixture.name);
        let with_step_lines: Vec<_> = with.steps.iter().map(|line| line.line).collect();
        let plain_step_lines: Vec<_> = without.steps.iter().map(|line| line.line + 1).collect();
        assert_eq!(with_step_lines, plain_step_lines, "{}", fixture.name);
        let with_steps: Vec<Step> = with.steps.iter().map(|line| line.step.clone()).collect();
        let plain_steps: Vec<Step> = without.steps.iter().map(|line| line.step.clone()).collect();
        assert_eq!(with_steps, plain_steps, "{}", fixture.name);
    }
}
