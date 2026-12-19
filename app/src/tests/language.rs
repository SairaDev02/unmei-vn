use super::*;
use crate::language::{LanguageCatalog, PackLanguages};
use crate::presentation::settings_view::SettingsLabelKind;
use std::collections::BTreeMap;

fn add_language(root: &Path, tag: &str, lang_ron: &str, scenes: &[(&str, &str)]) {
    let lang = root.join("lang").join(tag);
    std::fs::create_dir_all(lang.join("scenes")).unwrap();
    std::fs::write(lang.join("lang.ron"), lang_ron).unwrap();
    for (scene, body) in scenes {
        std::fs::write(lang.join(format!("scenes/{scene}.ron")), body).unwrap();
    }
}

const JA_LANG: &str = r#"(
    format_version: 1,
    name: "日本語",
    pack_name: "運命デモ",
    tagline: "短い物語",
    speakers: { "ace": "エース" },
    values: { "mood": { "cold": "冷たい" } },
    copy: { "play.deciding": "{npc}は考えている…" },
)
"#;

const JA_FIRST: &str = r#"(
    say: {
        ("Narrator", "Morning light. A folded letter on the ground, half under a shoe."): "朝の光。手紙が落ちている。",
        ("Ace", "You're not from around here, are you?"): "ここらじゃ見ない顔だね？",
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

fn ja_demo_pack() -> tempfile::TempDir {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    add_language(
        &root,
        "ja",
        JA_LANG,
        &[("first_meeting", JA_FIRST), ("reunion", JA_REUNION)],
    );
    pack
}

fn control_entity(app: &App, action: MenuAction) -> Entity {
    app.world()
        .iter_entities()
        .find_map(|entity| {
            (entity.get::<MenuAction>() == Some(&action) && entity.get::<Button>().is_some())
                .then_some(entity.id())
        })
        .expect("the control exists")
}

fn hidden_in_tree(app: &App, entity: Entity) -> bool {
    let mut at = Some(entity);
    while let Some(entity) = at {
        if app
            .world()
            .get::<Node>(entity)
            .is_some_and(|node| node.display == Display::None)
        {
            return true;
        }
        at = app.world().get::<ChildOf>(entity).map(ChildOf::parent);
    }
    false
}

fn assert_language_row_hidden(app: &App) {
    let control = control_entity(app, MenuAction::Language);
    assert_eq!(
        app.world().get::<Node>(control).unwrap().display,
        Display::None,
        "the Language control stays hidden"
    );
    let row = app
        .world()
        .get::<ChildOf>(control)
        .map(ChildOf::parent)
        .expect("the control sits in its row");
    assert_eq!(
        app.world().get::<Node>(row).unwrap().display,
        Display::None,
        "the Language row collapses to zero height"
    );
}

fn open_settings_to_language(app: &mut App) {
    open_settings(app);
    focus_down(app, 7);
    assert_eq!(menu(app).focus, MenuFocus::Language);
}

#[test]
fn play_language_round_trips_bare_and_is_omitted_when_none() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("pack");
    std::fs::create_dir_all(&pack).unwrap();
    let mut settings = settings::Settings::default();
    assert_eq!(settings.play.language, None);
    settings::save(&pack, &settings).unwrap();
    let text = std::fs::read_to_string(settings::settings_path_for(&pack)).unwrap();
    assert!(!text.contains("language"), "{text}");

    settings.play.language = Some("ja".to_string());
    settings::save(&pack, &settings).unwrap();
    let text = std::fs::read_to_string(settings::settings_path_for(&pack)).unwrap();
    assert!(text.contains("language: \"ja\""), "{text}");
    assert!(!text.contains("Some("), "{text}");
    assert_eq!(
        settings::load(&pack).settings.play.language,
        Some("ja".to_string())
    );
}

