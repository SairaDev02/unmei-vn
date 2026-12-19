//! Backlog behavior: source-keyed history, recording moments, replacements
//! and doors.

use super::*;
use crate::backlog::{
    render_entry, BacklogBody, BacklogEntry, BacklogEntryItem, BacklogState, RenderedEntry,
    MAX_BACKLOG_ENTRIES,
};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};

fn entries(app: &App) -> &[BacklogEntry] {
    app.world().resource::<BacklogState>().entries()
}

fn say_text(entry: &BacklogEntry) -> String {
    match render_entry(entry) {
        RenderedEntry::Say { prose, .. } => prose,
        other => panic!("expected a say entry, got {other:?}"),
    }
}

#[test]
fn the_boot_park_records_nothing_and_play_entry_records_its_line() {
    let pack = temp_pack();
    let mut app = boot_app(pack.path().join("pack"), None);
    assert!(entries(&app).is_empty(), "the boot park is not play");
    enter_play(&mut app);
    let recorded = entries(&app);
    assert_eq!(recorded.len(), 1, "play entry records the line it lands on");
    match &recorded[0] {
        BacklogEntry::Say {
            scene_id,
            speaker,
            source_template,
            captured_vars,
        } => {
            assert_eq!(scene_id, "first_meeting");
            assert_eq!(speaker, &None, "Narrator records no speaker");
            assert_eq!(
                source_template,
                "Morning light. A folded letter on the ground, half under a shoe."
            );
            assert!(captured_vars.is_empty());
        }
        other => panic!("expected a say entry, got {other:?}"),
    }
}

#[test]
fn entries_record_in_order_without_unpicked_options_or_staging() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);

    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Space);
    assert!(matches!(wait(&app), Some(Wait::Choice { .. })));
    let before_pick = entries(&app).len();
    assert_eq!(before_pick, 2, "two say-lines, no choice entry yet");

    press_and_update(&mut app, KeyCode::Digit1);
    let recorded = entries(&app);
    assert_eq!(recorded.len(), 4, "picked choice then the landing say");
    match &recorded[2] {
        BacklogEntry::Choice {
            scene_id,
            source_text,
        } => {
            assert_eq!(scene_id, "first_meeting");
            assert_eq!(source_text, "Ask about the letter");
        }
        other => panic!("expected the picked choice, got {other:?}"),
    }
    assert_eq!(
        say_text(&recorded[3]),
        "A letter? Ah... you saw that.",
        "a landing say-park records its rendered line"
    );
    assert!(
        recorded
            .iter()
            .all(|entry| !matches!(entry, BacklogEntry::Choice { source_text, .. } if source_text == "Stay silent")),
        "the unpicked option records nothing"
    );
}

#[test]
fn a_decision_records_only_its_npc_and_fallback_and_model_resolve_alike() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    let mut guard = 20;
    while !entries(&app)
        .iter()
        .any(|entry| matches!(entry, BacklogEntry::Decision { .. }))
    {
        guard -= 1;
        assert!(guard > 0, "the demo script should resolve its decision");
        match wait(&app) {
            Some(Wait::Say { .. }) => {
                press_and_update(&mut app, KeyCode::Space);
            }
            Some(Wait::Choice { .. }) => {
                press_and_update(&mut app, KeyCode::Digit1);
            }
            other => panic!("unexpected park {other:?}"),
        }
    }
    let recorded = entries(&app);
    let at = recorded
        .iter()
        .position(|entry| matches!(entry, BacklogEntry::Decision { .. }))
        .expect("a decision entry");
    assert_eq!(
        recorded[at],
        BacklogEntry::Decision {
            npc_id: "ace".to_string()
        },
        "the decision entry records the NPC id on the fallback resolution"
    );
    assert_eq!(
        recorded[at - 1],
        BacklogEntry::Say {
            scene_id: "reunion".to_string(),
            speaker: None,
            source_template: "The gate again, hours later. She's still there.".to_string(),
            captured_vars: std::collections::BTreeMap::new(),
        }
    );
    assert_eq!(
        say_text(&recorded[at + 1]),
        "Oh. It's you.",
        "the fallback landing say-line follows"
    );
}

