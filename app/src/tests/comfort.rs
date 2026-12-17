use super::*;
use crate::presentation::settings_view::SettingsTrack;
use crate::settings::TrackControl;

#[test]
fn at_instant_the_say_line_is_whole_on_the_first_frame_and_a_press_advances() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    let (speaker, text) = say_parts(&app);
    assert_eq!(app.world().resource::<SettingsState>().text_speed(), 0.0);

    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), text);
    assert_eq!(
        drawn_speaker(&app),
        None,
        "a narration line draws no name tab"
    );
    assert_eq!(speaker, "Narrator");
    assert!(
        app.world().resource::<TextReveal>().is_complete(0.0),
        "Instant positions the whole line with no partial state"
    );

    let before = app.world().resource::<Runtime>().runner.wait().cloned();
    press_and_update(&mut app, KeyCode::Space);
    assert_ne!(
        app.world().resource::<Runtime>().runner.wait().cloned(),
        before,
        "an Instant line has no reveal for a press to consume"
    );
}

#[test]
fn a_reveal_advances_with_simulated_time_and_keeps_the_prefix_whole() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.02);
    let (speaker, full) = say_parts(&app);
    assert_eq!(speaker, "Narrator", "the entry line is narration");

    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), "", "the first frame reveals nothing");
    assert_eq!(drawn_speaker(&app), None, "narration draws no name tab");

    advance_time(&mut app, 0.5);
    render_dialogue(&mut app);
    let partial = drawn_prose(&app);
    assert!(
        !partial.is_empty() && full.starts_with(&partial),
        "a char prefix: {partial}"
    );

    advance_time(&mut app, 2.0);
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), full);
}

#[test]
fn a_fifty_char_reveal_takes_about_a_second_and_never_splits_a_codepoint() {
    let mut reveal = TextReveal::default();
    let text = "é".repeat(50);
    let wait = Some(Wait::Say {
        speaker: "Narrator".to_string(),
        text: text.clone(),
    });
    reveal.arm(&wait, 0.02);
    let say = wait.clone().unwrap();

    reveal.advance(0.99, &say, 0.02);
    assert!(
        reveal.chars_shown(0.02) < 50,
        "not yet whole just under a second"
    );
    reveal.advance(0.02, &say, 0.02);
    assert!(reveal.is_complete(0.02), "whole at ~1 s of 0.02 s/char");

    // Re-run the reveal from zero, one step at a time: every intermediate
    // render is a real `chars()` prefix, so a multi-byte char never splits.
    let mut stepwise = TextReveal::default();
    stepwise.arm(&wait, 0.02);
    let mut previous = 0;
    for _ in 0..60 {
        stepwise.advance(0.02, &say, 0.02);
        let rendered = crate::presentation::play::rendered_line(&wait, &stepwise, 0.02);
        let body = rendered.strip_prefix("Narrator: ").expect("prefix whole");
        let count = body.chars().count();
        assert!(text.starts_with(body), "never a mid-codepoint slice");
        assert!(count >= previous, "the reveal never runs backwards");
        previous = count;
    }
    assert_eq!(previous, 50);

    // A pace change mid-line alters the rate going forward but never rolls
    // already-revealed characters back (the progress is stored in characters).
    let mut slowed = TextReveal::default();
    slowed.arm(&wait, 0.02);
    slowed.advance(0.5, &say, 0.02);
    assert_eq!(slowed.chars_shown(0.02), 25);
    slowed.advance(0.0, &say, 0.08);
    assert_eq!(slowed.chars_shown(0.08), 25, "slowing never retreats");
}