#[test]
fn language_labels_show_source_tag_complete_names_and_floor_partial_percent() {
    use unmei_engine::lang::{Completeness, LanguagePack, LanguageTag};
    let mut languages = BTreeMap::new();
    let pack = |name: &str, completeness| LanguagePack {
        tag: LanguageTag::parse("ja").unwrap(),
        name: name.to_string(),
        pack_name: None,
        tagline: None,
        speakers: BTreeMap::new(),
        values: BTreeMap::new(),
        copy: BTreeMap::new(),
        scenes: BTreeMap::new(),
        completeness,
    };
    languages.insert(
        LanguageTag::parse("ja").unwrap(),
        pack("日本語", Completeness::new(3, 3)),
    );
    let catalog = LanguageCatalog {
        source: "en-US".to_string(),
        languages,
        plugin_copy: BTreeMap::new(),
    };
    assert_eq!(catalog.label(None), "en-US");
    assert_eq!(catalog.label(Some("ja")), "日本語");
    assert_eq!(catalog.label(Some("zz")), "en-US");
    assert_eq!(catalog.cycled(None, 1), Some("ja".to_string()));
    assert_eq!(catalog.cycled(Some("ja"), 1), None);

    let mut languages = BTreeMap::new();
    languages.insert(
        LanguageTag::parse("ja").unwrap(),
        pack("日本語", Completeness::new(2, 3)),
    );
    let partial = LanguageCatalog {
        source: "en-US".to_string(),
        languages,
        plugin_copy: BTreeMap::new(),
    };
    assert_eq!(partial.label(Some("ja")), "日本語 · 一部 (66%)");
}

#[test]
fn single_language_settings_hide_language_and_skip_it_in_the_walk() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    assert!(!menu(&app).language_available);
    open_settings(&mut app);
    build_pause_tree(&mut app);
    let control = control_entity(&app, MenuAction::Language);
    assert!(hidden_in_tree(&app, control), "the row is hidden");
    assert_eq!(
        menu::walk(
            menu(&app),
            menu::WalkCounts::default(),
            MenuFocus::TextSpeed,
            KeyCode::ArrowDown
        ),
        Some(MenuFocus::PlayAuto)
    );
    assert!(!crate::keiko::controls::surface_ids(menu(&app), 0, 0, 0)
        .contains(&"settings.language".to_string()));
}

#[test]
fn single_language_settings_keep_language_hidden_after_update_on_both_doors() {
    let pack = temp_pack();
    let root = pack.path().join("pack");

    let mut contents = app_for_pack(root.clone());
    open_settings(&mut contents);
    build_pause_tree(&mut contents);
    contents.add_systems(
        Update,
        crate::presentation::settings_view::sync_settings_visibility,
    );
    contents.update();
    assert_language_row_hidden(&contents);

    let mut title = boot_app(root, None);
    title.world_mut().resource_mut::<MenuState>().focus = MenuFocus::TitleSettings;
    press_and_update(&mut title, KeyCode::Enter);
    build_pause_tree(&mut title);
    title.add_systems(
        Update,
        crate::presentation::settings_view::sync_settings_visibility,
    );
    title.update();
    assert_language_row_hidden(&title);
}

#[test]
fn language_settings_cycle_ascending_tags_persist_and_reload() {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    add_language(&root, "zh-Hans", JA_LANG, &[]);
    add_language(&root, "ja", JA_LANG, &[]);
    let mut app = app_for_pack(root.clone());
    open_settings_to_language(&mut app);
    build_pause_tree(&mut app);
    assert_eq!(
        settings_switch_text(&mut app, SettingsLabelKind::Language),
        "en-US"
    );
    assert_eq!(
        menu::walk(
            menu(&app),
            menu::WalkCounts::default(),
            MenuFocus::TextSpeed,
            KeyCode::ArrowDown
        ),
        Some(MenuFocus::Language)
    );
    press_and_update(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world().resource::<SettingsState>().language(),
        Some("ja"),
        "ascending tag order picks `ja` before `zh-Hans`"
    );
    assert!(settings_switch_text(&mut app, SettingsLabelKind::Language).starts_with("日本語"));
    press_and_update(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world().resource::<SettingsState>().language(),
        Some("zh-Hans")
    );
    press_and_update(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world().resource::<SettingsState>().language(),
        None,
        "the cycle wraps back to the source language"
    );
    press_and_update(&mut app, KeyCode::ArrowRight);
    press_and_update(&mut app, KeyCode::Escape);
    let text = std::fs::read_to_string(settings_path(&app)).unwrap();
    assert!(text.contains("language: \"ja\""), "{text}");
    assert_eq!(
        settings::load(&root).settings.play.language,
        Some("ja".to_string())
    );

    let fresh = app_for_pack(root);
    assert_eq!(fresh.world().resource::<PackLanguages>().active_tag(), "ja");
}

