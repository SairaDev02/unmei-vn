//! The interface events each site sends: one per activation, the most specific
//! one, and none for the moments the spec excludes.
//!
//! `docs/ui-sounds-speaker-style-spec.md` §14 rule 2 makes the sent list an
//! explicit contract ("Each §1 event is sent once at its site, the title's
//! included, and `control.press` only where no other event applies"), which is
//! why these tests read the message queue through the real input harnesses
//! instead of asserting ECS internals (`docs/testing.md` § Application).

use super::*;

/// A pack whose one say-line is followed by a three-option choice, each option
/// leading to a line of its own, so a pick is observable in the script position.
pub(super) fn pack_with_choice() -> tempfile::TempDir {
    temp_custom_pack(
        &[(
            "a",
            "A: entry.\n\
             choice\n\
             \x20 \"One\" -> one\n\
             \x20 \"Two\" -> two\n\
             \x20 \"Three\" -> three\n\
             end\n\
             label one\n\
             A: one.\n\
             label two\n\
             A: two.\n\
             label three\n\
             A: three.\n",
        )],
        None,
        "a",
    )
}

/// Boot the choice pack into play and land on its options, with the events of
/// the journey taken. The pack directory outlives the app, so the autosave a
/// pick arms can actually be written.
fn at_choice() -> (tempfile::TempDir, App) {
    let pack = pack_with_choice();
    let mut app = app_for_pack(pack.path().join("pack"));
    take_interface_events(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    assert!(matches!(wait(&app), Some(Wait::Choice { .. })));
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::LineAdvance],
        "the press advanced the say-line onto the options"
    );
    // The frame that first sees the options: its first option takes focus, and
    // that is the list opening, not a focus move.
    app.update();
    assert_eq!(menu(&app).focus, MenuFocus::Choice(0));
    assert_eq!(
        take_interface_events(&mut app),
        vec![],
        "the option list's first focus is not a focus move"
    );
    (pack, app)
}

#[test]
fn a_pick_sends_the_choice_event_and_the_autosave_its_write() {
    let (_pack, mut app) = at_choice();
    press_and_update(&mut app, KeyCode::Space);
    assert!(
        matches!(wait(&app), Some(Wait::Say { text, .. }) if text == "one."),
        "the pick advanced into its own line, found {:?}",
        wait(&app)
    );
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::ChoicePick, InterfaceEvent::SaveDone],
        "a pick is one event, and the autosave it arms reports its own write"
    );
}

#[test]
fn walking_the_options_is_a_focus_move() {
    let (_pack, mut app) = at_choice();
    press_and_update(&mut app, KeyCode::ArrowDown);
    assert_eq!(menu(&app).focus, MenuFocus::Choice(1));
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::FocusMove]
    );
}

#[test]
fn the_overlay_opening_and_closing_are_surface_events() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    take_interface_events(&mut app);

    esc(&mut app);
    assert!(menu(&app).open);
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::MenuOpen]
    );

    click(&mut app, MenuAction::Resume);
    assert!(!menu(&app).open);
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::MenuClose]
    );
}

#[test]
fn an_activation_owns_its_frame_so_one_press_is_one_event() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    esc(&mut app);
    take_interface_events(&mut app);

    click(&mut app, MenuAction::SetMode(MenuMode::Load));
    assert_eq!(menu(&app).focus, MenuFocus::LoadTab);
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::ControlPress],
        "the tab press is the frame's one event, not a press and a focus move"
    );
}

#[test]
fn a_view_back_one_level_sends_a_back_event() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    esc(&mut app);
    click(&mut app, MenuAction::OpenSettings);
    assert_eq!(menu(&app).view, MenuView::Settings);
    take_interface_events(&mut app);

    esc(&mut app);
    assert_eq!(menu(&app).view, MenuView::Slots);
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::MenuBack]
    );
}

#[test]
fn the_first_focus_of_an_opening_surface_is_not_a_focus_move() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    esc(&mut app);
    take_interface_events(&mut app);

    click(&mut app, MenuAction::OpenSettings);
    assert_eq!(menu(&app).view, MenuView::Settings);
    assert_eq!(menu(&app).focus, MenuFocus::AudioMaster);
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::ControlPress],
        "opening Settings is one activation, and its first focus is silent"
    );

    focus_down(&mut app, 1);
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::FocusMove]
    );
}

