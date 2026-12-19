//! The focus check's visibility half (spec §4.3, §15 rules 59–63): in a take
//! that draws, the focused control must lie wholly inside its nearest scroll
//! container's visible box and the 1280×720 screen. Each test plants the
//! problem in-process with a test hook on the player's own app.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use bevy::prelude::*;
use bevy::ui::ScrollPosition;
use unmei_engine::keiko::{parse_case, Case};
use unmei_engine::{load_pack, Pack};

use super::{run, with_test_hook, TakeRequest, TakeResult};
use crate::keiko::finding::{rules, Location};
use crate::menu::{action_for_focus, MenuAction, MenuState, MenuView};
use crate::presentation::settings_view::SettingsBody;

/// Settings through the title's door, then a drawn frame, so the whole take
/// draws and the check runs after the `activate` on line 3.
const DRAWN_SETTINGS: &str = "keiko 1\n\nactivate title.settings\nframe\n";

/// The same walk with no step that draws.
const UNDRAWN_SETTINGS: &str = "keiko 1\n\nactivate title.settings\nwait 100ms\n";

fn needs_the_rasterizer() {
    if !crate::keiko::render::available() {
        panic!("this rule needs the software rasterizer (spec §13)");
    }
}

/// A capture renders the scene once and polls the device, rather than drawing
/// a frame for every readback poll.
#[test]
fn a_frame_step_captures_without_redrawing_the_scene() {
    needs_the_rasterizer();
    struct FrameCount(Arc<AtomicU32>);
    impl Plugin for FrameCount {
        fn build(&self, app: &mut App) {
            let frames = self.0.clone();
            app.add_systems(Last, move || {
                frames.fetch_add(1, Ordering::Relaxed);
            });
        }
    }
    let dir = crate::tests::temp_pack();
    let root = dir.path().join("pack");
    let pack: Pack = load_pack(&root).expect("the demo pack loads").pack;
    let count = |text: &str| {
        let case: Case = parse_case("tests/onscreen.keiko", text).expect("the case parses");
        let frames = Arc::new(AtomicU32::new(0));
        let result = super::run_with(
            request(&case, &pack, &root),
            vec![FrameCount(frames.clone())],
        );
        assert!(result.outcome.is_ok(), "{:?}", result.outcome);
        frames.load(Ordering::Relaxed)
    };
    let quiet = count("keiko 1\n\nactivate title.settings\n");
    let drawn = count("keiko 1\n\nactivate title.settings\nframe\n");
    assert!(
        drawn <= quiet + 8,
        "the capture drew {} extra frames (quiet {quiet}, drawn {drawn})",
        drawn.saturating_sub(quiet)
    );
}

fn take(text: &str) -> TakeResult {
    let dir = crate::tests::temp_pack();
    let root = dir.path().join("pack");
    let pack: Pack = load_pack(&root).expect("the demo pack loads").pack;
    let case: Case = parse_case("tests/onscreen.keiko", text).expect("the case parses");
    run(request(&case, &pack, &root))
}

