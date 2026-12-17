//! Per-speaker style on a spawned play surface: the speaker slot's face and
//! tone, the prose slot's, and the name tab's paint (sounds and speaker style
//! spec §4, §10).
//!
//! A speaker entry replaces the slot's own tokens and leaves an unset field
//! alone, so one function draws both the entry's style and the tree's base look
//! again when the next line has no entry.

use bevy::prelude::*;
use unmei_engine::ui::{
    Component, Node as PluginNode, NodeKind, Paint, SpeakerStyle, Style, Typography,
};

use crate::presentation::style::TextFaces;

use super::look::UiLook;
use super::paint;
use super::registry::EffectiveOpacity;
use super::text;
use super::tree::Rendered;

/// The tree nodes a speaker style touches, found in the spawn-order walk the
/// renderer records its entities in.
struct Places<'a> {
    speaker: Option<(usize, &'a PluginNode)>,
    prose: Option<(usize, &'a PluginNode)>,
    tab: Option<(usize, &'a PluginNode)>,
}

fn walk<'a>(
    node: &'a PluginNode,
    seen: &mut usize,
    tab: Option<(usize, &'a PluginNode)>,
    out: &mut Places<'a>,
) {
    let here = *seen;
    *seen += 1;
    match &node.kind {
        NodeKind::Box(container) => {
            for child in &container.children {
                walk(child, seen, Some((here, node)), out);
            }
        }
        NodeKind::Slot(slot) => {
            match slot.slot.as_str() {
                "speaker" => {
                    out.speaker = Some((here, node));
                    out.tab = tab;
                }
                "prose" => out.prose = Some((here, node)),
                _ => {}
            }
            for child in &slot.children {
                walk(child, seen, tab, out);
            }
        }
        _ => {}
    }
}

fn locate<'a>(tree: &'a PluginNode) -> Places<'a> {
    let mut found = Places {
        speaker: None,
        prose: None,
        tab: None,
    };
    let mut seen = 0;
    walk(tree, &mut seen, None, &mut found);
    found
}

/// Draw `style` on the play surface `bound`, or restore the tree's own look when
/// there is none. A field the entry leaves out keeps the slot's token, and the
/// narrator's name-tab fields are already cleared at load.
pub(crate) fn apply(
    commands: &mut Commands,
    look: &UiLook,
    faces: &TextFaces,
    bound: &Rendered,
    opacities: &Query<&EffectiveOpacity>,
    style: Option<&SpeakerStyle>,
) {
    let Some(tree) = bound.tree.as_ref() else {
        return;
    };
    let places = locate(tree);
    for (slot, found) in [("speaker", places.speaker), ("prose", places.prose)] {
        let (Some((index, node)), Some(name)) = (found, bound.slots.get(slot)) else {
            continue;
        };
        let Some(&entity) = bound.nodes.get(index) else {
            continue;
        };
        let opacity = opacities.get(entity).map(|drawn| drawn.0).unwrap_or(1.0);
        let (face, color) = match (slot, style) {
            ("speaker", Some(style)) => (style.name_face.as_ref(), style.name_color),
            ("prose", Some(style)) => (style.prose_face.as_ref(), style.prose_color),
            _ => (None, None),
        };
        let mut drawn: Style = node.style.clone();
        apply_slot(&mut drawn, face, color);
        text::restyle(&mut commands.entity(*name), look, faces, &drawn, opacity);
    }
    let Some((index, node)) = places.tab else {
        return;
    };
    let Some(&entity) = bound.nodes.get(index) else {
        return;
    };
    let opacity = opacities.get(entity).map(|drawn| drawn.0).unwrap_or(1.0);
    let tab = style
        .and_then(|style| style.tab.as_deref())
        .and_then(|name| look.component(name));
    let paint = tab.map_or_else(
        || node.style.paint.clone(),
        |component| tab_paint(component, &node.style.paint),
    );
    repaint(commands, entity, &paint, opacity);
}

fn apply_slot(
    style: &mut Style,
    face: Option<&Typography>,
    color: Option<unmei_engine::ui::Color>,
) {
    if let Some(face) = face {
        style.text.typography = Some(face.clone());
    }
    if let Some(color) = color {
        style.text.color = Some(color);
    }
}

/// The tab component's paint in place of the tree's own: its fill, border,
/// radius and shadows, drawn at the tab's effective opacity.
fn tab_paint(component: &Component, base: &Paint) -> Paint {
    Paint {
        fill: component.fill.clone(),
        border: component.border,
        radius: component.radius,
        shadows: component.shadows.clone().unwrap_or_default(),
        opacity: 1.0,
        transform: base.transform,
    }
}

fn repaint(commands: &mut Commands, entity: Entity, paint: &Paint, effective_opacity: f32) {
    let mut drawn = paint.clone();
    drawn.opacity = 1.0;
    let bundle = paint::paint(&drawn, effective_opacity);
    let mut commands = commands.entity(entity);
    match bundle.background {
        Some(background) => commands.insert(background),
        None => commands.remove::<BackgroundColor>(),
    };
    match bundle.gradient {
        Some(gradient) => commands.insert(gradient),
        None => commands.remove::<BackgroundGradient>(),
    };
    match bundle.border_color {
        Some(border) => commands.insert(border),
        None => commands.remove::<BorderColor>(),
    };
    match bundle.shadow {
        Some(shadow) => commands.insert(shadow),
        None => commands.remove::<BoxShadow>(),
    };
    let border = bundle.border_width.unwrap_or(UiRect::ZERO);
    let radius = bundle.radius.unwrap_or_default();
    commands.entry::<Node>().and_modify(move |mut node| {
        node.border = border;
        node.border_radius = radius;
    });
}