#[test]
fn each_ladder_step_scales_a_lines_reveal_time_by_its_speakers_pace() {
    for (step, base) in settings::TEXT_SPEED_LADDER {
        for (speaker, pace) in [("Narrator", 2.0_f32), ("Ace", 0.5_f32)] {
            let pack = speaker_pace_pack(&[(speaker, pace)]);
            let mut app = app_for_pack(pack.path().join("pack"));
            if speaker == "Ace" {
                press_and_update(&mut app, KeyCode::Space);
            }
            let (who, text) = say_parts(&app);
            assert_eq!(who, speaker, "{step}: the parked line is {speaker}'s");
            set_text_speed(&mut app, base);
            render_dialogue(&mut app);
            if base <= 0.0 {
                assert_eq!(
                    drawn_prose(&app),
                    text,
                    "{step}: {speaker} is whole at once"
                );
                continue;
            }
            let expected = base * pace * text.chars().count() as f32;
            advance_time(&mut app, expected * 0.95);
            render_dialogue(&mut app);
            assert_ne!(
                drawn_prose(&app),
                text,
                "{step}: {speaker} at pace {pace} is still revealing at 0.95 of {expected} s"
            );
            advance_time(&mut app, expected * 0.1);
            render_dialogue(&mut app);
            assert_eq!(
                drawn_prose(&app),
                text,
                "{step}: {speaker} at pace {pace} is whole by 1.05 of {expected} s"
            );
        }
    }
}

#[test]
fn instant_stays_instant_whatever_a_speakers_pace() {
    for pace in [0.5_f32, 1.0, 1.5, 2.0] {
        let instant = settings::paced_text_speed(0.0, pace);
        assert_eq!(instant, 0.0, "Instant at pace {pace}");
        assert!(instant.is_finite(), "Instant at pace {pace} is a number");
        assert!(settings::paced_text_speed(0.02, pace) > 0.0);
    }
    assert!((settings::paced_text_speed(0.02, 2.0) - 0.04).abs() < 1e-6);
    assert!((settings::paced_text_speed(0.02, 0.5) - 0.01).abs() < 1e-6);
}

#[test]
fn a_press_mid_reveal_completes_a_slow_speakers_line_and_is_consumed() {
    let pack = speaker_pace_pack(&[("Narrator", 2.0)]);
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.02);
    render_dialogue(&mut app);
    let before = wait(&app);
    let (_, full) = say_parts(&app);
    advance_time(&mut app, 0.02 * full.chars().count() as f32 * 1.2);
    render_dialogue(&mut app);
    assert_ne!(
        drawn_prose(&app),
        full,
        "still revealing past the player's own pace"
    );

    press_and_update(&mut app, KeyCode::Space);
    assert_eq!(
        wait(&app),
        before,
        "the completing press is consumed, never an advance"
    );
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), full, "the line completes in place");

    press_and_update(&mut app, KeyCode::Space);
    assert_ne!(wait(&app), before, "the next press advances");
}

#[test]
fn two_identical_lines_by_different_speakers_reveal_at_their_own_paces() {
    let pack = speaker_pace_pack(&[("Narrator", 2.0), ("Ace", 0.5)]);
    let root = pack.path().join("pack");
    std::fs::write(
        root.join("scenes/first_meeting.unmei"),
        "bg school_gate\nNarrator: Same words.\nAce: Same words.\n",
    )
    .unwrap();
    let mut app = app_for_pack(root);
    set_text_speed(&mut app, 0.02);
    let (speaker, text) = say_parts(&app);
    assert_eq!(
        (speaker.as_str(), text.as_str()),
        ("Narrator", "Same words.")
    );
    let chars = text.chars().count() as f32;
    let slow = 0.02 * 2.0 * chars;
    let fast = 0.02 * 0.5 * chars;

    render_dialogue(&mut app);
    advance_time(&mut app, slow * 0.7);
    render_dialogue(&mut app);
    assert_ne!(
        drawn_prose(&app),
        text,
        "the slow speaker is still revealing"
    );
    advance_time(&mut app, slow * 0.4);
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), text, "whole at the slow speaker's pace");

    press_and_update(&mut app, KeyCode::Space);
    let (speaker, second) = say_parts(&app);
    assert_eq!(speaker, "Ace");
    assert_eq!(second, text, "the two lines share their words");
    render_dialogue(&mut app);
    assert_eq!(
        drawn_prose(&app),
        "",
        "the second line re-arms from its first character"
    );
    advance_time(&mut app, fast * 0.7);
    render_dialogue(&mut app);
    assert_ne!(
        drawn_prose(&app),
        text,
        "the fast speaker is still revealing"
    );
    advance_time(&mut app, fast * 0.4);
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), text, "whole at the fast speaker's pace");
}

