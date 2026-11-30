//! The focus check's visibility half (spec §4.3): in a take that draws, the
//! focused control's laid-out node must lie wholly inside its nearest scroll
//! container's visible box and the 1280×720 screen, within one pixel.

use bevy::prelude::*;
use bevy::ui::{ComputedNode, OverflowAxis, UiGlobalTransform};

use super::{located, HEIGHT, WIDTH};
use crate::menu::MenuState;

/// How far a node may stand past an edge and still count as inside.
const SLACK: f32 = 1.0;

/// A message naming the focused control, what it lies outside and the rect
/// measured, when the focus is on the surface's list but not wholly in view.
/// The node is read as the player's systems left it: nothing is revealed.
pub fn offscreen_focus(world: &mut World) -> Option<String> {
    let menu = world.get_resource::<MenuState>()?.clone();
    let id = crate::keiko::controls::id_for_focus(menu.focus)?;
    if !crate::keiko::controls::current_ids(world).contains(&id) {
        return None;
    }
    let found = located(world, &id).ok()?;
    let rect = found.rect;
    if let Some(viewport) = scroll_viewport(world, found.entity) {
        if !inside(rect, viewport) {
            let shown = viewport.intersect(screen());
            return Some(format!(
                "the focus `{id}` at rect {} lies outside its scroll viewport {}",
                describe(rect),
                describe(shown)
            ));
        }
    }
    if !inside(rect, screen()) {
        return Some(format!(
            "the focus `{id}` at rect {} lies outside the {WIDTH}×{HEIGHT} screen",
            describe(rect)
        ));
    }
    None
}

fn screen() -> Rect {
    Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32)
}

fn inside(rect: Rect, outer: Rect) -> bool {
    rect.min.x >= outer.min.x - SLACK
        && rect.min.y >= outer.min.y - SLACK
        && rect.max.x <= outer.max.x + SLACK
        && rect.max.y <= outer.max.y + SLACK
}

fn describe(rect: Rect) -> String {
    format!(
        "{} {} {} {}",
        rect.min.x,
        rect.min.y,
        rect.width(),
        rect.height()
    )
}

/// The visible box of the node's nearest scrolling ancestor, in reference
/// pixels: the same clip rect Bevy cuts that ancestor's children to. An axis
/// that does not clip is unbounded.
fn scroll_viewport(world: &mut World, entity: Entity) -> Option<Rect> {
    let mut nodes = world.query::<(&Node, &ComputedNode, &UiGlobalTransform)>();
    let mut current = world.get::<ChildOf>(entity)?.parent();
    loop {
        if let Ok((node, computed, transform)) = nodes.get(world, current) {
            let scrolls =
                node.overflow.x == OverflowAxis::Scroll || node.overflow.y == OverflowAxis::Scroll;
            if scrolls {
                let scale = computed.inverse_scale_factor();
                let clip = computed.resolve_clip_rect(node.overflow, node.overflow_clip_margin);
                let centre = transform.transform_point2(Vec2::ZERO);
                return Some(Rect {
                    min: (clip.min + centre) * scale,
                    max: (clip.max + centre) * scale,
                });
            }
        }
        current = world.get::<ChildOf>(current)?.parent();
    }
}
