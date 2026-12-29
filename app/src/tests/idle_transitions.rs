//! State-transition immediacy and metamorphic idle-invariance gates for #395.

use super::idle_churn::{
    assert_zero_component_churn, enter_play_by_key, idle_frames, key_row_text,
    open_settings_by_key, play_prose, play_text_strings, press_key_message, release_key_message,
    schedule_app_for, settings_label_text, tap_key_message, update_window_resolution,
    write_churn_plugin,
};
use super::*;
use crate::language::PackLanguages;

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

fn add_language(root: &Path, tag: &str, lang_ron: &str, scenes: &[(&str, &str)]) {
    let lang = root.join("lang").join(tag);
    std::fs::create_dir_all(lang.join("scenes")).unwrap();
    std::fs::write(lang.join("lang.ron"), lang_ron).unwrap();
    for (scene, body) in scenes {
        std::fs::write(lang.join(format!("scenes/{scene}.ron")), body).unwrap();
    }
}

fn ja_demo_pack() -> tempfile::TempDir {
    let pack = temp_pack();
    add_language(
        &pack.path().join("pack"),
        "ja",
        JA_LANG,
        &[("first_meeting", JA_FIRST), ("reunion", JA_REUNION)],
    );
    pack
}

fn placeholder_visibility(app: &App) -> Option<Visibility> {
    app.world().iter_entities().find_map(|entity| {
        entity
            .get::<crate::presentation::settings_view::KeyPlaceholder>()
            .and_then(|_| entity.get::<Visibility>().copied())
    })
}

fn title_focus_bar(app: &App, action: MenuAction) -> Option<Entity> {
    let control = app.world().iter_entities().find_map(|entity| {
        (entity.get::<MenuAction>() == Some(&action) && entity.get::<Button>().is_some())
            .then_some(entity.id())
    })?;
    let item = app.world().get::<ChildOf>(control).map(ChildOf::parent)?;
    app.world().get::<Children>(item)?.iter().find(|child| {
        app.world()
            .get::<Node>(*child)
            .is_some_and(|node| node.width == Val::Px(12.0) && node.height == Val::Px(2.0))
    })
}

#[test]
fn advancing_a_line_updates_the_prose_slot_on_the_press_frame() {
    let pack = temp_pack();
    let mut app = schedule_app_for(pack.path().join("pack"));
    enter_play_by_key(&mut app);
    set_text_speed(&mut app, 0.0);
    for _ in 0..2 {
        app.update();
    }
    let (_, first) = say_parts(&app);
    assert_eq!(play_prose(&app), first, "the first line is drawn");
    press_key_message(&mut app, KeyCode::Space);
    let (_, second) = say_parts(&app);
    assert_ne!(second, first, "Space advances to the next say");
    assert_eq!(
        play_prose(&app),
        second,
        "the frame shows the next line on the frame it advances"
    );
    assert!(
        play_text_strings(&app).contains(&second),
        "the prose slot's Text updates on the advancing frame"
    );
    release_key_message(&mut app, KeyCode::Space);
}

#[test]
fn pressing_escape_mounts_the_overlay_on_the_frame() {
    let pack = temp_pack();
    let mut app = schedule_app_for(pack.path().join("pack"));
    enter_play_by_key(&mut app);
    set_text_speed(&mut app, 0.0);
    for _ in 0..2 {
        app.update();
    }
    assert!(!menu(&app).open);
    press_key_message(&mut app, KeyCode::Escape);
    assert!(menu(&app).open, "Escape opens the overlay on that frame");
    assert!(
        app.world()
            .iter_entities()
            .any(|entity| entity.get::<crate::presentation::MenuRoot>().is_some()),
        "the overlay tree mounts on that frame"
    );
    release_key_message(&mut app, KeyCode::Escape);
}

#[test]
fn focusing_a_title_row_lights_its_focus_bar_on_that_frame() {
    let pack = temp_pack();
    let mut app = schedule_app_for(pack.path().join("pack"));
    for _ in 0..2 {
        app.update();
    }
    let before = menu(&app).focus;
    let before_action = crate::menu::action_for_focus(before);
    press_key_message(&mut app, KeyCode::ArrowDown);
    let after = menu(&app).focus;
    assert_ne!(
        after, before,
        "ArrowDown moves the title focus on that frame"
    );
    let after_action = crate::menu::action_for_focus(after);
    let bar = title_focus_bar(&app, after_action).expect("the focused row's bar is drawn");
    assert!(
        app.world()
            .get::<BackgroundColor>(bar)
            .is_some_and(|fill| fill.0.alpha() > 0.0),
        "the newly focused row's bar lights on that frame"
    );
    if let Some(old) = title_focus_bar(&app, before_action) {
        assert_eq!(
            app.world()
                .get::<BackgroundColor>(old)
                .map(|fill| fill.0.alpha()),
            Some(0.0),
            "the previously focused row's bar clears on that frame"
        );
    }
    release_key_message(&mut app, KeyCode::ArrowDown);
}