#[test]
fn an_unknown_or_failed_stored_language_falls_back_with_one_warning_and_no_write() {
    let pack = ja_demo_pack();
    let root = pack.path().join("pack");
    std::fs::create_dir_all(root.join("lang/xx")).unwrap();
    std::fs::write(
        root.join("lang/xx/lang.ron"),
        "(format_version: 99, name: \"Broken\")",
    )
    .unwrap();
    let path = settings::settings_path_for(&root);
    for tag in ["zz", "xx"] {
        let original = format!("(play: (language: \"{tag}\"))").into_bytes();
        std::fs::write(&path, &original).unwrap();
        crate::failure::captures::install();
        crate::failure::captures::take();
        let mut app = boot_app_unstarted(root.clone(), None);
        force_single_threaded(&mut app);
        app.update();
        app.update();
        let hits: Vec<_> = crate::failure::captures::take()
            .into_iter()
            .filter(|(level, _, message)| *level == log::Level::Warn && message.contains(tag))
            .collect();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(
            app.world().resource::<PackLanguages>().active_tag(),
            "en-US"
        );
        assert_eq!(std::fs::read(&path).unwrap(), original, "disk is untouched");
    }
}

#[test]
fn switching_language_rerenders_surfaces_live_without_moving_the_runner() {
    let pack = ja_demo_pack();
    let root = pack.path().join("pack");
    let mut app = app_for_pack(root);
    set_text_speed(&mut app, 0.0);
    render_dialogue(&mut app);
    assert_eq!(
        drawn_prose(&app),
        "Morning light. A folded letter on the ground, half under a shoe."
    );
    press_and_update(&mut app, KeyCode::Space);
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), "You're not from around here, are you?");
    assert_eq!(drawn_speaker(&app).as_deref(), Some("Ace"));
    press_and_update(&mut app, KeyCode::Space);
    assert!(matches!(wait(&app), Some(Wait::Choice { .. })));
    let position = parked_position(&app);
    let read_bytes = std::fs::read(read_log_path(&app)).ok();

    esc(&mut app);
    click(&mut app, MenuAction::OpenSettings);
    focus_down(&mut app, 7);
    assert_eq!(menu(&app).focus, MenuFocus::Language);
    press_and_update(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world().resource::<SettingsState>().language(),
        Some("ja")
    );
    build_pause_tree(&mut app);
    let menu_words = all_texts(&app);
    assert!(
        menu_words.iter().any(|text| text == "設定"),
        "{menu_words:?}"
    );
    assert!(
        menu_words.iter().any(|text| text == "言語"),
        "{menu_words:?}"
    );
    assert!(
        menu_words.iter().any(|text| text == "プレイ"),
        "built-in copy is translated: {menu_words:?}"
    );
    press_and_update(&mut app, KeyCode::Escape);
    press_and_update(&mut app, KeyCode::Escape);
    assert!(!menu(&app).open);

    assert_eq!(parked_position(&app), position, "the runner never moved");
    assert_eq!(
        std::fs::read(read_log_path(&app)).ok(),
        read_bytes,
        "the read log is unchanged"
    );
    render_dialogue(&mut app);
    let frame_words = all_texts(&app);
    assert!(
        frame_words
            .iter()
            .any(|text| text == "ここらじゃ見ない顔だね？"),
        "the kept say-line switches live: {frame_words:?}"
    );
    assert!(
        frame_words.iter().any(|text| text == "エース"),
        "the speaker name is translated: {frame_words:?}"
    );
    assert!(
        frame_words.iter().any(|text| text == "手紙について聞く"),
        "choices switch live: {frame_words:?}"
    );
    assert!(
        frame_words.iter().any(|text| text == "黙っている"),
        "choices switch live: {frame_words:?}"
    );

    press_and_update(&mut app, KeyCode::Digit1);
    render_dialogue(&mut app);
    assert_eq!(
        drawn_prose(&app),
        "A letter? Ah... you saw that.",
        "a missing translation falls back to source"
    );
    press_and_update(&mut app, KeyCode::Space);
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), "再び門の前。彼女はまだいる。");
    press_and_update(&mut app, KeyCode::Space);
    let mut guard = 20;
    while !matches!(wait(&app), Some(Wait::Say { .. })) {
        guard -= 1;
        assert!(guard > 0, "the fallback decision lands");
        app.update();
    }
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), "ああ、あんたか。");
    assert_eq!(drawn_speaker(&app).as_deref(), Some("エース"));

    press_and_update(&mut app, KeyCode::KeyL);
    build_pause_tree(&mut app);
    let backlog_words = all_texts(&app);
    assert!(
        backlog_words
            .iter()
            .any(|text| text == "朝の光。手紙が落ちている。"),
        "old say history re-renders: {backlog_words:?}"
    );
    assert!(
        backlog_words
            .iter()
            .any(|text| text == "→ 手紙について聞く"),
        "choice history re-renders: {backlog_words:?}"
    );
    assert!(
        backlog_words.iter().any(|text| text == "エースが決めた"),
        "decision history uses the translated name: {backlog_words:?}"
    );
    assert!(
        backlog_words
            .iter()
            .any(|text| text == "再び門の前。彼女はまだいる。"),
        "recent history re-renders: {backlog_words:?}"
    );
    assert!(
        backlog_words.iter().any(|text| text == "ああ、あんたか。"),
        "latest history re-renders: {backlog_words:?}"
    );
}

