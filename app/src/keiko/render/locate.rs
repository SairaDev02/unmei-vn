//! Where a control's node is: its entity, its laid-out rect and the clip its
//! ancestors leave it, in reference pixels (spec §13). A `click` aims at the
//! centre of the topmost node that draws, and a rect assertion reads the same
//! node, so the two can never disagree about which node a player sees.

use bevy::prelude::*;

use super::{HEIGHT, WIDTH};
use crate::keiko::steps::{ActivationError, FrameRun};
use crate::menu::MenuAction;
use crate::menu::MenuState;

/// The laid-out rect of a control's node, in reference pixels. The topmost
/// visible node carrying the control's action is the one a player sees, so it
/// is the one `click` aims at and a rect assertion reads (spec §13); a control
/// with no visible node is out of reach.
pub fn control_node(world: &mut World, id: &str) -> Result<Rect, ActivationError> {
    located(world, id).map(|found| found.rect)
}

/// A control's node: its entity, its laid-out rect and the clip its ancestors
/// leave it, all in reference pixels.
pub(super) struct Located {
    pub(super) entity: Entity,
    pub(super) rect: Rect,
    clip: Option<Rect>,
}

pub(super) fn located(world: &mut World, id: &str) -> Result<Located, ActivationError> {
    let Some(action) = crate::keiko::controls::action_for_id(id) else {
        return Err(ActivationError::no_target(format!(
            "unknown control `{id}`"
        )));
    };
    let mut found: Option<((bool, u32), Located)> = None;
    let mut query = world.query::<(
        Entity,
        &MenuAction,
        &bevy::ui::ComputedNode,
        &bevy::ui::UiGlobalTransform,
        &bevy::camera::visibility::InheritedVisibility,
        Option<&Node>,
        Option<&bevy::ui::ComputedStackIndex>,
        Option<&bevy::ui::CalculatedClip>,
    )>();
    for (entity, candidate, node, transform, visible, laid_out, stack, clip) in query.iter(world) {
        if *candidate != action {
            continue;
        }
        let draws = laid_out.is_none_or(|laid_out| laid_out.display != Display::None)
            && node.size().min_element() > 0.0;
        if !draws {
            continue;
        }
        let key = (visible.get(), stack.map(|stack| stack.0).unwrap_or(0));
        if found.as_ref().is_none_or(|(best, _)| key > *best) {
            let scale = node.inverse_scale_factor();
            let centre = transform.transform_point2(Vec2::ZERO) * scale;
            let clip = clip.map(|clip| Rect {
                min: clip.clip.min * scale,
                max: clip.clip.max * scale,
            });
            found = Some((
                key,
                Located {
                    entity,
                    rect: Rect::from_center_size(centre, node.size() * scale),
                    clip,
                },
            ));
        }
    }
    match found {
        Some(((true, _), found)) => Ok(found),
        Some(((false, _), _)) => Err(ActivationError::no_target(format!(
            "`{id}` has no visible node on the {} surface",
            crate::keiko::steps::surface_name(&world.resource::<MenuState>().clone())
        ))),
        None => Err(ActivationError::no_target(format!("`{id}` has no node"))),
    }
}

/// Scroll the control's nearest scroll container until its node is in view, by
/// the same `ScrollIntoView` the Settings walk uses, then lay the frame out. A
/// node already in view stays where it is, and a control that is absent or sits
/// in no scroll container is left to the step that follows (spec §13).
pub fn reveal_control(app: &mut App, run: FrameRun, id: &str) {
    reveal_in_world(app.world_mut(), id);
    run(app);
}

/// The reveal alone: the scroll position moves now, and the layout follows on
/// the next frame.
pub(crate) fn reveal_in_world(world: &mut World, id: &str) {
    if let Ok(found) = located(world, id) {
        world.trigger(bevy::ui_widgets::ScrollIntoView {
            entity: found.entity,
        });
    }
}

/// Why a click aimed at this control's centre would land on nothing: the
/// centre is off the reference screen, or an ancestor's clip hides it.
pub(super) fn unreachable_centre(found: &Located) -> Option<String> {
    let centre = found.rect.center();
    let screen = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    if !screen.contains(centre) {
        return Some(format!(
            "its centre ({}, {}) lies outside the {WIDTH}×{HEIGHT} screen",
            centre.x, centre.y
        ));
    }
    match found.clip {
        Some(clip) if !clip.contains(centre) => Some(format!(
            "its centre ({}, {}) is clipped away by its scroll container",
            centre.x, centre.y
        )),
        _ => None,
    }
}