#[test]
fn a_var_line_records_source_keys_and_only_its_referenced_values() {
    let pack = temp_custom_pack(
        &[(
            "main",
            "set affinity_level = \"low\"\nNarrator: Mood {affinity_level}, letters {letters_found}.\njump again\nlabel again\nset affinity_level = \"high\"\nNarrator: Mood {affinity_level}, letters {letters_found}.\n",
        )],
        None,
        "main",
    );
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    let recorded = entries(&app);
    assert_eq!(recorded.len(), 1);
    match &recorded[0] {
        BacklogEntry::Say {
            source_template,
            captured_vars,
            ..
        } => {
            assert_eq!(
                source_template,
                "Mood {affinity_level}, letters {letters_found}."
            );
            assert_eq!(
                captured_vars.keys().cloned().collect::<Vec<_>>(),
                vec!["affinity_level".to_string(), "letters_found".to_string()],
                "only the referenced values are captured"
            );
            assert_eq!(
                captured_vars.get("affinity_level"),
                Some(&StateValue::Str("low".to_string()))
            );
        }
        other => panic!("expected a say entry, got {other:?}"),
    }
    assert_eq!(say_text(&recorded[0]), "Mood low, letters 0.");
    press_and_update(&mut app, KeyCode::Space);
    let recorded = entries(&app);
    assert_eq!(recorded.len(), 2);
    assert_eq!(say_text(&recorded[1]), "Mood high, letters 0.");
}

#[test]
fn the_history_keeps_the_newest_two_hundred_entries() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    app.world_mut()
        .resource_mut::<BacklogState>()
        .on_position_replaced();
    for index in 0..=MAX_BACKLOG_ENTRIES {
        app.world_mut()
            .resource_mut::<BacklogState>()
            .push(BacklogEntry::Decision {
                npc_id: format!("npc{index}"),
            });
    }
    let state = app.world().resource::<BacklogState>();
    assert_eq!(state.len(), MAX_BACKLOG_ENTRIES);
    assert_eq!(
        state.entries()[0],
        BacklogEntry::Decision {
            npc_id: "npc1".to_string()
        },
        "the oldest entry is dropped"
    );
    assert_eq!(
        state.entries()[MAX_BACKLOG_ENTRIES - 1],
        BacklogEntry::Decision {
            npc_id: format!("npc{MAX_BACKLOG_ENTRIES}")
        }
    );
}

#[test]
fn l_key_and_wheel_up_open_the_contents_page_on_backlog_without_moving_the_runner() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    let before = parked_position(&app);

    press_and_update(&mut app, KeyCode::KeyL);
    assert!(menu(&app).open);
    assert_eq!(menu(&app).view, MenuView::Backlog);
    assert_eq!(menu(&app).focus, MenuFocus::BacklogButton);
    assert_eq!(parked_position(&app), before);

    press_and_update(&mut app, KeyCode::Escape);
    assert!(!menu(&app).open, "Esc resumes play in one press");
    assert_eq!(parked_position(&app), before);

    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y: 1.0,
        window: Entity::PLACEHOLDER,
        phase: bevy::input::touch::TouchPhase::Moved,
    });
    app.update();
    assert!(menu(&app).open, "wheel-up opens the Backlog");
    assert_eq!(menu(&app).view, MenuView::Backlog);
    assert_eq!(parked_position(&app), before);
    press_and_update(&mut app, KeyCode::Escape);

    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y: -1.0,
        window: Entity::PLACEHOLDER,
        phase: bevy::input::touch::TouchPhase::Moved,
    });
    app.update();
    assert!(!menu(&app).open, "wheel-down in play does nothing");
}

#[test]
fn the_quick_rows_log_control_opens_backlog_without_advancing() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    let before = parked_position(&app);
    click(&mut app, MenuAction::QuickLog);
    assert!(menu(&app).open);
    assert_eq!(menu(&app).view, MenuView::Backlog);
    assert_eq!(parked_position(&app), before);
}

#[test]
fn new_game_clears_the_history_and_records_only_the_entry_line() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Digit1);
    assert!(entries(&app).len() >= 4);

    esc(&mut app);
    click(&mut app, MenuAction::ExitToTitle);
    click(&mut app, MenuAction::ConfirmAccept);
    click(&mut app, MenuAction::NewGame);
    click(&mut app, MenuAction::ConfirmAccept);
    app.update();
    let recorded = entries(&app);
    assert_eq!(
        recorded.len(),
        1,
        "a New Game leaves only the entry say-line"
    );
    assert_eq!(
        say_text(&recorded[0]),
        "Morning light. A folded letter on the ground, half under a shoe."
    );
}

