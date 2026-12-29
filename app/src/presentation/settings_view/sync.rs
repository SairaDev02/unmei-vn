//! The Settings view's in-place syncs and its two scrolls.

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::ui::{ComputedUiRenderTargetInfo, ScrollPosition, UiGlobalTransform};
use bevy::window::PrimaryWindow;

use super::controls::{settings_label_text, SettingsBar, SettingsLabel};
use super::SettingsBody;
use super::SettingsTree;
use crate::input::InputOwnership;
use crate::language::PackLanguages;
use crate::menu::{action_for_focus, MenuAction, MenuFocus, MenuOrigin, MenuState, MenuView};
use crate::settings::{self, SettingsState};

/// Repaint every live Settings label and slider fill from the stored values.
/// Runs every frame; writes only where the value differs.
pub(crate) fn sync_settings_labels(
    settings: Option<Res<SettingsState>>,
    languages: Option<Res<PackLanguages>>,
    mut labels: Query<(Ref<SettingsLabel>, &mut Text)>,
    mut bars: Query<(Ref<SettingsBar>, &mut Node)>,
    mut cache: Local<LabelSignal>,
) {
    let Some(settings) = settings else {
        return;
    };
    let catalog = languages
        .as_deref()
        .map(|languages| &*languages.catalog as *const _ as usize);
    let language = settings.settings.play.language.as_deref();
    let audio = [
        settings.percent(settings::AudioControl::Master),
        settings.percent(settings::AudioControl::Music),
        settings.percent(settings::AudioControl::Sfx),
    ];
    let text_speed = settings.text_speed_percent();
    let flags = u8::from(settings.muted())
        | (u8::from(settings.voice_blips()) << 1)
        | (u8::from(settings.auto()) << 2)
        | (u8::from(settings.fullscreen()) << 3)
        | (u8::from(settings.reduce_motion()) << 4);
    let step = settings.text_speed_step();
    let changed = !cache.ready
        || cache.audio != audio
        || cache.text_speed != text_speed
        || cache.flags != flags
        || cache.step != step
        || cache.catalog != catalog
        || cache.language.as_deref() != language;
    if changed {
        cache.ready = true;
        cache.audio = audio;
        cache.text_speed = text_speed;
        cache.flags = flags;
        cache.step = step;
        cache.catalog = catalog;
        if cache.language.as_deref() != language {
            cache.language = language.map(str::to_string);
        }
    }
    for (label, mut text) in &mut labels {
        if !changed && !label.is_added() {
            continue;
        }
        let want = settings_label_text(label.kind, &settings, languages.as_deref());
        if **text != want {
            **text = want;
        }
    }
    for (bar, mut node) in &mut bars {
        if !changed && !bar.is_added() {
            continue;
        }
        let want = Val::Percent(bar.control.percent(&settings) as f32);
        if node.width != want {
            node.width = want;
        }
    }
}

#[derive(Default)]
pub(crate) struct LabelSignal {
    ready: bool,
    audio: [u32; 3],
    text_speed: u32,
    flags: u8,
    step: usize,
    catalog: Option<usize>,
    language: Option<String>,
}

/// What the tree's visibility reads once the body is spawned: whether the door
/// that opened Settings draws the tree's own back control, and whether the pack
/// offers a Language control. The contents page moves the back control to the
/// page's left column, so the row around it collapses with it (Default look §4);
/// the title's door keeps it. The Language row shows only when the pack has a
/// valid `lang/<tag>/` translation, and collapses with it otherwise.
pub(crate) fn sync_settings_visibility(
    mut nodes: Query<&mut Node>,
    trees: Query<&SettingsTree, Added<SettingsTree>>,
    menu: Res<MenuState>,
) {
    let door = Door {
        origin: menu.settings_origin,
        language_available: menu.language_available,
    };
    for tree in &trees {
        crate::presentation::render::tree::sync_visibility(&mut nodes, &tree.bound, &door);
    }
}

