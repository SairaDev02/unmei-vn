//! Option focus at a choice-wait: the first option takes it, `↑`/`↓` walk the
//! list with a wrap, hover takes it, `Enter`/`Space` or a click picks, and a
//! press that began before the options appeared picks nothing
//! (spec rules 46–47, Default look §2).

use super::*;
use crate::presentation::play::ChoiceButton;

/// A pack whose one say-line is followed by a three-option choice, each option
/// leading to a line of its own so a test can name the option that was picked.
fn pack_with_choice() -> tempfile::TempDir {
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

/// Boot the pack and advance its one say-line, so the choice is up and the
/// frame has drawn its options. The repaint and the input pass are unordered in
/// this headless app, so the focus is painted once more after it has settled.
fn at_choice() -> App {
    let pack = pack_with_choice();
    let mut app = app_for_pack(pack.path().join("pack"));
    press_and_update(&mut app, KeyCode::Space);
    assert!(matches!(wait(&app), Some(Wait::Choice { .. })));
    render_dialogue(&mut app);
    app.update();
    app.world_mut()
        .run_system_once(crate::presentation::render::sync_paint_states)
        .expect("the repaint runs");
    app
}

/// The text of the say-line the runner next parks on.
fn say_text(app: &App) -> String {
    match wait(app) {
        Some(Wait::Say { text, .. }) => text,
        other => panic!("expected a say-line, found {other:?}"),
    }
}

/// The drawn option control, found by its action.
fn option_control(app: &App, index: usize) -> Entity {
    app.world()
        .iter_entities()
        .find_map(|entity| {
            let drawn = entity.get::<MenuAction>() == Some(&MenuAction::Choice(index))
                && entity.get::<Button>().is_some()
                && entity
                    .get::<Node>()
                    .is_some_and(|node| node.display != Display::None);
            drawn.then_some(entity.id())
        })
        .unwrap_or_else(|| panic!("no drawn control for option {index}"))
}

#[test]
fn the_first_option_takes_focus_and_draws_the_ring() {
    let app = at_choice();
    assert_eq!(menu(&app).focus, MenuFocus::Choice(0));
    let ring = app
        .world()
        .get::<BorderColor>(option_control(&app, 0))
        .map(|border| border.top)
        .expect("the focused option's ring");
    assert_eq!(
        ring,
        Color::srgb(0.902, 0.62, 0.361),
        "the first option draws Default look §2's FOCUS ring"
    );
}

#[test]
fn the_arrows_walk_the_options_and_wrap_at_both_ends() {
    let mut app = at_choice();
    press_and_update(&mut app, KeyCode::ArrowDown);
    assert_eq!(menu(&app).focus, MenuFocus::Choice(1));
    press_and_update(&mut app, KeyCode::ArrowDown);
    assert_eq!(menu(&app).focus, MenuFocus::Choice(2));
    press_and_update(&mut app, KeyCode::ArrowDown);
    assert_eq!(
        menu(&app).focus,
        MenuFocus::Choice(0),
        "down from the last option wraps to the first"
    );
    press_and_update(&mut app, KeyCode::ArrowUp);
    assert_eq!(
        menu(&app).focus,
        MenuFocus::Choice(2),
        "up from the first option wraps to the last"
    );
}

#[test]
fn hovering_an_option_focuses_it() {
    let mut app = at_choice();
    let second = option_control(&app, 1);
    app.world_mut()
        .entity_mut(second)
        .insert(Interaction::Hovered);
    app.update();
    assert_eq!(menu(&app).focus, MenuFocus::Choice(1));
}

#[test]
fn enter_and_space_pick_the_focused_option() {
    let mut app = at_choice();
    press_and_update(&mut app, KeyCode::ArrowDown);
    press_and_update(&mut app, KeyCode::Enter);
    assert_eq!(say_text(&app), "two.");

    let mut app = at_choice();
    press_and_update(&mut app, KeyCode::ArrowDown);
    press_and_update(&mut app, KeyCode::ArrowDown);
    press_and_update(&mut app, KeyCode::Space);
    assert_eq!(say_text(&app), "three.");
}

#[test]
fn a_digit_picks_its_option_whatever_the_focus() {
    let mut app = at_choice();
    press_and_update(&mut app, KeyCode::ArrowDown);
    press_and_update(&mut app, KeyCode::ArrowDown);
    assert_eq!(menu(&app).focus, MenuFocus::Choice(2));
    press_and_update(&mut app, KeyCode::Digit2);
    assert_eq!(say_text(&app), "two.", "`2` picks the second option");
}

#[test]
fn a_click_picks_the_clicked_option() {
    let mut app = at_choice();
    app.world_mut()
        .spawn((ChoiceButton { index: 1 }, Interaction::Pressed));
    app.update();
    assert_eq!(say_text(&app), "two.");
}

/// `Stay` jumps back to the label the choice sits under, so the same two
/// options appear again with the walked focus still on the second.
#[test]
fn a_choice_that_returns_to_itself_focuses_the_first_option() {
    let pack = temp_custom_pack(
        &[(
            "a",
            "A: entry.\n\
             label top\n\
             choice\n\
             \x20 \"Go\" -> out\n\
             \x20 \"Stay\" -> top\n\
             end\n\
             label out\n\
             A: out.\n",
        )],
        None,
        "a",
    );
    let mut app = app_for_pack(pack.path().join("pack"));
    press_and_update(&mut app, KeyCode::Space);
    assert!(matches!(wait(&app), Some(Wait::Choice { .. })));
    render_dialogue(&mut app);
    press_and_update(&mut app, KeyCode::ArrowDown);
    assert_eq!(menu(&app).focus, MenuFocus::Choice(1));

    press_and_update(&mut app, KeyCode::Enter);
    assert!(
        matches!(wait(&app), Some(Wait::Choice { .. })),
        "the pick returns to the same choice"
    );
    app.update();
    assert_eq!(
        menu(&app).focus,
        MenuFocus::Choice(0),
        "a choice-wait that appears focuses its first option"
    );
}

#[test]
fn a_press_that_began_before_the_options_appeared_picks_nothing() {
    let pack = pack_with_choice();
    let mut app = app_for_pack(pack.path().join("pack"));
    // Park the runner on the choice without input, as the driver does after a
    // press advanced the say-line.
    {
        let mut runtime = app.world_mut().resource_mut::<Runtime>();
        loop {
            let outcome = runtime.runner.run().expect("the script runs");
            runtime.staging.apply_all(&outcome.staged);
            match outcome.wait {
                Some(Wait::Say { .. }) => runtime.runner.advance_say().expect("the say advances"),
                Some(Wait::Choice { .. }) => break,
                other => panic!("expected a choice, found {other:?}"),
            }
        }
    }

    // The first frame that sees the options still has the say-line's key down,
    // so it picks nothing (rule 47).
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    app.world_mut()
        .run_system_once(crate::input::choice_input)
        .expect("choice_input runs");
    assert!(
        matches!(wait(&app), Some(Wait::Choice { .. })),
        "the press that began before the options appeared picked nothing"
    );

    // A fresh press after the options are up picks the focused option.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    app.world_mut()
        .run_system_once(crate::input::choice_input)
        .expect("choice_input runs");
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.update();
    assert_eq!(say_text(&app), "one.");
}