#[test]
fn exit_to_title_and_resuming_the_live_session_keep_the_history() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    press_and_update(&mut app, KeyCode::Space);
    let before = entries(&app).to_vec();
    assert_eq!(before.len(), 2);

    esc(&mut app);
    click(&mut app, MenuAction::ExitToTitle);
    click(&mut app, MenuAction::ConfirmAccept);
    assert_eq!(menu(&app).view, MenuView::Title);
    assert_eq!(entries(&app), before.as_slice());
    click(&mut app, MenuAction::Continue);
    assert!(!menu(&app).open);
    assert_eq!(entries(&app), before.as_slice());
}

#[test]
fn the_backlog_view_renders_its_heading_empty_line_and_entries() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    press_and_update(&mut app, KeyCode::KeyL);
    build_pause_tree(&mut app);
    let words = all_texts(&app);
    assert!(
        words
            .iter()
            .any(|text| text == "What came before \u{2014} you are in first_meeting"),
        "{words:?}"
    );
    assert!(words
        .iter()
        .any(|text| text == "Morning light. A folded letter on the ground, half under a shoe."));
    assert!(!words
        .iter()
        .any(|text| text == "Nothing to look back on yet."));
    assert!(words
        .iter()
        .any(|text| text == "↑/↓ scroll · PgUp/PgDn page · Home/End ends · Esc resume"));
}

#[test]
fn an_empty_history_renders_the_heading_and_nothing_to_look_back_on() {
    let pack = temp_custom_pack(
        &[("main", "choice\n  \"Go\" -> end\nend\nlabel end\n")],
        None,
        "main",
    );
    let mut app = app_for_pack(pack.path().join("pack"));
    assert!(
        entries(&app).is_empty(),
        "a non-say entry park records nothing"
    );
    press_and_update(&mut app, KeyCode::KeyL);
    build_pause_tree(&mut app);
    let words = all_texts(&app);
    assert!(words
        .iter()
        .any(|text| text == "What came before \u{2014} you are in main"));
    assert!(words
        .iter()
        .any(|text| text == "Nothing to look back on yet."));
}

#[test]
fn the_left_column_lists_the_six_sections_and_tab_cycles_through_them() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    esc(&mut app);
    build_pause_tree(&mut app);
    let bullets = ["Save", "Load", "Backlog", "Timeline", "Gallery", "Settings"];
    for word in bullets {
        assert!(
            all_texts(&app).iter().any(|text| text == word),
            "the left column draws {word}"
        );
    }
    app.world_mut().resource_mut::<MenuState>().focus = MenuFocus::SaveTab;
    for expected in [
        MenuFocus::LoadTab,
        MenuFocus::BacklogButton,
        MenuFocus::TimelineButton,
        MenuFocus::GalleryButton,
        MenuFocus::SettingsButton,
        MenuFocus::SaveTab,
    ] {
        press_and_update(&mut app, KeyCode::Tab);
        assert_eq!(menu(&app).focus, expected);
    }
}

#[test]
fn a_held_answer_records_its_decision_when_resume_applies_it() {
    let fake = FakeResolver::new(model_answer("warm"));
    let (mut app, _dir) = app_parked_on_decision(&fake);
    assert!(
        !entries(&app)
            .iter()
            .any(|entry| matches!(entry, BacklogEntry::Decision { .. })),
        "a pending decision is not an entry"
    );
    let before = parked_position(&app);
    press_and_update(&mut app, KeyCode::KeyL);
    assert_eq!(menu(&app).view, MenuView::Backlog);
    assert_eq!(parked_position(&app), before);

    fake.release();
    pump_until(&mut app, "the answer to be held", held);
    assert!(menu(&app).open, "the Backlog stays up");
    assert!(
        !entries(&app)
            .iter()
            .any(|entry| matches!(entry, BacklogEntry::Decision { .. })),
        "a held answer records nothing until resume"
    );

    press_and_update(&mut app, KeyCode::Escape);
    assert!(!menu(&app).open);
    let recorded = entries(&app);
    let at = recorded
        .iter()
        .position(|entry| matches!(entry, BacklogEntry::Decision { .. }))
        .expect("the held answer lands the decision entry");
    assert_eq!(
        recorded[at],
        BacklogEntry::Decision {
            npc_id: "ace".to_string()
        }
    );
    assert_eq!(
        say_text(&recorded[at + 1]),
        "You came back! I... hoped you would."
    );
}

