//! What one settled app's layout gives, as plain data (ui-plugin spec §9).
//!
//! The snapshot is taken after the frames that build and settle a surface, from
//! the components the renderer wrote: a node's rect through its transform and
//! size, the draw order the stack gives it, the effective opacity it carries, the
//! fills and images behind it, and the words it draws. Nothing here reads a
//! private renderer type, so a rule's test needs no app at all.
//!
//! The 1280×720 frame is the reference size, and a node's rect is in the same
//! pixels, which is why the layout app lays out at that size (spec §10).

use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::ui::{
    BackgroundGradient, ComputedNode, ComputedStackIndex, Gradient, OverflowAxis, UiGlobalTransform,
};
use unmei_engine::ui::Color;

use crate::presentation::render::tree::{
    DrawnName, EffectiveOpacity, SurfaceTree, SurfaceTrees, TextWeight,
};
use crate::presentation::render::UiStates;

/// The frame the rules judge against (ui-plugin spec §9).
pub(crate) const FRAME: Vec2 = Vec2::new(1280.0, 720.0);

/// One surface as it is drawn now.
#[derive(Clone, Debug)]
pub struct LaidOut {
    /// The plugin's surface id, which names the file a finding sits in.
    pub(crate) surface: String,
    /// The surface's nodes, parents before their children.
    pub(crate) nodes: Vec<LaidNode>,
    /// Every control and slot the surface draws, by id, as an index into `nodes`.
    pub(crate) named: Vec<(String, usize, Named)>,
}

/// Whether a name is a control the player operates or a slot the engine fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    Control,
    Slot,
}

/// One node of a surface.
#[derive(Clone, Debug, PartialEq)]
pub struct LaidNode {
    /// The index of this node's parent, `None` for the surface's root.
    pub(crate) parent: Option<usize>,
    /// Its laid-out rectangle in reference pixels.
    pub(crate) rect: Rect,
    /// Its place in the draw order; larger is drawn later.
    pub(crate) stack: u32,
    /// Whether the player sees it: a hidden node and its subtree are not drawn.
    pub(crate) shown: bool,
    /// Its effective opacity, its own times its ancestors' (spec §9).
    pub(crate) opacity: f32,
    /// The solid fill it paints, its gradient's stops, and whether it draws an
    /// image — what words under it are read against.
    pub(crate) fill: Option<Color>,
    pub(crate) stops: Vec<Color>,
    pub(crate) image: bool,
    /// The box its nearest clipping container holds it in, when one does, and
    /// which axes that container scrolls: only an axis the player can scroll may
    /// carry the node past the box (spec §9).
    pub(crate) clip: Option<Clip>,
    /// Whether the node draws in its disabled state, which §9's contrast bar
    /// leaves alone: WCAG exempts an inactive component's text, and variant E's
    /// dimmed rows are how a player is told a control is off.
    pub(crate) disabled: bool,
    /// The words it draws, when it draws any.
    pub(crate) text: Option<Words>,
}

/// A clipping container's box and the axes it scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    /// The box the container clips its content to, in reference pixels.
    pub(crate) rect: Rect,
    /// Whether the player can scroll this axis, which is the only way a node may
    /// sit outside the box on it.
    pub(crate) scroll_x: bool,
    pub(crate) scroll_y: bool,
}

/// One node's words.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub(crate) words: String,
    pub(crate) color: Color,
    /// The type size in reference pixels.
    pub(crate) size: f32,
    /// The face's weight: 600 and up is SemiBold or Bold (spec §9's large-text
    /// bar), 400 and down is regular.
    pub(crate) weight: u16,
}

/// Every surface the app draws now, read into [`LaidOut`], keeping only the ones
/// `owned` claims — the surfaces the pack's own plugin draws.
pub(crate) fn take(world: &mut World, owned: impl Fn(&str) -> bool) -> Vec<LaidOut> {
    let trees: Vec<(String, SurfaceTree)> = {
        let registry = world.resource::<SurfaceTrees>();
        registry
            .live(world)
            .map(|(id, tree)| (id.to_string(), tree.clone()))
            .collect()
    };
    let laid: Vec<LaidOut> = trees
        .iter()
        .filter(|(surface, _)| owned(surface))
        .filter_map(|(surface, tree)| surface_of(world, surface, tree))
        .collect();
    laid
}

/// One surface, walked from its root. The entity tree is the truth about what a
/// player sees, so an item a list's owner spawned separately is walked here too,
/// and a node the renderer hid with `Display::None` takes its subtree with it.
fn surface_of(world: &World, surface: &str, tree: &SurfaceTree) -> Option<LaidOut> {
    let root = tree.root?;
    let drawn = world
        .get::<bevy::ui::Node>(root)
        .is_none_or(|layout| layout.display != Display::None);
    if !drawn {
        return None;
    }
    let mut nodes = Vec::new();
    let mut named = Vec::new();
    walk(
        world,
        root,
        None,
        true,
        &mut Vec::new(),
        &mut nodes,
        &mut named,
    );
    Some(LaidOut {
        surface: surface.to_string(),
        nodes,
        named,
    })
}