#[test]
fn the_title_sounds_its_walk_but_not_its_first_focus() {
    let pack = temp_pack();
    let mut app = boot_app(pack.path().join("pack"), None);
    assert_eq!(menu(&app).focus, MenuFocus::TitleNewGame);
    assert_eq!(
        take_interface_events(&mut app),
        vec![],
        "the title's own first focus is silent"
    );

    press_and_update(&mut app, KeyCode::ArrowDown);
    assert_eq!(menu(&app).focus, MenuFocus::TitleSettings);
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::FocusMove]
    );
}

#[test]
fn raising_a_confirm_sends_the_press_and_then_the_dialog() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    esc(&mut app);
    take_interface_events(&mut app);

    click(&mut app, MenuAction::ExitToTitle);
    assert_eq!(menu(&app).confirm, Some(ConfirmKind::ExitToTitle));
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::ControlPress, InterfaceEvent::ConfirmShow],
        "the activation is the press, and the dialog that follows is its own event"
    );
}

#[test]
fn a_press_that_completes_a_reveal_is_not_an_advance() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.02);
    render_dialogue(&mut app);
    take_interface_events(&mut app);

    press_and_update(&mut app, KeyCode::Space);
    assert_eq!(
        take_interface_events(&mut app),
        vec![],
        "a press that only completes the reveal advances nothing"
    );

    press_and_update(&mut app, KeyCode::Space);
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::LineAdvance]
    );
}

#[test]
fn auto_reports_the_advance_it_makes() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    enable_auto(&mut app);
    take_interface_events(&mut app);
    let start = wait(&app);
    assert!(start.is_some());

    advance_time(&mut app, 1.9);
    tick_auto(&mut app);
    assert_eq!(wait(&app), start);
    assert_eq!(take_interface_events(&mut app), vec![]);

    advance_time(&mut app, 0.2);
    tick_auto(&mut app);
    assert_ne!(wait(&app), start, "the say advances at the dwell's end");
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::LineAdvance]
    );
}

#[test]
fn text_skip_advances_without_an_event() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    let start = wait(&app);
    assert!(start.is_some());
    take_interface_events(&mut app);

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ControlLeft);
    tick_update(&mut app);
    advance_time(&mut app, 0.05);
    tick_update(&mut app);

    assert_ne!(wait(&app), start, "skip advanced the say-line");
    assert_eq!(
        take_interface_events(&mut app),
        vec![],
        "a skip advance never sends the line event (spec §14 rule 3)"
    );
}

#[test]
fn a_save_over_an_empty_slot_reports_its_press_and_the_write() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    esc(&mut app);
    take_interface_events(&mut app);

    click(&mut app, MenuAction::Card(0));
    assert!(manual_path(&app).exists(), "the slot file was written");
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::ControlPress, InterfaceEvent::SaveDone],
        "the card is the press, and the write it completes is save.done"
    );
}

#[test]
fn a_failed_save_reports_only_its_press() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    esc(&mut app);
    take_interface_events(&mut app);
    std::fs::create_dir_all(manual_path(&app)).expect("a directory where the save must go");

    click(&mut app, MenuAction::Card(0));
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::ControlPress],
        "a failed save is silent (spec §1 save.done)"
    );
}

/// Write an importable legacy save beside the app's pack: the captured session
/// under the legacy file's name, with no stamp.
fn write_legacy(app: &App) {
    let runtime = app.world().resource::<Runtime>();
    let mut save = SaveFile::capture(&runtime.runner, &runtime.staging);
    save.saved_at = None;
    save::write_save(&save::legacy_save_path_for(runtime.runner.pack()), &save).unwrap();
}

/// An app in play whose pack has an importable legacy save, with the contents
/// page open on save mode, where the Legacy card shows.
fn at_legacy_card() -> (tempfile::TempDir, App) {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    write_legacy(&app);
    {
        let pack = app.world().resource::<Runtime>().runner.pack().clone();
        app.world_mut().resource_mut::<MenuState>().refresh(&pack);
    }
    esc(&mut app);
    (pack, app)
}