#[test]
fn a_manual_load_replaces_the_history_with_the_landing_line() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    press_and_update(&mut app, KeyCode::Space);
    let saved_line = say_text(entries(&app).last().unwrap());
    press_and_update(&mut app, KeyCode::F5);
    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Digit1);
    assert!(entries(&app).len() > 2);

    esc(&mut app);
    click(&mut app, MenuAction::SetMode(MenuMode::Load));
    click(&mut app, MenuAction::Card(0));
    click(&mut app, MenuAction::ConfirmAccept);
    let recorded = entries(&app);
    assert_eq!(recorded.len(), 1);
    assert_eq!(say_text(&recorded[0]), saved_line);
}

#[test]
fn a_refused_load_leaves_the_history_unchanged() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::F5);
    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Digit1);
    let before = entries(&app).to_vec();
    assert!(before.len() > 2);
    esc(&mut app);
    click(&mut app, MenuAction::SetMode(MenuMode::Load));
    std::fs::write(manual_path(&app), b"not a save").unwrap();
    click(&mut app, MenuAction::Card(0));
    assert!(menu(&app).confirm.is_some(), "the load confirms");
    click(&mut app, MenuAction::ConfirmAccept);
    assert_eq!(entries(&app), before.as_slice());
}

#[test]
fn continue_from_the_title_loads_the_autosave_and_records_its_landing_line() {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    let saved_line = {
        let mut app = app_for_pack(root.clone());
        set_text_speed(&mut app, 0.0);
        press_and_update(&mut app, KeyCode::Space);
        let line = say_text(entries(&app).last().unwrap());
        let runtime = app.world().resource::<Runtime>();
        let save = SaveFile::capture(&runtime.runner, &runtime.staging);
        save::write_slot(runtime.runner.pack(), Slot::Autosave, &save).unwrap();
        line
    };
    let mut title = boot_app(root, None);
    assert!(entries(&title).is_empty());
    click(&mut title, MenuAction::Continue);
    assert!(!menu(&title).open);
    assert_eq!(entries(&title).len(), 1);
    assert_eq!(say_text(&entries(&title)[0]), saved_line);
}

#[test]
fn a_confirmed_timeline_jump_replaces_the_history_with_the_landing_line() {
    let pack = temp_custom_pack(
        &[
            ("a", "Narrator: alpha.\njump b\n"),
            ("b", "Narrator: beta.\njump a\n"),
        ],
        Some(&["a", "b"]),
        "a",
    );
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    press_and_update(&mut app, KeyCode::Space);
    assert_eq!(entries(&app).len(), 2);
    esc(&mut app);
    click(&mut app, MenuAction::OpenTimeline);
    assert_eq!(menu(&app).view, MenuView::Timeline);
    click(&mut app, MenuAction::TimelineCard(0));
    assert!(menu(&app).confirm.is_some());
    click(&mut app, MenuAction::ConfirmAccept);
    let recorded = entries(&app);
    assert_eq!(recorded.len(), 1);
    assert_eq!(say_text(&recorded[0]), "alpha.");
}

#[test]
fn the_doors_open_backlog_from_choice_and_scene_end_without_moving_the_runner() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Space);
    assert!(matches!(wait(&app), Some(Wait::Choice { .. })));
    let before = parked_position(&app);
    press_and_update(&mut app, KeyCode::KeyL);
    assert_eq!(menu(&app).view, MenuView::Backlog);
    assert_eq!(parked_position(&app), before);
    press_and_update(&mut app, KeyCode::Escape);

    press_and_update(&mut app, KeyCode::Digit1);
    play_to_end(&mut app);
    assert!(wait(&app).is_none());
    let before = parked_position(&app);
    press_and_update(&mut app, KeyCode::KeyL);
    assert_eq!(menu(&app).view, MenuView::Backlog);
    assert_eq!(parked_position(&app), before);
    press_and_update(&mut app, KeyCode::Escape);
}