#[test]
fn a_press_mid_reveal_completes_the_line_and_is_consumed() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.02);

    let before = app.world().resource::<Runtime>().runner.wait().cloned();
    render_dialogue(&mut app);
    let (_, full) = say_parts(&app);
    assert!(!app.world().resource::<TextReveal>().is_complete(0.02));

    press_and_update(&mut app, KeyCode::Space);
    assert_eq!(
        app.world().resource::<Runtime>().runner.wait().cloned(),
        before,
        "the completing press is consumed, never an advance"
    );
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), full);

    press_and_update(&mut app, KeyCode::Space);
    assert_ne!(
        app.world().resource::<Runtime>().runner.wait().cloned(),
        before,
        "the next press advances"
    );
}

#[test]
fn a_left_click_mid_reveal_completes_and_is_consumed_like_a_key() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.02);

    let before = app.world().resource::<Runtime>().runner.wait().cloned();
    render_dialogue(&mut app);
    let (_, full) = say_parts(&app);

    click_and_update(&mut app);
    assert_eq!(
        app.world().resource::<Runtime>().runner.wait().cloned(),
        before,
        "the click completes rather than advances"
    );
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), full);

    click_and_update(&mut app);
    assert_ne!(
        app.world().resource::<Runtime>().runner.wait().cloned(),
        before,
        "the next click advances"
    );
}

#[test]
fn the_decision_placeholder_and_end_marker_never_reveal() {
    let reveal = TextReveal::default();
    let decision = Some(Wait::Decision {
        npc_id: "ace".to_string(),
        question: "greet".to_string(),
        prefix: "reply".to_string(),
    });
    assert_eq!(
        crate::presentation::play::rendered_line(&decision, &reveal, 0.02),
        "ace is deciding…"
    );
    assert_eq!(
        crate::presentation::play::rendered_line(&None, &reveal, 0.02),
        "— end of scene —"
    );
    let choice = Some(Wait::Choice {
        options: vec![("Ask".to_string(), "ask".to_string())],
    });
    assert_eq!(
        crate::presentation::play::rendered_line(&choice, &reveal, 0.02),
        ""
    );
}

#[test]
fn a_say_wait_restored_from_a_slot_re_reveals_from_the_first_character() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.02);

    press_and_update(&mut app, KeyCode::Space);
    render_dialogue(&mut app);
    advance_time(&mut app, 0.5);
    render_dialogue(&mut app);
    let (_, full) = say_parts(&app);
    let partial = drawn_prose(&app);
    assert_ne!(partial, full, "mid-reveal");

    press_and_update(&mut app, KeyCode::F5);
    press_and_update(&mut app, KeyCode::F9);
    render_dialogue(&mut app);
    assert_eq!(
        drawn_prose(&app),
        "",
        "a load re-arms the reveal at the first character"
    );
    assert!(!app.world().resource::<TextReveal>().is_complete(0.02));
}

#[test]
fn the_overlay_freezes_the_reveal_and_resumes_where_it_stopped() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.02);

    render_dialogue(&mut app);
    advance_time(&mut app, 0.5);
    render_dialogue(&mut app);
    let frozen_text = drawn_prose(&app);
    let shown_before = app.world().resource::<TextReveal>().chars_shown(0.02);
    assert!(shown_before > 0);

    esc(&mut app);
    assert!(menu(&app).open);
    advance_time(&mut app, 5.0);
    render_dialogue(&mut app);
    assert_eq!(
        app.world().resource::<TextReveal>().chars_shown(0.02),
        shown_before,
        "the reveal clock is frozen while the overlay is open"
    );
    assert_eq!(
        drawn_prose(&app),
        "",
        "§4's page is opaque and draws no play frame behind it"
    );

    esc(&mut app);
    assert!(!menu(&app).open);
    advance_time(&mut app, 0.5);
    render_dialogue(&mut app);
    assert!(
        app.world().resource::<TextReveal>().chars_shown(0.02) > shown_before,
        "closing resumes from where it stopped"
    );
    assert!(
        drawn_prose(&app).starts_with(&frozen_text),
        "the same line comes back, from where it stopped"
    );
}

