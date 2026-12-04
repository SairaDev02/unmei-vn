//! The Settings view's in-place syncs and its two scrolls.

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::ui::{ComputedUiRenderTargetInfo, ScrollPosition, UiGlobalTransform};
use bevy::window::PrimaryWindow;

use super::controls::{settings_label_text, SettingsBar, SettingsLabel};
use super::SettingsBody;
use super::SettingsTree;
use crate::input::InputOwnership;
use crate::menu::{action_for_focus, MenuAction, MenuFocus, MenuOrigin, MenuState, MenuView};
use crate::settings::{self, SettingsState};

/// Repaint every live Settings label and slider fill from the stored values.
/// Runs every frame; writes only where the value differs.
pub(crate) fn sync_settings_labels(
    settings: Option<Res<SettingsState>>,
    mut labels: Query<(&SettingsLabel, &mut Text)>,
    mut bars: Query<(&SettingsBar, &mut Node)>,
) {
    let Some(settings) = settings else {
        return;
    };
    for (label, mut text) in &mut labels {
        let want = settings_label_text(label.kind, &settings);
        if **text != want {
            **text = want;
        }
    }
    for (bar, mut node) in &mut bars {
        let want = Val::Percent(bar.control.percent(&settings) as f32);
        if node.width != want {
            node.width = want;
        }
    }
}

/// What the tree's visibility reads once the body is spawned: whether the door
/// that opened Settings draws the tree's own back control. The contents page
/// moves its way out to the page's left column, so the row around the back
/// control collapses with it (Default look §4); the title's door keeps it.
/// Nothing else in the tree ever hides, and the door cannot change without a
/// rebuild, so this runs on the build and not on every frame.
pub(crate) fn sync_settings_visibility(
    mut nodes: Query<&mut Node>,
    trees: Query<&SettingsTree, Added<SettingsTree>>,
    menu: Res<MenuState>,
) {
    let door = Door {
        origin: menu.settings_origin,
    };
    for tree in &trees {
        crate::presentation::render::tree::sync_visibility(&mut nodes, &tree.bound, &door);
    }
}

/// The one answer the spawned tree asks of the door.
struct Door {
    origin: MenuOrigin,
}

impl crate::presentation::render::Bind for Door {
    fn shows(&self, name: &str) -> bool {
        name != "settings.back" || self.origin == MenuOrigin::Title
    }
}

/// Push the stored `play.fullscreen` onto the primary window. The window is
/// already built from the same field in `main` (so the first frame is never
/// windowed when the startup read says fullscreen); this follows an in-play
/// `F11` or Settings-switch toggle. A headless app has no window, so the query
/// is simply empty and this is a no-op.
pub(crate) fn sync_window_mode(
    settings: Option<Res<SettingsState>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let Some(settings) = settings else {
        return;
    };
    let want = settings::window_mode(settings.fullscreen());
    for mut window in &mut windows {
        if window.mode != want {
            window.mode = want;
        }
    }
}