#[test]
fn the_backlog_scrolls_read_only_clamps_and_opens_at_the_newest_entry() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    press_and_update(&mut app, KeyCode::KeyL);
    for index in 0..5 {
        app.world_mut()
            .resource_mut::<BacklogState>()
            .push(BacklogEntry::Decision {
                npc_id: format!("npc{index}"),
            });
    }
    fn rig_backlog(
        mut nodes: Query<(
            &mut ComputedNode,
            Option<&BacklogBody>,
            Option<&BacklogEntryItem>,
        )>,
    ) {
        for (mut node, body, item) in &mut nodes {
            if body.is_some() {
                node.size = Vec2::new(400.0, 200.0);
                node.content_size = Vec2::new(400.0, 600.0);
            }
            if item.is_some() {
                node.size = Vec2::new(400.0, 100.0);
                node.content_size = Vec2::new(400.0, 100.0);
            }
        }
    }
    app.add_systems(Update, rig_backlog);
    build_pause_tree(&mut app);
    app.update();
    let body = entity_with::<BacklogBody>(&app);
    let scroll = |app: &App| app.world().get::<ScrollPosition>(body).unwrap().y;
    assert_eq!(scroll(&app), 400.0, "opens at the newest entry");

    press_and_update(&mut app, KeyCode::ArrowUp);
    assert_eq!(scroll(&app), 300.0, "up scrolls by one entry");
    press_and_update(&mut app, KeyCode::ArrowUp);
    assert_eq!(scroll(&app), 200.0);
    press_and_update(&mut app, KeyCode::ArrowDown);
    assert_eq!(scroll(&app), 300.0);
    press_and_update(&mut app, KeyCode::PageUp);
    assert_eq!(scroll(&app), 100.0, "PageUp scrolls one viewport");
    press_and_update(&mut app, KeyCode::PageDown);
    assert_eq!(scroll(&app), 300.0);
    press_and_update(&mut app, KeyCode::Home);
    assert_eq!(scroll(&app), 0.0);
    press_and_update(&mut app, KeyCode::ArrowUp);
    assert_eq!(scroll(&app), 0.0, "clamps at the oldest entry");
    press_and_update(&mut app, KeyCode::End);
    assert_eq!(scroll(&app), 400.0);
    press_and_update(&mut app, KeyCode::ArrowDown);
    assert_eq!(scroll(&app), 400.0, "clamps at the newest entry");

    press_and_update(&mut app, KeyCode::Home);
    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y: -1.0,
        window: Entity::PLACEHOLDER,
        phase: bevy::input::touch::TouchPhase::Moved,
    });
    app.update();
    assert_eq!(scroll(&app), 100.0, "wheel-down scrolls one entry newer");
    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y: 1.0,
        window: Entity::PLACEHOLDER,
        phase: bevy::input::touch::TouchPhase::Moved,
    });
    app.update();
    assert_eq!(scroll(&app), 0.0, "wheel-up scrolls one entry older");

    for key in [
        KeyCode::Enter,
        KeyCode::Space,
        KeyCode::ArrowLeft,
        KeyCode::ArrowRight,
        KeyCode::Digit2,
    ] {
        press_and_update(&mut app, key);
        assert_eq!(menu(&app).focus, MenuFocus::BacklogButton, "{key:?}");
        assert_eq!(menu(&app).view, MenuView::Backlog, "{key:?}");
        assert!(menu(&app).open, "{key:?}");
        assert_eq!(scroll(&app), 0.0, "{key:?}");
    }

    press_and_update(&mut app, KeyCode::Escape);
    assert!(!menu(&app).open);
    build_pause_tree(&mut app);
    press_and_update(&mut app, KeyCode::KeyL);
    build_pause_tree(&mut app);
    app.update();
    let body = entity_with::<BacklogBody>(&app);
    assert_eq!(
        app.world().get::<ScrollPosition>(body).unwrap().y,
        400.0,
        "reopening opens at the newest entry again"
    );
}