#[test]
fn a_legacy_import_reports_its_press_and_the_write() {
    let (_pack, mut app) = at_legacy_card();
    click(&mut app, MenuAction::LegacyImport);
    take_interface_events(&mut app);

    click(&mut app, MenuAction::LegacyTarget(Slot::Manual(1)));
    assert!(manual_path(&app).exists(), "the import wrote the slot");
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::ControlPress, InterfaceEvent::SaveDone],
        "the pick is the press, and the slot it writes is save.done"
    );
}

#[test]
fn a_failed_legacy_import_reports_only_its_press() {
    let (_pack, mut app) = at_legacy_card();
    std::fs::create_dir_all(manual_path(&app)).expect("a directory where the slot must go");
    click(&mut app, MenuAction::LegacyImport);
    take_interface_events(&mut app);

    click(&mut app, MenuAction::LegacyTarget(Slot::Manual(1)));
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::ControlPress],
        "a failed import is silent (spec §1 save.done)"
    );
}

#[test]
fn a_shortcut_save_reports_the_write() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    take_interface_events(&mut app);

    press_and_update(&mut app, KeyCode::F5);
    assert!(manual_path(&app).exists());
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::SaveDone]
    );
}

#[test]
fn a_shortcut_load_reports_the_completion_and_a_failed_one_is_silent() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    take_interface_events(&mut app);

    press_and_update(&mut app, KeyCode::F9);
    assert_eq!(
        take_interface_events(&mut app),
        vec![],
        "there is no save to load yet, so the failed load is silent"
    );

    press_and_update(&mut app, KeyCode::F5);
    take_interface_events(&mut app);
    press_and_update(&mut app, KeyCode::F9);
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::LoadDone]
    );
}

#[test]
fn an_overlay_load_reports_its_press_and_the_completion() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    press_and_update(&mut app, KeyCode::F5);
    esc(&mut app);
    click(&mut app, MenuAction::SetMode(MenuMode::Load));
    take_interface_events(&mut app);

    click(&mut app, MenuAction::Card(0));
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::ControlPress, InterfaceEvent::ConfirmShow]
    );

    click(&mut app, MenuAction::ConfirmAccept);
    assert!(!menu(&app).open, "the accepted load closed the overlay");
    assert_eq!(
        take_interface_events(&mut app),
        vec![
            InterfaceEvent::ControlPress,
            InterfaceEvent::LoadDone,
            InterfaceEvent::MenuClose,
        ],
        "the answer is the press, the restore it completes is load.done, and the \n         overlay it closes is the surface event"
    );
}

#[test]
fn a_resolved_decision_reports_its_event() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    {
        let mut runtime = app.world_mut().resource_mut::<Runtime>();
        drive_runner_to_decision(&mut runtime);
    }
    take_interface_events(&mut app);

    app.update();
    app.update();
    assert!(
        matches!(wait(&app), Some(Wait::Say { .. })),
        "the author fallback landed, found {:?}",
        wait(&app)
    );
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::DecisionResolve],
        "a fallback resolution is a resolution"
    );
}

#[test]
fn the_quick_rows_save_door_opens_the_overlay() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    take_interface_events(&mut app);

    click(&mut app, MenuAction::QuickSave);
    assert!(menu(&app).open, "the quick row's Save opened the page");
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::MenuOpen]
    );
}

#[test]
fn a_title_door_back_to_the_title_is_the_back_event() {
    let pack = temp_pack();
    let mut app = boot_app(pack.path().join("pack"), None);
    take_interface_events(&mut app);
    click(&mut app, MenuAction::OpenSettings);
    assert_eq!(menu(&app).view, MenuView::Settings);
    take_interface_events(&mut app);

    esc(&mut app);
    assert_eq!(menu(&app).view, MenuView::Title);
    assert_eq!(
        take_interface_events(&mut app),
        vec![InterfaceEvent::MenuBack],
        "the title's Settings door backs out to the title"
    );
}