#[test]
fn the_text_speed_control_walks_the_named_ladder_and_persists_on_leave() {
    let pack = temp_pack();
    let pack_root = pack.path().join("pack");
    let mut app = app_for_pack(pack_root.clone());
    open_settings(&mut app);
    focus_down(&mut app, 6); // Master -> Text speed
    assert_eq!(menu(&app).focus, MenuFocus::TextSpeed);
    assert_eq!(
        settings_switch_text(&mut app, SettingsLabelKind::TextSpeed),
        "Instant"
    );

    for name in ["Fast", "Normal", "Slow", "Slowest"] {
        press_and_update(&mut app, KeyCode::ArrowRight);
        assert_eq!(
            settings_switch_text(&mut app, SettingsLabelKind::TextSpeed),
            name
        );
    }
    press_and_update(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        settings_switch_text(&mut app, SettingsLabelKind::TextSpeed),
        "Slowest",
        "clamped at the slowest step"
    );
    press_and_update(&mut app, KeyCode::ArrowLeft);
    assert_eq!(
        settings_switch_text(&mut app, SettingsLabelKind::TextSpeed),
        "Slow"
    );

    click(&mut app, MenuAction::TextSpeed);
    assert_eq!(menu(&app).focus, MenuFocus::TextSpeed);
    assert_eq!(
        settings_switch_text(&mut app, SettingsLabelKind::TextSpeed),
        "Slow",
        "the injected click does not press the mouse, so it changes no value"
    );

    assert!(
        !settings_path(&app).exists(),
        "no write while the view is open"
    );
    press_and_update(&mut app, KeyCode::Escape); // leave -> flush
    assert_eq!(
        settings::load(&pack_root).settings.play.text_speed,
        Some(0.04)
    );
}

const TEXT_SPEED_TRACK_CENTRE: Vec2 = Vec2::new(640.0, 400.0);

/// The track's declared size, read from the node the row builder spawned.
fn declared_track_size(app: &App, track: Entity) -> Vec2 {
    let node = app
        .world()
        .entity(track)
        .get::<Node>()
        .expect("the text-speed track has a layout node");
    let axis = |value: Val, axis: &str| match value {
        Val::Px(px) => px,
        other => panic!("the track's {axis} is {other:?}, not a fixed size"),
    };
    Vec2::new(axis(node.width, "width"), axis(node.height, "height"))
}

/// The Settings row and track node for the text-speed control.
fn text_speed_entities(app: &mut App) -> (Entity, Entity) {
    let world = app.world_mut();
    let row = {
        let mut query = world.query::<(Entity, &MenuAction)>();
        query
            .iter(world)
            .find(|(_, action)| **action == MenuAction::TextSpeed)
            .map(|(entity, _)| entity)
            .expect("the text-speed row exists")
    };
    let track = {
        let mut query = world.query::<(Entity, &SettingsTrack)>();
        query
            .iter(world)
            .find(|(_, track)| track.control == TrackControl::TextSpeed)
            .map(|(entity, _)| entity)
            .expect("the text-speed track exists")
    };
    (row, track)
}

/// Press the text-speed track at `fraction` of its width, the pointer path a
/// player takes: the drag starts on the row's `Interaction::Pressed` and the
/// cursor's x on the laid-out track names the step.
///
/// The three layout components are what `settings_drag` reads, and a headless
/// app never computes them, so the test supplies them from the node's declared
/// size.
fn press_text_speed_track(
    app: &mut App,
    window: Entity,
    row: Entity,
    track: Entity,
    fraction: f32,
) {
    let size = declared_track_size(app, track);
    app.world_mut().entity_mut(track).insert((
        bevy::ui::ComputedNode { size, ..default() },
        bevy::ui::ComputedUiRenderTargetInfo::default(),
        bevy::ui::UiGlobalTransform::from_translation(TEXT_SPEED_TRACK_CENTRE),
    ));
    let offset = (fraction - 0.5) * size.x;
    app.world_mut()
        .entity_mut(window)
        .get_mut::<Window>()
        .expect("the primary window")
        .set_cursor_position(Some(TEXT_SPEED_TRACK_CENTRE + Vec2::new(offset, 0.0)));
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.world_mut().entity_mut(row).insert(Interaction::Pressed);
    step_input(app);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .release(MouseButton::Left);
    step_input(app);
}