/// A node's own data, or `None` for an entity with no layout.
fn node_of(world: &World, entity: Entity) -> Option<LaidNode> {
    let node = world.get::<ComputedNode>(entity)?;
    let transform = world.get::<UiGlobalTransform>(entity)?;
    let scale = node.inverse_scale_factor();
    let centre = transform.transform_point2(Vec2::ZERO) * scale;
    Some(LaidNode {
        parent: None,
        rect: Rect::from_center_size(centre, node.size() * scale),
        stack: world
            .get::<ComputedStackIndex>(entity)
            .map(|stack| stack.0)
            .unwrap_or(0),
        shown: world
            .get::<bevy::ui::Node>(entity)
            .is_none_or(|layout| layout.display != Display::None),
        opacity: world
            .get::<EffectiveOpacity>(entity)
            .map(|opacity| opacity.0)
            .unwrap_or(1.0),
        fill: world
            .get::<BackgroundColor>(entity)
            .map(|fill| colour(fill.0)),
        stops: world
            .get::<BackgroundGradient>(entity)
            .map(stops)
            .unwrap_or_default(),
        image: world.get::<ImageNode>(entity).is_some(),
        clip: None,
        disabled: world
            .get::<UiStates>(entity)
            .is_some_and(|states| states.disabled),
        text: words_of(world, entity),
    })
}

/// One node and everything under it. `clips` holds the axes of every clipping
/// ancestor still open, nearest last, so a node knows whether the box holding it
/// can ever be scrolled.
fn walk(
    world: &World,
    entity: Entity,
    parent: Option<usize>,
    shown: bool,
    clips: &mut Vec<(bool, bool)>,
    out: &mut Vec<LaidNode>,
    named: &mut Vec<(String, usize, Named)>,
) {
    let Some(mut node) = node_of(world, entity) else {
        return;
    };
    node.parent = parent;
    node.shown = shown && node.shown;
    if let (Some(box_), Some(&(scroll_x, scroll_y))) =
        (world.get::<bevy::ui::CalculatedClip>(entity), clips.last())
    {
        let scale = world
            .get::<ComputedNode>(entity)
            .map(|node| node.inverse_scale_factor())
            .unwrap_or(1.0);
        node.clip = Some(Clip {
            rect: Rect {
                min: box_.clip.min * scale,
                max: box_.clip.max * scale,
            },
            scroll_x,
            scroll_y,
        });
    }
    let index = out.len();
    let shown_here = node.shown;
    out.push(node);
    if let Some(drawn) = world.get::<DrawnName>(entity) {
        let kind = if drawn.control {
            Named::Control
        } else {
            Named::Slot
        };
        named.push((drawn.name.clone(), index, kind));
    }
    let opens = world.get::<bevy::ui::Node>(entity).and_then(|layout| {
        let clips = layout.overflow.x != OverflowAxis::Visible
            || layout.overflow.y != OverflowAxis::Visible;
        clips.then(|| {
            (
                layout.overflow.x == OverflowAxis::Scroll,
                layout.overflow.y == OverflowAxis::Scroll,
            )
        })
    });
    if let Some(axis) = opens {
        clips.push(axis);
    }
    let children: Vec<Entity> = world
        .get::<Children>(entity)
        .map(|children| children.iter().collect())
        .unwrap_or_default();
    for child in children {
        walk(world, child, Some(index), shown_here, clips, out, named);
    }
    if opens.is_some() {
        clips.pop();
    }
}

/// The words a node draws, when it draws any.
fn words_of(world: &World, entity: Entity) -> Option<Words> {
    let text = world.get::<Text>(entity)?;
    if text.0.trim().is_empty() {
        return None;
    }
    Some(Words {
        words: text.0.clone(),
        color: world
            .get::<TextColor>(entity)
            .map(|tone| colour(tone.0))
            .unwrap_or(Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            }),
        size: world
            .get::<TextFont>(entity)
            .map(|font| match font.font_size {
                FontSize::Px(px) => px,
                _ => 0.0,
            })
            .unwrap_or(0.0),
        weight: world
            .get::<TextWeight>(entity)
            .map(|weight| weight.0)
            .unwrap_or(400),
    })
}

/// The gradient's stops as colours, alpha included.
fn stops(gradient: &BackgroundGradient) -> Vec<Color> {
    let mut out = Vec::new();
    for layer in &gradient.0 {
        match layer {
            Gradient::Linear(linear) => {
                out.extend(linear.stops.iter().map(|stop| colour(stop.color)))
            }
            Gradient::Radial(radial) => {
                out.extend(radial.stops.iter().map(|stop| colour(stop.color)))
            }
            Gradient::Conic(conic) => out.extend(conic.stops.iter().map(|stop| colour(stop.color))),
        }
    }
    out
}

/// A Bevy colour as one sRGB value with its alpha.
pub(crate) fn colour(color: bevy::prelude::Color) -> Color {
    let srgba = color.to_srgba();
    Color {
        r: srgba.red,
        g: srgba.green,
        b: srgba.blue,
        a: srgba.alpha,
    }
}