#[test]
fn the_showcase_pack_switches_live_and_rerenders_the_backlog() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("showcase");
    super::support::copy_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/language-pack-showcase"),
        &root,
    );
    let mut app = app_for_pack(root);
    set_text_speed(&mut app, 0.0);
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), "Rain drums on the station roof.");

    open_settings_to_language(&mut app);
    press_and_update(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world().resource::<SettingsState>().language(),
        Some("es"),
        "the first translation in tag order is the partial Spanish pack"
    );
    press_and_update(&mut app, KeyCode::Escape);
    press_and_update(&mut app, KeyCode::Escape);
    render_dialogue(&mut app);
    assert_eq!(
        drawn_prose(&app),
        "La lluvia golpea el techo de la estación."
    );

    press_and_update(&mut app, KeyCode::Space);
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), "Guardaste el billete, ¿verdad?");
    assert_eq!(drawn_speaker(&app).as_deref(), Some("As"));

    press_and_update(&mut app, KeyCode::Space);
    render_dialogue(&mut app);
    assert_eq!(
        drawn_prose(&app),
        "The evening feels cold.",
        "a missing partial translation falls back to the source line"
    );
    press_and_update(&mut app, KeyCode::Space);
    render_dialogue(&mut app);
    let spanish = all_texts(&app);
    assert!(
        spanish.iter().any(|text| text == "Mostrar el billete"),
        "the translated choice renders: {spanish:?}"
    );
    assert!(
        spanish.iter().any(|text| text == "Say nothing"),
        "the untranslated choice falls back to source: {spanish:?}"
    );

    open_settings_to_language(&mut app);
    press_and_update(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world().resource::<SettingsState>().language(),
        Some("ja")
    );
    press_and_update(&mut app, KeyCode::Escape);
    press_and_update(&mut app, KeyCode::Escape);
    render_dialogue(&mut app);
    let japanese = all_texts(&app);
    for wanted in ["切符を見せる", "何も言わない"] {
        assert!(
            japanese.iter().any(|text| text == wanted),
            "the kept choice switches live to `{wanted}`: {japanese:?}"
        );
    }

    press_and_update(&mut app, KeyCode::Digit1);
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), "よし。それなら門は開いている。");
    assert_eq!(drawn_speaker(&app).as_deref(), Some("エース"));

    press_and_update(&mut app, KeyCode::KeyL);
    build_pause_tree(&mut app);
    let backlog = all_texts(&app);
    for wanted in [
        "雨が駅の屋根を打っている。",
        "切符を取っておいたんだね？",
        "夜は冷たい。",
        "→ 切符を見せる",
        "よし。それなら門は開いている。",
    ] {
        assert!(
            backlog.iter().any(|text| text == wanted),
            "the Backlog re-renders `{wanted}` in the active language: {backlog:?}"
        );
    }
}

#[test]
fn title_wordmark_tagline_and_title_settings_switch_live() {
    let pack = ja_demo_pack();
    let root = pack.path().join("pack");
    let mut app = boot_app(root, None);
    app.init_resource::<crate::presentation::MenuBuilt>();
    build_menu_ui(&mut app);
    let source = all_texts(&app);
    assert!(source.iter().any(|text| text == "unmei demo"), "{source:?}");
    assert!(
        source.iter().any(|text| text == "A DEMO PACK"),
        "{source:?}"
    );

    app.world_mut().resource_mut::<MenuState>().focus = MenuFocus::TitleSettings;
    press_and_update(&mut app, KeyCode::Enter);
    assert_eq!(menu(&app).view, MenuView::Settings);
    focus_down(&mut app, 7);
    press_and_update(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world().resource::<SettingsState>().language(),
        Some("ja")
    );
    build_pause_tree(&mut app);
    let settings = all_texts(&app);
    assert!(settings.iter().any(|text| text == "設定"), "{settings:?}");
    press_and_update(&mut app, KeyCode::Escape);
    assert_eq!(menu(&app).view, MenuView::Title);
    build_pause_tree(&mut app);
    let title = all_texts(&app);
    assert!(title.iter().any(|text| text == "運命デモ"), "{title:?}");
    assert!(title.iter().any(|text| text == "短い物語"), "{title:?}");
}