#[test]
fn a_press_on_the_text_speed_track_lands_on_the_step_under_the_pointer() {
    let pack = temp_pack();
    let pack_root = pack.path().join("pack");
    let (mut app, window) = boot_widget_input_app(pack_root.clone());
    app.init_resource::<crate::presentation::MenuBuilt>();
    app.add_systems(Update, crate::presentation::sync_menu_ui);
    enter_play_with_input(&mut app);
    tap_key(&mut app, KeyCode::Escape);
    click_input(&mut app, MenuAction::OpenSettings);
    step_input(&mut app);
    assert_eq!(menu(&app).view, MenuView::Settings);
    let (row, track) = text_speed_entities(&mut app);
    assert_eq!(
        settings_switch_text(&mut app, SettingsLabelKind::TextSpeed),
        "Instant"
    );

    for (fraction, step) in [(0.25, "Fast"), (0.75, "Slow"), (1.0, "Slowest")] {
        press_text_speed_track(&mut app, window, row, track, fraction);
        assert_eq!(
            settings_switch_text(&mut app, SettingsLabelKind::TextSpeed),
            step,
            "a press at {fraction} of the track lands on {step}"
        );
    }

    assert!(
        !settings_path(&app).exists(),
        "no write while the view is open"
    );
    tap_key(&mut app, KeyCode::Escape);
    assert_eq!(
        settings::load(&pack_root).settings.play.text_speed,
        Some(0.08)
    );
}

#[test]
fn auto_advances_an_instant_line_two_seconds_after_it_parks() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    enable_auto(&mut app);
    let start = wait(&app);
    assert!(start.is_some());

    advance_time(&mut app, 1.9);
    tick_auto(&mut app);
    assert_eq!(wait(&app), start, "1.9 s is short of the dwell");

    advance_time(&mut app, 0.2);
    tick_auto(&mut app);
    assert_ne!(wait(&app), start, "the say advances at 2.0 s");
}

#[test]
fn auto_waits_for_the_reveal_and_then_dwells_two_seconds() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.02);
    render_dialogue(&mut app); // arm the reveal for the parked line
    enable_auto(&mut app);

    // A tick while the line is still revealing must not start the countdown. If
    // it did, the 1.9 s below would fire the say early.
    advance_time(&mut app, 0.5);
    tick_auto(&mut app);
    let line = wait(&app);
    assert!(line.is_some(), "the line is still parked");

    // This span finishes the reveal; the dwell begins exactly at its end.
    advance_time(&mut app, 1.9);
    tick_auto(&mut app);
    assert_eq!(
        wait(&app),
        line,
        "the dwell starts only when the reveal ends"
    );

    advance_time(&mut app, 1.9);
    tick_auto(&mut app);
    assert_eq!(
        wait(&app),
        line,
        "the whole dwell runs from the reveal's end"
    );

    advance_time(&mut app, 0.2);
    tick_auto(&mut app);
    assert_ne!(wait(&app), line, "2.0 s after a completed reveal");
}

/// Auto's dwell for a parked say-line whose reveal takes `reveal` seconds: the
/// countdown starts only once the reveal is whole and lasts 2.0 s from there.
fn assert_auto_dwell_follows_the_reveal(app: &mut App, reveal: f32) {
    enable_auto(app);
    let line = wait(app);
    assert!(line.is_some(), "a say-line is parked");
    if reveal > 0.0 {
        advance_time(app, reveal - 0.1);
        tick_auto(app);
        assert_eq!(
            wait(app),
            line,
            "a tick before the reveal ends starts nothing"
        );
        advance_time(app, 0.2);
    }
    tick_auto(app);
    advance_time(app, 1.9);
    tick_auto(app);
    assert_eq!(wait(app), line, "1.9 s into the 2.0 s dwell holds");
    advance_time(app, 0.2);
    tick_auto(app);
    assert_ne!(
        wait(app),
        line,
        "the line advances 2.0 s after the reveal ends"
    );
}

