use std::path::{Path, PathBuf};

use bevy::prelude::Text;
use unmei_engine::keiko::{parse_case, Case};
use unmei_engine::{load_pack, Pack};

use super::Session;
use crate::keiko::take::request::TakeRequest;
use crate::language::PackLanguages;
use crate::menu::{MenuState, MenuView};
use crate::settings::SettingsState;

const JA_LANG: &str = r#"(
    format_version: 1,
    name: "日本語",
    pack_name: "運命デモ",
    tagline: "短い物語",
    speakers: { "ace": "エース" },
    copy: { "play.deciding": "{npc}は考えている…" },
)
"#;

const JA_FIRST: &str = r#"(
    say: {
        ("Narrator", "Morning light. A folded letter on the ground, half under a shoe."): "朝の光。手紙が落ちている。",
        ("Ace", "You're not from around here, are you?"): "ここらじゃ見ない顔だね？",
        ("Ace", "A letter? Ah... you saw that."): "手紙？ああ…見たんだ。",
    },
    choices: {
        "Ask about the letter": "手紙について聞く",
        "Stay silent": "黙っている",
    },
)
"#;

const JA_REUNION: &str = r#"(
    say: {
        ("Narrator", "The gate again, hours later. She's still there."): "再び門の前。彼女はまだいる。",
        ("Ace", "Oh. It's you."): "ああ、あんたか。",
        ("Narrator", "Ace watches you approach, unreadable."): "エースは無表情で見つめている。",
    },
)
"#;

fn language_pack() -> (tempfile::TempDir, PathBuf, Pack) {
    let dir = crate::tests::temp_pack();
    let root = dir.path().join("pack");
    let ja = root.join("lang/ja");
    std::fs::create_dir_all(ja.join("scenes")).unwrap();
    std::fs::write(ja.join("lang.ron"), JA_LANG).unwrap();
    std::fs::write(ja.join("scenes/first_meeting.ron"), JA_FIRST).unwrap();
    std::fs::write(ja.join("scenes/reunion.ron"), JA_REUNION).unwrap();
    let loaded = load_pack(&root).expect("the language pack loads");
    (dir, root, loaded.pack)
}

fn request<'a>(case: &'a Case, pack: &'a Pack, root: &'a Path) -> TakeRequest<'a> {
    TakeRequest {
        case,
        case_file: "tests/language.keiko".to_string(),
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
    }
}

fn run_case(case_text: &str) -> (tempfile::TempDir, Session, PathBuf) {
    let (dir, root, pack) = language_pack();
    let case = parse_case("tests/language.keiko", case_text).expect("the case parses");
    let mut session = Session::new();
    let result = session.run(request(&case, &pack, &root));
    assert!(
        result.outcome.is_ok(),
        "the case passes: {:?}",
        result.outcome
    );
    (dir, session, root)
}

#[test]
fn keiko_setting_language_boots_and_plays_in_the_requested_language() {
    let (_dir, mut session, _root) = run_case(
        "keiko 1\nsetting language ja\nsetting play.text_speed 0\nnew-game\nexpect line \"朝の光。手紙が落ちている。\"\nexpect speaker \"Narrator\"\nadvance\nexpect speaker \"エース\"\nexpect line \"ここらじゃ見ない顔だね？\"\nadvance\nexpect choices \"手紙について聞く\" \"黙っている\"\n",
    );
    let live = session.apps.values_mut().next().expect("one player start");
    let languages = live.app.world().resource::<PackLanguages>();
    assert_eq!(languages.active_tag(), "ja");
    assert_eq!(
        live.app
            .world()
            .resource::<SettingsState>()
            .language()
            .map(str::to_string),
        Some("ja".to_string())
    );
}