#[test]
fn translated_values_interpolate_and_stale_or_missing_entries_fall_back() {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    std::fs::write(
        root.join("pack.ron"),
        "(name: \"value pack\", entry: \"first_meeting\")",
    )
    .unwrap();
    std::fs::write(
        root.join("state.ron"),
        "(mood: \"cold\", affinity_level: \"low\", met_ace: false, letters_found: 0,)",
    )
    .unwrap();
    std::fs::write(
        root.join("scenes/first_meeting.unmei"),
        "Narrator: Mood {mood}.\n",
    )
    .unwrap();
    add_language(
        &root,
        "ja",
        JA_LANG,
        &[(
            "first_meeting",
            "(\n    say: {\n        (\"Narrator\", \"Mood {mood}.\"): \"気分は{mood}。\",\n        (\"Narrator\", \"Ghost line.\"): \"幽霊\",\n    },\n)\n",
        )],
    );
    let mut app = app_for_pack(root);
    set_text_speed(&mut app, 0.0);
    open_settings_to_language(&mut app);
    press_and_update(&mut app, KeyCode::ArrowRight);
    press_and_update(&mut app, KeyCode::Escape);
    press_and_update(&mut app, KeyCode::Escape);
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), "気分は冷たい。");
}

#[test]
fn switching_language_mid_reveal_preserves_progress_and_position() {
    let pack = ja_demo_pack();
    let root = pack.path().join("pack");
    let mut app = app_for_pack(root);
    set_text_speed(&mut app, 0.02);
    render_dialogue(&mut app);
    advance_time(&mut app, 0.4);
    render_dialogue(&mut app);
    let partial = drawn_prose(&app);
    assert!(!partial.is_empty());
    let position = parked_position(&app);
    let before = app.world().resource::<TextReveal>().chars_shown(0.02);
    assert_eq!(before, partial.chars().count());

    esc(&mut app);
    click(&mut app, MenuAction::OpenSettings);
    focus_down(&mut app, 7);
    press_and_update(&mut app, KeyCode::ArrowRight);
    press_and_update(&mut app, KeyCode::Escape);
    press_and_update(&mut app, KeyCode::Escape);
    render_dialogue(&mut app);
    assert_eq!(parked_position(&app), position);
    let translated = "朝の光。手紙が落ちている。";
    assert!(
        translated.starts_with(&drawn_prose(&app)),
        "the translated line keeps the revealed progress: {:?}",
        drawn_prose(&app)
    );
    let after = app
        .world()
        .resource::<TextReveal>()
        .chars_shown_for(0.02, translated.chars().count());
    assert_eq!(
        after,
        before.min(translated.chars().count()),
        "reveal progress is preserved and clamped to the translated line"
    );
}

#[test]
fn play_deciding_uses_the_translated_npc_name_and_copy() {
    let pack = ja_demo_pack();
    let root = pack.path().join("pack");
    let mut app = app_for_pack(root);
    set_text_speed(&mut app, 0.0);
    open_settings_to_language(&mut app);
    press_and_update(&mut app, KeyCode::ArrowRight);
    press_and_update(&mut app, KeyCode::Escape);
    press_and_update(&mut app, KeyCode::Escape);
    drive_runner_to_decision(&mut app.world_mut().resource_mut::<Runtime>());
    render_dialogue(&mut app);
    let words = all_texts(&app);
    assert!(
        words.iter().any(|text| text == "エースは考えている…"),
        "play.deciding uses translated copy and NPC name: {words:?}"
    );
}

#[test]
fn switching_language_keeps_the_auto_dwell_running() {
    let pack = ja_demo_pack();
    let root = pack.path().join("pack");
    let mut app = app_for_pack(root);
    set_text_speed(&mut app, 0.0);
    render_dialogue(&mut app);
    enable_auto(&mut app);
    let line = wait(&app);
    advance_time(&mut app, 1.0);
    tick_auto(&mut app);
    assert_eq!(
        wait(&app),
        line,
        "one second is short of the two-second dwell"
    );

    esc(&mut app);
    click(&mut app, MenuAction::OpenSettings);
    focus_down(&mut app, 7);
    press_and_update(&mut app, KeyCode::ArrowRight);
    press_and_update(&mut app, KeyCode::Escape);
    press_and_update(&mut app, KeyCode::Escape);
    assert_eq!(parked_position(&app).1, line);

    advance_time(&mut app, 1.1);
    tick_auto(&mut app);
    assert_ne!(wait(&app), line, "the remaining dwell was preserved");
}