#[test]
fn auto_dwells_two_seconds_after_each_speakers_reveal_and_a_slow_speaker_reaches_it_later() {
    let pack = speaker_pace_pack(&[("Narrator", 2.0), ("Ace", 0.5)]);
    let root = pack.path().join("pack");

    let mut slow = app_for_pack(root.clone());
    let (speaker, narration) = say_parts(&slow);
    assert_eq!(speaker, "Narrator");
    set_text_speed(&mut slow, 0.02);
    render_dialogue(&mut slow);
    let slow_reveal = 0.02 * 2.0 * narration.chars().count() as f32;
    assert_auto_dwell_follows_the_reveal(&mut slow, slow_reveal);

    let mut fast = app_for_pack(root.clone());
    press_and_update(&mut fast, KeyCode::Space);
    let (speaker, line) = say_parts(&fast);
    assert_eq!(speaker, "Ace");
    set_text_speed(&mut fast, 0.02);
    render_dialogue(&mut fast);
    let fast_reveal = 0.02 * 0.5 * line.chars().count() as f32;
    assert_auto_dwell_follows_the_reveal(&mut fast, fast_reveal);

    assert!(
        slow_reveal > fast_reveal,
        "a slow speaker's line reaches its dwell later"
    );

    let mut instant = app_for_pack(root);
    set_text_speed(&mut instant, 0.0);
    render_dialogue(&mut instant);
    assert_auto_dwell_follows_the_reveal(&mut instant, 0.0);
}

#[test]
fn auto_dwells_two_seconds_after_the_speed_leaves_instant_on_a_parked_line() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    render_dialogue(&mut app);
    enable_auto(&mut app);
    let line = wait(&app);
    let text = say_parts(&app).1;

    set_text_speed(&mut app, 0.02);
    render_dialogue(&mut app);
    assert_eq!(
        drawn_prose(&app),
        text,
        "the parked line stays drawn in full"
    );
    tick_auto(&mut app);

    advance_time(&mut app, 1.9);
    tick_auto(&mut app);
    assert_eq!(wait(&app), line, "1.9 s is short of the dwell");

    advance_time(&mut app, 0.2);
    tick_auto(&mut app);
    assert_ne!(
        wait(&app),
        line,
        "the say advances 2.0 s after it was whole"
    );
}

#[test]
fn leaving_a_pace_for_instant_mid_line_completes_the_line_at_once() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    set_text_speed(&mut app, 0.02);
    render_dialogue(&mut app);
    advance_time(&mut app, 0.1);
    let (_speaker, text) = say_parts(&app);
    render_dialogue(&mut app);
    assert_ne!(drawn_prose(&app), text);

    set_text_speed(&mut app, 0.0);
    render_dialogue(&mut app);
    assert_eq!(drawn_prose(&app), text);
    assert!(app.world().resource::<TextReveal>().is_complete(0.0));
}

#[test]
fn a_manual_advance_onto_an_identical_line_restarts_the_dwell() {
    let pack = temp_pack();
    let pack_root = pack.path().join("pack");
    // Two consecutive identical say-lines are indistinguishable by their
    // `Wait` (the recorded reveal quirk), but they are distinct parks with
    // distinct `pc`, so the second must get its own full dwell.
    std::fs::write(
        pack_root.join("scenes/first_meeting.unmei"),
        "bg school_gate\nplay music_morning\nAce: Same line.\nAce: Same line.\nNarrator: End.\n",
    )
    .unwrap();
    let mut app = app_for_pack(pack_root);
    enable_auto(&mut app);
    let first = wait(&app).expect("the first say parks");

    advance_time(&mut app, 1.5);
    tick_auto(&mut app); // ~0.5 s left on the first line
    press_and_update(&mut app, KeyCode::Space);
    let second = wait(&app).expect("the duplicate say parks");
    assert_eq!(
        second, first,
        "the two lines really are identical to the waiter"
    );

    advance_time(&mut app, 1.9);
    tick_auto(&mut app);
    assert_eq!(
        wait(&app),
        Some(second),
        "the duplicate line gets a fresh full 2.0 s"
    );
}