/// Scroll the focused Settings row fully into view when the walk moves.
///
/// The row, not the control: a control laid over its row is inset by that row's
/// border and padding, so revealing the control alone leaves the row it draws cut
/// at the viewport's edge. The drawn node is the control, not the first entity
/// carrying its action, because a list item's template copy carries the same
/// action and lays out at zero size.
///
/// The freshness signal is the drawn control's entity together with the body's
/// content height: a real focus move and a structural rebuild both land on a
/// different entity, and a reflow that changes the body's height moves the rows,
/// so the reveal is redone once the layout has settled. An idle frame or a wheel
/// scroll changes neither and never yanks the view.
///
/// The body's first control returns the view to the top instead: revealing that
/// row alone scrolled the panel's own heading and its group's heading out of
/// sight, so the walk back up to it shows them again (`docs/title-and-menu.md`
/// § Title layout §5).
pub(crate) fn scroll_settings_focus(
    menu: Res<MenuState>,
    controls: Query<(Entity, &MenuAction, &ComputedNode, Option<&Node>)>,
    parents: Query<&ChildOf>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut bodies: Query<(&ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<SettingsBody>>,
    mut last: Local<Option<(Entity, [u32; 2])>>,
) {
    let focused = if menu.open && menu.view == MenuView::Settings {
        let action = action_for_focus(menu.focus);
        controls
            .iter()
            .find(|(_, candidate, node, layout)| **candidate == action && draws(node, *layout))
            .map(|(entity, _, _, _)| entity)
    } else {
        None
    };
    let Ok((body, body_transform, mut scroll)) = bodies.single_mut() else {
        return;
    };
    let freshness =
        focused.map(|entity| (entity, body.content_size().to_array().map(f32::to_bits)));
    if freshness == *last {
        return;
    }
    *last = freshness;
    let Some(entity) = focused else {
        return;
    };
    if menu.focus == MenuFocus::AudioMaster {
        scroll.y = 0.0;
        return;
    }
    let target = parents.get(entity).map(ChildOf::parent).unwrap_or(entity);
    let Ok((row, row_transform)) = nodes.get(target) else {
        return;
    };
    reveal_row(body, body_transform, &mut scroll, row, row_transform);
}

/// Move `scroll` by the least amount that puts the row wholly inside the body's
/// visible box, clamped to the body's own range. Both rects are read from the
/// layout the frame just produced, so the position and the scroll it is measured
/// against always belong to the same frame.
///
/// The offset measured against is the one the layout applied, not the stored one:
/// a stored position can stand past the range when the content shrank under it,
/// and the rows are laid out at the clamped offset, so the unclamped value is off
/// by the overshoot.
fn reveal_row(
    body: &ComputedNode,
    body_transform: &UiGlobalTransform,
    scroll: &mut ScrollPosition,
    row: &ComputedNode,
    row_transform: &UiGlobalTransform,
) {
    let scale = body.inverse_scale_factor();
    let body_size = body.size() * scale;
    let body_top = body_transform.transform_point2(Vec2::ZERO).y * scale - body_size.y / 2.0;
    let row_scale = row.inverse_scale_factor();
    let row_size = row.size() * row_scale;
    let row_top = row_transform.transform_point2(Vec2::ZERO).y * row_scale - row_size.y / 2.0;
    let max = (body.content_size() * scale - body_size).max(Vec2::ZERO);
    let scrolled = scroll.y.clamp(0.0, max.y);
    scroll.y = scrolled;
    let row_top = row_top - body_top + scrolled;
    let row_bottom = row_top + row_size.y;
    if row_top < scrolled {
        scroll.y = row_top.clamp(0.0, max.y);
    } else if row_bottom > scrolled + body_size.y {
        scroll.y = (row_bottom - body_size.y).clamp(0.0, max.y);
    }
}

/// Whether a node draws: a hidden node lays out at zero size, so a list item's
/// template copy is skipped and the drawn control is the one revealed.
fn draws(node: &ComputedNode, layout: Option<&Node>) -> bool {
    layout.is_none_or(|layout| layout.display != Display::None) && node.size().min_element() > 0.0
}

/// Scroll the Settings viewport with the mouse wheel, hit-tested to the body
/// under the cursor. `bevy_ui` 0.19 has no built-in wheel scrolling and the app's
/// `bevy_picking` wheel bridge does not deliver a `Pointer<Scroll>` to
/// `ScrollArea`, so the panel reads the same `MouseWheel` stream the Monitor
/// drawer does; while a claimant owns app input (Monitor open, or a held control
/// still quarantined) the wheel is left to it, and an open confirmation freezes
/// the whole menu, this panel included
/// (`docs/title-and-menu.md` § Title layout §5, `docs/runtime-hardening.md`
/// § Menu overlay §6).
pub(crate) fn scroll_settings_wheel(
    menu: Res<MenuState>,
    mut wheel: MessageReader<MouseWheel>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut bodies: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            Option<&ComputedUiRenderTargetInfo>,
            &mut ScrollPosition,
        ),
        With<SettingsBody>,
    >,
    ownership: Option<Res<InputOwnership>>,
    quarantine: Option<Res<crate::input::InputQuarantine>>,
) {
    let mut delta = 0.0_f32;
    for event in wheel.read() {
        delta += match event.unit {
            MouseScrollUnit::Line => event.y * MouseScrollUnit::SCROLL_UNIT_CONVERSION_FACTOR,
            MouseScrollUnit::Pixel => event.y,
        };
    }
    if delta == 0.0
        || menu.confirm.is_some()
        || !(menu.open && menu.view == MenuView::Settings)
        || !crate::input::app_input_ready(ownership, quarantine)
    {
        return;
    }
    let Some(window) = windows.iter().next() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    for (node, transform, target, mut scroll) in &mut bodies {
        let point = cursor * target.map_or(1.0, ComputedUiRenderTargetInfo::scale_factor);
        if !node.contains_point(*transform, point) {
            continue;
        }
        let visible = node.size() * node.inverse_scale_factor();
        let content = node.content_size() * node.inverse_scale_factor();
        let max_range = (content - visible).max(Vec2::ZERO);
        scroll.y = (scroll.y - delta).clamp(0.0, max_range.y);
    }
}