/// The one answer the spawned tree asks of the door.
struct Door {
    origin: MenuOrigin,
    language_available: bool,
}

impl crate::presentation::render::Bind for Door {
    fn shows(&self, name: &str) -> bool {
        match name {
            "settings.back" => self.origin == MenuOrigin::Title,
            "settings.language" => self.language_available,
            _ => true,
        }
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
/// The body's first control returns the view to the top instead — at offset 0,
/// where revealing that row alone scrolled the panel's own heading and its
/// group's heading out of sight, so the walk back up to it shows them again
/// (`docs/title-and-menu.md` § Title layout §5). The walk's order is not the
/// drawn order, so a plugin may put the first control below the fold; returning
/// to the top only helps when that row is wholly inside the viewport there, and
/// otherwise the row is revealed like any other.
/// The focused Settings control and body size last scrolled into view.
#[derive(Resource, Default)]
pub(crate) struct SettingsLastFocus(Option<(Entity, [u32; 2])>);

pub(crate) fn scroll_settings_focus(
    menu: Res<MenuState>,
    controls: Query<(Entity, &MenuAction, &ComputedNode, Option<&Node>)>,
    parents: Query<&ChildOf>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut bodies: Query<(&ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<SettingsBody>>,
    mut last: ResMut<SettingsLastFocus>,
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
    if freshness == last.0 {
        return;
    }
    last.0 = freshness;
    let Some(entity) = focused else {
        return;
    };
    let target = parents.get(entity).map(ChildOf::parent).unwrap_or(entity);
    let Ok((row, row_transform)) = nodes.get(target) else {
        return;
    };
    let span = span(body, body_transform, row, row_transform, scroll.y);
    if menu.focus == MenuFocus::AudioMaster && span.wholly_inside() {
        scroll.y = 0.0;
        return;
    }
    reveal_row(&mut scroll, &span);
}

/// One row's place in the body: where it starts and how tall it is in the body's
/// content, the body's visible height, and the body's scroll range.
struct Span {
    body_height: f32,
    max: f32,
    row_top: f32,
    row_height: f32,
}

impl Span {
    /// Whether the row is wholly inside the viewport with the body at offset 0,
    /// where its content position is also its drawn position.
    fn wholly_inside(&self) -> bool {
        self.row_top >= 0.0 && self.row_top + self.row_height <= self.body_height
    }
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
fn reveal_row(scroll: &mut ScrollPosition, span: &Span) {
    let scrolled = scroll.y.clamp(0.0, span.max);
    scroll.y = scrolled;
    let row_top = span.row_top;
    let row_bottom = row_top + span.row_height;
    if row_top < scrolled {
        scroll.y = row_top.clamp(0.0, span.max);
    } else if row_bottom > scrolled + span.body_height {
        scroll.y = (row_bottom - span.body_height).clamp(0.0, span.max);
    }
}

/// The body's and the row's rects, in the body's own scale, with the row's top
/// measured in the body's content. Layout draws the content shifted by the offset
/// it applied, so the drawn position and that offset give the content position,
/// which is the same at every scroll.
fn span(
    body: &ComputedNode,
    body_transform: &UiGlobalTransform,
    row: &ComputedNode,
    row_transform: &UiGlobalTransform,
    scroll_y: f32,
) -> Span {
    let body_scale = body.inverse_scale_factor();
    let body_size = body.size() * body_scale;
    let body_top = body_transform.transform_point2(Vec2::ZERO).y * body_scale - body_size.y / 2.0;
    let row_scale = row.inverse_scale_factor();
    let row_size = row.size() * row_scale;
    let row_top = row_transform.transform_point2(Vec2::ZERO).y * row_scale - row_size.y / 2.0;
    let max = (body.content_size() * body_scale - body_size)
        .max(Vec2::ZERO)
        .y;
    Span {
        body_height: body_size.y,
        max,
        row_top: row_top - body_top + scroll_y.clamp(0.0, max),
        row_height: row_size.y,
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