#[test]
fn a_manual_advance_during_the_dwell_restarts_the_full_two_seconds() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    enable_auto(&mut app);
    let first = wait(&app).expect("parked on the entry say");

    advance_time(&mut app, 1.5);
    tick_auto(&mut app); // ~0.5 s left on the first line

    // The manual press lands on the next line; its dwell starts at full again.
    press_and_update(&mut app, KeyCode::Space);
    let second = wait(&app).expect("parked on the next say");
    assert_ne!(second, first);

    advance_time(&mut app, 1.9);
    tick_auto(&mut app);
    assert_eq!(
        wait(&app),
        Some(second.clone()),
        "no remainder carried into the new line"
    );

    advance_time(&mut app, 0.2);
    tick_auto(&mut app);
    assert_ne!(wait(&app), Some(second), "a full 2.0 s on the new line");
}

#[test]
fn auto_holds_at_a_choice_wait_and_never_chooses() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    enable_auto(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Space);
    assert!(matches!(wait(&app), Some(Wait::Choice { .. })));

    let before = parked_position(&app);
    for _ in 0..3 {
        advance_time(&mut app, 5.0);
        tick_auto(&mut app);
    }
    assert_eq!(
        parked_position(&app),
        before,
        "auto never calls choose at a choice-wait"
    );
}

#[test]
fn auto_holds_at_a_decision_wait_and_never_touches_the_resolver() {
    let fake = FakeResolver::new(model_answer("cold"));
    let (mut app, _dir) = app_parked_on_decision(&fake);
    enable_auto(&mut app);
    assert!(auto_on(&app));
    assert_eq!(fake.calls(), 1, "the parked request was spawned once");

    let before = parked_position(&app);
    for _ in 0..3 {
        advance_time(&mut app, 5.0);
        tick_auto(&mut app);
    }
    assert_eq!(
        parked_position(&app),
        before,
        "auto never resolves or advances a decision-wait"
    );
    assert_eq!(fake.calls(), 1, "auto never starts another request");
}

#[test]
fn auto_holds_at_the_end_of_the_scene() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    enable_auto(&mut app);
    play_to_end(&mut app);
    let before = parked_position(&app);
    assert!(before.1.is_none(), "the script ended");

    for _ in 0..3 {
        advance_time(&mut app, 5.0);
        tick_auto(&mut app);
    }
    assert_eq!(parked_position(&app), before, "nothing left to advance");
}

#[test]
fn a_slow_real_frame_does_not_spend_the_auto_dwell() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    enable_auto(&mut app);
    tick_update(&mut app);
    advance_time(&mut app, 1.5);
    tick_update(&mut app);
    let line = wait(&app);

    esc(&mut app);
    std::thread::sleep(std::time::Duration::from_millis(300));
    esc(&mut app);
    assert!(!menu(&app).open);
    advance_time(&mut app, 0.4);
    tick_update(&mut app);
    assert_eq!(wait(&app), line, "wall time must not spend the dwell");
}

#[test]
fn the_overlay_freezes_the_auto_dwell_without_accumulating() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    enable_auto(&mut app);
    tick_update(&mut app); // start the dwell
    advance_time(&mut app, 1.5);
    tick_update(&mut app); // ~0.5 s left
    let line = wait(&app);
    assert!(line.is_some());

    esc(&mut app);
    assert!(menu(&app).open);
    for _ in 0..3 {
        advance_time(&mut app, 2.0);
        tick_update(&mut app);
    }
    assert_eq!(wait(&app), line, "no dwell fires while the overlay is open");

    esc(&mut app);
    assert!(!menu(&app).open);
    advance_time(&mut app, 0.4);
    tick_update(&mut app);
    assert_eq!(wait(&app), line, "the dwell resumes from where it stopped");
    advance_time(&mut app, 0.3);
    tick_update(&mut app);
    assert_ne!(wait(&app), line, "the remaining ~0.5 s completes");
}