#[test]
fn the_backlog_view_renders_each_entry_kind_and_hides_the_empty_line() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Digit1);
    while !entries(&app)
        .iter()
        .any(|entry| matches!(entry, BacklogEntry::Decision { .. }))
    {
        match wait(&app) {
            Some(Wait::Say { .. }) => press_and_update(&mut app, KeyCode::Space),
            Some(Wait::Choice { .. }) => press_and_update(&mut app, KeyCode::Digit1),
            _ => app.update(),
        }
    }
    press_and_update(&mut app, KeyCode::KeyL);
    build_pause_tree(&mut app);
    let words = all_texts(&app);
    assert!(words
        .iter()
        .any(|text| text == "A letter? Ah... you saw that."));
    assert!(words.iter().any(|text| text == "→ Ask about the letter"));
    assert!(words.iter().any(|text| text == "ace decided"));
    assert!(!words
        .iter()
        .any(|text| text == "Nothing to look back on yet."));
}

#[test]
fn the_narrator_entry_renders_without_a_speaker_and_wraps() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    press_and_update(&mut app, KeyCode::KeyL);
    build_pause_tree(&mut app);
    assert!(all_texts(&app)
        .iter()
        .any(|text| text == "Morning light. A folded letter on the ground, half under a shoe."));
    assert!(
        all_texts(&app).iter().all(|text| text != "Narrator"),
        "a Narrator say entry draws no speaker"
    );
    let prose = app.world().iter_entities().find_map(|entity| {
        (entity.get::<Text>().map(|text| text.0.as_str())
            == Some("Morning light. A folded letter on the ground, half under a shoe."))
        .then(|| entity.get::<TextLayout>().map(|layout| layout.linebreak))
        .flatten()
    });
    assert_eq!(prose, Some(bevy::text::LineBreak::WordOrCharacter));
}

#[test]
fn the_backlog_is_inert_on_the_title_and_while_monitor_owns_input() {
    let pack = temp_pack();
    let mut app = boot_app(pack.path().join("pack"), None);
    assert_eq!(menu(&app).view, MenuView::Title);
    press_and_update(&mut app, KeyCode::KeyL);
    assert_eq!(menu(&app).view, MenuView::Title);
    assert!(menu(&app).open);

    let mut app = app_for_pack(pack.path().join("pack"));
    app.world_mut()
        .resource_mut::<crate::input::InputOwnership>()
        .claim(crate::input::InputClaim("seam-test"));
    press_and_update(&mut app, KeyCode::KeyL);
    assert!(!menu(&app).open);
    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y: 1.0,
        window: Entity::PLACEHOLDER,
        phase: bevy::input::touch::TouchPhase::Moved,
    });
    app.update();
    assert!(!menu(&app).open);
}

#[test]
fn opening_the_backlog_ends_a_running_seen_skip_and_changes_no_file() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.0);
    esc(&mut app);
    click(&mut app, MenuAction::ExitToTitle);
    click(&mut app, MenuAction::ConfirmAccept);
    click(&mut app, MenuAction::NewGame);
    click(&mut app, MenuAction::ConfirmAccept);
    assert_eq!(
        app.world()
            .resource::<crate::read_log::ReadLogState>()
            .arrival_read(),
        Some(true),
        "the restarted entry line is arrival-read"
    );
    press_and_update(&mut app, KeyCode::Tab);
    assert!(skip_on(&app), "Tab engaged seen skip");

    let paths = [
        manual_path(&app),
        autosave_path(&app),
        settings_path(&app),
        read_log_path(&app),
    ];
    let before_files: Vec<Option<Vec<u8>>> =
        paths.iter().map(|path| std::fs::read(path).ok()).collect();
    let before = entries(&app).to_vec();
    press_and_update(&mut app, KeyCode::KeyL);
    assert!(menu(&app).open);
    assert_eq!(menu(&app).view, MenuView::Backlog);
    assert!(!skip_on(&app), "opening the Backlog ends seen skip");
    build_pause_tree(&mut app);
    app.update();
    assert_eq!(entries(&app), before.as_slice());
    press_and_update(&mut app, KeyCode::Escape);
    assert!(!menu(&app).open);
    for (path, bytes) in paths.iter().zip(before_files.iter()) {
        assert_eq!(&std::fs::read(path).ok(), bytes, "{}", path.display());
    }
}