#[test]
fn changing_language_repaints_the_settings_row_on_that_frame() {
    let pack = ja_demo_pack();
    let mut app = schedule_app_for(pack.path().join("pack"));
    app.world_mut().resource_mut::<MenuState>().focus = MenuFocus::TitleSettings;
    tap_key_message(&mut app, KeyCode::Enter);
    assert_eq!(menu(&app).view, MenuView::Settings);
    assert!(menu(&app).language_available, "the ja translation loads");
    app.world_mut().resource_mut::<MenuState>().focus = MenuFocus::Language;
    let before =
        settings_label_text(&app, SettingsLabelKind::Language).expect("the Language row is drawn");
    press_key_message(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world()
            .resource::<SettingsState>()
            .settings
            .play
            .language
            .as_deref(),
        Some("ja"),
        "ArrowRight selects the next language on that frame"
    );
    assert_eq!(
        app.world().resource::<PackLanguages>().active_tag(),
        "ja",
        "the active language switches on that frame"
    );
    let expected = app
        .world()
        .resource::<PackLanguages>()
        .catalog
        .label(Some("ja"));
    let after =
        settings_label_text(&app, SettingsLabelKind::Language).expect("the Language row is drawn");
    assert_ne!(before, after, "the Language row repaints on that frame");
    assert_eq!(
        after, expected,
        "the Language row shows the selected catalog label on that frame"
    );
    release_key_message(&mut app, KeyCode::ArrowRight);
}

#[test]
fn resizing_the_window_fits_the_title_backdrop_on_that_frame() {
    let mut app = title_asset_app(None);
    pump_until_watch_drains(&mut app);
    let (_, before) = title_backdrop_node(&app).expect("the declared backdrop draws");
    assert_eq!(before.width, Val::Px(1280.0));
    update_window_resolution(&mut app, 1920, 1080);
    app.update();
    let (_, after) = title_backdrop_node(&app).expect("the backdrop survives the resize");
    assert_eq!(
        after.width,
        Val::Px(1920.0),
        "the backdrop refits to the new window on that frame"
    );
    assert_eq!(after.height, Val::Px(1920.0));
    assert_eq!(after.top, Val::Px(-420.0));
}

#[test]
fn editing_the_key_row_updates_the_row_on_the_commit_frame() {
    let pack = temp_pack();
    let config_dir = tempfile::tempdir().unwrap();
    let path = credentials::credentials_path_in(config_dir.path());
    let mut app = schedule_app_for(pack.path().join("pack"));
    app.insert_resource(CredentialsState {
        config_dir: Some(config_dir.path().to_path_buf()),
        path: Some(path),
        row: KeyRow::NotSet,
    });
    enter_play_by_key(&mut app);
    open_settings_by_key(&mut app);
    for _ in 0..2 {
        app.update();
    }
    let before = key_row_text(&app).expect("the key state line is drawn");
    assert_eq!(
        placeholder_visibility(&app),
        Some(Visibility::Inherited),
        "a Not-set row shows the placeholder"
    );
    app.world_mut().resource_mut::<MenuState>().focus = MenuFocus::KeyRow;
    press_key_message(&mut app, KeyCode::Enter);
    assert!(menu(&app).key_editing, "Enter enters the field");
    release_key_message(&mut app, KeyCode::Enter);
    set_field_text(&mut app, &format!("sk-nano-{}", "a".repeat(60)));
    press_key_message(&mut app, KeyCode::Enter);
    assert_eq!(
        app.world().resource::<CredentialsState>().row,
        KeyRow::Checking,
        "the commit lands on that frame"
    );
    let after = key_row_text(&app).expect("the key state line is drawn");
    assert_ne!(after, before, "the key row repaints on that frame");
    assert!(
        after.contains("Checking"),
        "the row shows the checking state on that frame: {after:?}"
    );
    assert_eq!(
        placeholder_visibility(&app),
        Some(Visibility::Hidden),
        "the placeholder hides on that frame"
    );
    release_key_message(&mut app, KeyCode::Enter);
}

#[test]
fn idle_churn_is_invariant_across_an_open_close_sequence() {
    let pack = temp_pack();
    let mut app = schedule_app_for(pack.path().join("pack"));
    enter_play_by_key(&mut app);
    set_text_speed(&mut app, 0.0);
    for _ in 0..3 {
        app.update();
    }
    let baseline = idle_frames(&mut app, 2);
    tap_key_message(&mut app, KeyCode::Escape);
    assert!(menu(&app).open, "Escape opens the overlay");
    tap_key_message(&mut app, KeyCode::Escape);
    assert!(!menu(&app).open, "Escape closes the overlay");
    for _ in 0..3 {
        app.update();
    }
    let reopened = idle_frames(&mut app, 2);
    assert_eq!(
        reopened, baseline,
        "settled idle churn is invariant across an open-then-close sequence"
    );
    assert_zero_component_churn("play after open/close", &reopened);
}

#[test]
fn reduce_motion_idle_churn_is_invariant_across_loop_fixture_restart() {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    write_churn_plugin(&root);
    let mut app = schedule_app_for(root);
    enter_play_by_key(&mut app);
    set_text_speed(&mut app, 0.0);
    app.world_mut()
        .resource_mut::<SettingsState>()
        .toggle_reduce_motion();
    for _ in 0..3 {
        app.update();
    }
    let first = idle_frames(&mut app, 2);
    for (index, churn) in first.iter().enumerate() {
        assert_eq!(
            churn.text_color, 0,
            "reduced-motion idle frame {index} wrote TextColor: {churn:?}"
        );
        assert_eq!(
            churn.background_color, 0,
            "reduced-motion idle frame {index} wrote BackgroundColor: {churn:?}"
        );
        assert_eq!(
            churn.border_color, 0,
            "reduced-motion idle frame {index} wrote BorderColor: {churn:?}"
        );
    }
    let second = idle_frames(&mut app, 2);
    assert_eq!(
        second, first,
        "reduced-motion idle churn is invariant over consecutive settled windows"
    );
}