#[test]
fn the_auto_hotkey_and_settings_switch_stay_in_sync_and_flush_later() {
    let pack = temp_pack();
    let pack_root = pack.path().join("pack");
    let mut app = app_for_pack(pack_root.clone());

    press_and_update(&mut app, KeyCode::KeyA);
    assert!(auto_on(&app));
    assert!(app.world().resource::<SettingsState>().dirty);
    assert!(
        !settings_path(&app).exists(),
        "there is no write on key press"
    );

    open_settings(&mut app);
    assert_eq!(
        settings_switch_text(&mut app, SettingsLabelKind::Auto),
        "On",
        "the switch reflects the hotkey without a reopen"
    );

    // The Settings switch and the hotkey share one toggle.
    focus_down(&mut app, 7); // Master -> PlayAuto
    assert_eq!(menu(&app).focus, MenuFocus::PlayAuto);
    press_and_update(&mut app, KeyCode::Enter);
    assert!(!auto_on(&app), "the switch turns auto off");
    press_and_update(&mut app, KeyCode::Enter);
    assert!(auto_on(&app));

    // Leaving Settings is a flush point: the pending toggle lands.
    press_and_update(&mut app, KeyCode::Escape);
    assert!(!app.world().resource::<SettingsState>().dirty);
    assert!(settings::load(&pack_root).settings.play.auto);
}

#[test]
fn a_is_inert_at_a_choice_wait_and_ignored_while_the_overlay_is_open() {
    let pack = temp_pack();
    let pack_root = pack.path().join("pack");
    let mut app = app_for_pack(pack_root.clone());

    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Space);
    assert!(matches!(wait(&app), Some(Wait::Choice { .. })));
    press_and_update(&mut app, KeyCode::KeyA);
    assert!(!auto_on(&app), "A does nothing at a choice-wait");
    assert!(!app.world().resource::<SettingsState>().dirty);
    assert!(!settings_path(&app).exists());

    esc(&mut app);
    assert!(menu(&app).open);
    press_and_update(&mut app, KeyCode::KeyA);
    assert!(!auto_on(&app), "the overlay owns input while it is open");
    assert!(!app.world().resource::<SettingsState>().dirty);
}

#[test]
fn auto_survives_a_choice_pick_and_a_load() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    enable_auto(&mut app);

    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Space);
    assert!(matches!(wait(&app), Some(Wait::Choice { .. })));
    press_and_update(&mut app, KeyCode::Digit1);
    assert!(auto_on(&app), "auto survives a choice pick");

    press_and_update(&mut app, KeyCode::F5);
    assert!(auto_on(&app));
    press_and_update(&mut app, KeyCode::F9);
    assert!(auto_on(&app), "auto survives a load");
}

#[test]
fn the_auto_preference_flips_with_the_hotkey() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    build_ui(&mut app);

    assert!(!auto_on(&app), "auto is off by default");
    press_and_update(&mut app, KeyCode::KeyA);
    assert!(auto_on(&app));
    press_and_update(&mut app, KeyCode::KeyA);
    assert!(!auto_on(&app));
}

#[test]
fn a_load_onto_the_parked_line_restarts_the_dwell() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    enable_auto(&mut app);
    let line = wait(&app).expect("the entry say parks");

    advance_time(&mut app, 1.5);
    tick_auto(&mut app); // ~0.5 s left

    // Save then load the very line the dwell is counting on.
    press_and_update(&mut app, KeyCode::F5);
    press_and_update(&mut app, KeyCode::F9);
    assert_eq!(wait(&app), Some(line.clone()));
    assert!(auto_on(&app));

    advance_time(&mut app, 1.9);
    tick_auto(&mut app);
    assert_eq!(
        wait(&app),
        Some(line.clone()),
        "the loaded line gets its own full 2.0 s"
    );

    advance_time(&mut app, 0.2);
    tick_auto(&mut app);
    assert_ne!(wait(&app), Some(line));
}

#[test]
fn toggling_auto_off_and_on_restarts_the_dwell() {
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    enable_auto(&mut app);
    let line = wait(&app).expect("the entry say parks");

    advance_time(&mut app, 1.5);
    tick_auto(&mut app); // ~0.5 s left

    press_and_update(&mut app, KeyCode::KeyA); // off: disarm
    assert!(!auto_on(&app));
    press_and_update(&mut app, KeyCode::KeyA); // on: a fresh park
    assert!(auto_on(&app));

    advance_time(&mut app, 1.9);
    tick_auto(&mut app);
    assert_eq!(
        wait(&app),
        Some(line.clone()),
        "turning auto off clears the elapsed time"
    );

    advance_time(&mut app, 0.2);
    tick_auto(&mut app);
    assert_ne!(wait(&app), Some(line));
}