#[test]
fn keiko_live_switch_rerenders_play_and_the_whole_backlog() {
    let (_dir, mut session, root) = run_case(
        "keiko 1\nsetting play.text_speed 0\nnew-game\nexpect line \"Morning light. A folded letter on the ground, half under a shoe.\"\nadvance\nadvance\nexpect choices \"Ask about the letter\" \"Stay silent\"\nmenu\nactivate overlay.settings\nactivate settings.language\npress ArrowRight\npress Escape\npress Escape\nexpect choices \"手紙について聞く\" \"黙っている\"\npick \"Stay silent\"\nexpect line \"...Fine, don't talk. See if I care.\"\nadvance\nexpect line \"再び門の前。彼女はまだいる。\"\nmenu\nactivate contents.section.backlog\n",
    );
    let live = session.apps.values_mut().next().expect("one player start");
    assert_eq!(
        live.app.world().resource::<PackLanguages>().active_tag(),
        "ja"
    );
    let texts: Vec<String> = live
        .app
        .world()
        .iter_entities()
        .filter_map(|entity| entity.get::<Text>().map(|text| text.0.clone()))
        .collect();
    for wanted in [
        "朝の光。手紙が落ちている。",
        "→ 黙っている",
        "...Fine, don't talk. See if I care.",
        "再び門の前。彼女はまだいる。",
    ] {
        assert!(
            texts.iter().any(|text| text == wanted),
            "the open Backlog renders `{wanted}`: {texts:?}"
        );
    }
    assert!(
        live.app
            .world()
            .resource::<crate::backlog::BacklogState>()
            .len()
            >= 4,
        "the history kept its source-keyed entries"
    );
    assert!(root.join("tests").is_dir());
}

#[test]
fn keiko_observes_and_locates_the_language_control_only_when_translations_exist() {
    assert!(
        crate::keiko::render::available(),
        "this rule needs the software rasterizer"
    );
    let case = parse_case(
        "tests/language.keiko",
        "keiko 1\n\nactivate title.settings\nframe\n",
    )
    .expect("the case parses");

    let (_dir, root, pack) = language_pack();
    let mut session = Session::new();
    let result = session.run(request(&case, &pack, &root));
    assert!(result.outcome.is_ok(), "{:?}", result.outcome);
    let live = session.apps.values_mut().next().expect("one player start");
    assert_eq!(
        live.app.world().resource::<MenuState>().view,
        MenuView::Settings
    );
    let controls = crate::keiko::controls::observe_controls(live.app.world_mut());
    let language = controls
        .iter()
        .find(|control| control.id == "settings.language")
        .unwrap_or_else(|| panic!("multi-language pack observes settings.language: {controls:?}"));
    assert_eq!(language.label, "Language");
    let located = crate::keiko::render::control_node(live.app.world_mut(), "settings.language")
        .expect("multi-language pack locates settings.language");
    assert!(
        located.width() > 0.0 && located.height() > 0.0,
        "{located:?}"
    );
    let auto = crate::keiko::render::control_node(live.app.world_mut(), "settings.auto")
        .expect("settings.auto locates");
    assert_eq!(
        located.height(),
        auto.height(),
        "the Language row matches the Auto pill height"
    );

    let single_dir = crate::tests::temp_pack();
    let single_root = single_dir.path().join("pack");
    let single = load_pack(&single_root)
        .expect("single-language pack loads")
        .pack;
    let mut single_session = Session::new();
    let result = single_session.run(request(&case, &single, &single_root));
    assert!(result.outcome.is_ok(), "{:?}", result.outcome);
    let live = single_session
        .apps
        .values_mut()
        .next()
        .expect("one player start");
    assert_eq!(
        live.app.world().resource::<MenuState>().view,
        MenuView::Settings
    );
    let controls = crate::keiko::controls::observe_controls(live.app.world_mut());
    assert!(
        controls
            .iter()
            .all(|control| control.id != "settings.language"),
        "single-language pack omits settings.language: {controls:?}"
    );
    assert!(
        crate::keiko::render::control_node(live.app.world_mut(), "settings.language").is_err(),
        "single-language pack has no locatable Language control"
    );
}

#[test]
fn keiko_setting_language_passes_static_validation() {
    let (_dir, root, pack) = language_pack();
    let case = parse_case(
        "tests/language.keiko",
        "keiko 1\nsetting language ja\nnew-game\n",
    )
    .expect("the case parses");
    let findings = crate::keiko::validate_case(&root, &pack, &case, "tests/language.keiko");
    assert!(findings.is_empty(), "{findings:?}");
    let bad = parse_case("tests/language.keiko", "keiko 1\nsetting language\n").is_err();
    assert!(bad, "the key needs a value");
}