fn request<'a>(case: &'a Case, pack: &'a Pack, root: &'a Path) -> TakeRequest<'a> {
    TakeRequest {
        case,
        case_file: "tests/onscreen.keiko".to_string(),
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

fn settings_up(menu: &MenuState) -> bool {
    menu.open && menu.view == MenuView::Settings
}

/// Holds the Settings body at the bottom of its scroll, the way a mouse wheel
/// leaves it, so the focus on Master sits above the viewport.
fn scroll_settings_to_the_bottom(
    menu: Option<Res<MenuState>>,
    mut bodies: Query<&mut ScrollPosition, With<SettingsBody>>,
) {
    if !menu.is_some_and(|menu| settings_up(&menu)) {
        return;
    }
    for mut scroll in &mut bodies {
        if scroll.y < 10_000.0 {
            scroll.y = 10_000.0;
        }
    }
}

/// Scrolls the Settings body so the focused control straddles the viewport's
/// top edge: half of it is clipped away. The offset is measured once, from the
/// layout at the scroll the player left.
///
/// The control is the drawn one — the largest match of its action — because a
/// list item's template copy carries the same action and lays out at zero size.
fn clip_the_focus_in_half(world: &mut World, mut target: Local<Option<f32>>) {
    let Some(menu) = world.get_resource::<MenuState>().cloned() else {
        return;
    };
    if !settings_up(&menu) {
        return;
    }
    if target.is_none() {
        let action = action_for_focus(menu.focus);
        let mut nodes = world.query::<(&MenuAction, &ComputedNode, &UiGlobalTransform)>();
        let focused = nodes
            .iter(world)
            .filter(|(candidate, node, _)| **candidate == action && node.size().min_element() > 0.0)
            .max_by(|(_, a, _), (_, b, _)| {
                let area = |node: &ComputedNode| node.size().x * node.size().y;
                area(a).total_cmp(&area(b))
            })
            .map(|(_, node, transform)| {
                let scale = node.inverse_scale_factor();
                let centre = transform.transform_point2(Vec2::ZERO) * scale;
                Rect::from_center_size(centre, node.size() * scale)
            });
        let mut bodies = world.query_filtered::<(
            &Node,
            &ComputedNode,
            &UiGlobalTransform,
            &ScrollPosition,
        ), With<SettingsBody>>();
        let viewport = bodies
            .iter(world)
            .next()
            .map(|(node, computed, transform, scroll)| {
                let scale = computed.inverse_scale_factor();
                let clip = computed.resolve_clip_rect(node.overflow, node.overflow_clip_margin);
                let centre = transform.transform_point2(Vec2::ZERO);
                (
                    Rect {
                        min: (clip.min + centre) * scale,
                        max: (clip.max + centre) * scale,
                    },
                    scroll.y,
                )
            });
        let (Some(focused), Some((viewport, scrolled))) = (focused, viewport) else {
            return;
        };
        if focused.height() <= 0.0 {
            return;
        }
        *target = Some(scrolled + focused.min.y - viewport.min.y + focused.height() / 2.0);
    }
    let Some(target) = *target else {
        return;
    };
    let mut bodies = world.query_filtered::<&mut ScrollPosition, With<SettingsBody>>();
    for mut scroll in bodies.iter_mut(world) {
        if scroll.y != target {
            scroll.y = target;
        }
    }
}

/// Pushes the title's focused control far to the right of the screen. The
/// title's buttons sit in no scroll container, so only the screen holds them.
fn push_the_title_focus_off_screen(
    menu: Option<Res<MenuState>>,
    mut nodes: Query<(&MenuAction, &mut Node)>,
) {
    let Some(menu) = menu else {
        return;
    };
    if !(menu.open && menu.view == MenuView::Title) {
        return;
    }
    let action = action_for_focus(menu.focus);
    for (candidate, mut node) in &mut nodes {
        if *candidate == action && node.margin.left != Val::Px(3000.0) {
            node.margin.left = Val::Px(3000.0);
        }
    }
}

#[test]
fn a_focus_scrolled_out_of_its_viewport_fails_and_names_the_viewport() {
    needs_the_rasterizer();
    let result = with_test_hook(
        |app| {
            app.add_systems(Update, scroll_settings_to_the_bottom);
        },
        || take(DRAWN_SETTINGS),
    );
    let finding = result
        .outcome
        .expect_err("Master sits above the scrolled viewport");
    assert_eq!(finding.rule, rules::FOCUS_HIDDEN);
    assert_eq!(finding.path, Location::Line(3));
    assert!(
        finding.message.contains("`settings.master`")
            && finding.message.contains("scroll viewport")
            && finding.message.contains("rect "),
        "the finding names the control, the viewport and the rect: {}",
        finding.message
    );
}

#[test]
fn a_partly_clipped_focus_fails() {
    needs_the_rasterizer();
    let result = with_test_hook(
        |app| {
            app.add_systems(Update, clip_the_focus_in_half);
        },
        || take(DRAWN_SETTINGS),
    );
    let finding = result.outcome.expect_err("half of Master is clipped away");
    assert_eq!(finding.rule, rules::FOCUS_HIDDEN);
    assert!(
        finding.message.contains("`settings.master`")
            && finding.message.contains("scroll viewport"),
        "{}",
        finding.message
    );
}

#[test]
fn a_focus_outside_the_screen_fails_and_names_the_screen() {
    needs_the_rasterizer();
    let result = with_test_hook(
        |app| {
            app.add_systems(Update, push_the_title_focus_off_screen);
        },
        || take(DRAWN_SETTINGS),
    );
    let finding = result
        .outcome
        .expect_err("the title's focus lies right of the screen");
    assert_eq!(finding.rule, rules::FOCUS_HIDDEN);
    assert!(
        finding.message.contains("1280×720 screen") && finding.message.contains("rect "),
        "{}",
        finding.message
    );
}

#[test]
fn the_same_take_passes_once_the_focus_is_in_view() {
    needs_the_rasterizer();
    let result = take(DRAWN_SETTINGS);
    assert!(result.outcome.is_ok(), "{:?}", result.outcome);
}

#[test]
fn a_take_that_does_not_draw_is_unaffected() {
    let scrolled = with_test_hook(
        |app| {
            app.add_systems(Update, scroll_settings_to_the_bottom);
        },
        || take(UNDRAWN_SETTINGS),
    );
    assert!(scrolled.outcome.is_ok(), "{:?}", scrolled.outcome);
    let pushed = with_test_hook(
        |app| {
            app.add_systems(Update, push_the_title_focus_off_screen);
        },
        || take(UNDRAWN_SETTINGS),
    );
    assert!(pushed.outcome.is_ok(), "{:?}", pushed.outcome);
}

#[test]
fn the_menu_walk_draws_on_settings_and_saves_a_case_that_draws() {
    needs_the_rasterizer();
    let dir = crate::tests::temp_pack();
    let root = dir.path().join("pack");
    let pack: Pack = load_pack(&root).expect("the demo pack loads").pack;
    std::fs::write(
        root.join("tests/at-settings.keiko"),
        "keiko 1\n\nactivate title.settings\n",
    )
    .expect("the start case is written");
    let report = with_test_hook(
        |app| {
            app.add_systems(Update, scroll_settings_to_the_bottom);
        },
        || {
            crate::keiko::explore::menus::run(
                &root,
                &pack,
                20,
                Some("at-settings"),
                false,
                true,
                false,
            )
        },
    );
    let viewport: Vec<&serde_json::Value> = report
        .findings
        .iter()
        .filter(|finding| {
            finding.get("rule").and_then(serde_json::Value::as_str) == Some(rules::FOCUS_HIDDEN)
                && finding
                    .get("message")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|message| message.contains("scroll viewport"))
        })
        .collect();
    assert!(!viewport.is_empty(), "{:#?}", report.findings);
    for finding in viewport {
        let case = finding
            .get("case")
            .and_then(serde_json::Value::as_str)
            .expect("the finding is saved");
        let text = std::fs::read_to_string(root.join(case)).expect("the saved case exists");
        assert!(
            text.lines().any(|line| line == "frame"),
            "a drawn branch's case draws too:\n{text}"
        );
    }
}

#[test]
fn keikos_own_reveal_does_not_fail_the_check() {
    needs_the_rasterizer();
    let result = take(
        "keiko 1\n\nactivate title.settings\n\
         expect control settings.clear-key rect 0 0 0 0 ±10000\nwait 100ms\n",
    );
    assert!(result.outcome.is_ok(), "{:?}", result.outcome);
}
