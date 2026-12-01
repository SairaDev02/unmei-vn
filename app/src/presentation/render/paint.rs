//! The paint a resolved style draws with, as the Bevy UI components that carry
//! it: a fill, a border, a corner radius, shadows, an opacity and a transform
//! (spec §4).
//!
//! One conversion per property, so a state override repaints through the same
//! functions its base paint was built with. Every colour is drawn at the node's
//! effective opacity — its own times its ancestors' (ui-plugin spec §9) — so the
//! value the rules read is the value the player sees.

use bevy::prelude::*;
use bevy::ui::{
    BackgroundGradient, BorderRadius, BoxShadow, ColorStop, Gradient, LinearGradient,
    RadialGradient, RadialGradientShape, ShadowStyle, UiPosition, UiTransform, Val2,
};

use unmei_engine::ui::{Border, Fill, GradientStop, Paint, Radius, Shadow, Transform};

/// A token colour as a Bevy colour: one sRGB value with the opacity applied.
pub(super) fn color(color: unmei_engine::ui::Color, opacity: f32) -> Color {
    Color::srgba(color.r, color.g, color.b, color.a * opacity)
}

/// The background a fill draws: a solid colour, or the gradient that stands in
/// its place. A radial names its centre as fractions of the node, which is Bevy's
/// top-left corner plus the same percentages, and reaches the farthest corner
/// (spec §4).
pub(super) fn background(
    fill: &Fill,
    opacity: f32,
) -> (BackgroundColor, Option<BackgroundGradient>) {
    match fill {
        Fill::Color(value) => (BackgroundColor(color(*value, opacity)), None),
        Fill::Linear { angle_deg, stops } => (
            BackgroundColor(Color::NONE),
            Some(BackgroundGradient(vec![Gradient::Linear(LinearGradient {
                // The format's angle runs left to right at 0 and top to bottom
                // at 90; Bevy's runs bottom to top at 0, clockwise.
                angle: std::f32::consts::TAU * (angle_deg + 90.0) / 360.0,
                stops: stops_of(stops, opacity),
                ..default()
            })])),
        ),
        Fill::Radial { stops, center } => (
            BackgroundColor(Color::NONE),
            Some(BackgroundGradient(vec![Gradient::Radial(RadialGradient {
                position: center.map_or(UiPosition::CENTER, |center| {
                    UiPosition::TOP_LEFT.at_percent(center.x * 100.0, center.y * 100.0)
                }),
                shape: RadialGradientShape::FarthestCorner,
                stops: stops_of(stops, opacity),
                ..default()
            })])),
        ),
    }
}

fn stops_of(stops: &[GradientStop], opacity: f32) -> Vec<ColorStop> {
    stops
        .iter()
        .map(|stop| ColorStop::new(color(stop.color, opacity), Val::Percent(stop.at * 100.0)))
        .collect()
}

/// A border's colour and width, and the radius that rounds both the fill and the
/// border.
pub(super) fn border(edge: Border, opacity: f32) -> (BorderColor, UiRect) {
    (
        BorderColor::all(color(edge.color, opacity)),
        UiRect::all(Val::Px(edge.width)),
    )
}

/// The corner radius, as the same rounding on every corner or one per corner.
pub(super) fn radius(radius: Radius) -> BorderRadius {
    match radius {
        Radius::Uniform(value) => BorderRadius::all(Val::Px(value)),
        Radius::Corners {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        } => BorderRadius {
            top_left: Val::Px(top_left),
            top_right: Val::Px(top_right),
            bottom_right: Val::Px(bottom_right),
            bottom_left: Val::Px(bottom_left),
        },
    }
}

/// The node's shadows, in the order the tree lists them.
pub(super) fn shadows(shadows: &[Shadow], opacity: f32) -> BoxShadow {
    BoxShadow(
        shadows
            .iter()
            .map(|shadow| ShadowStyle {
                color: color(shadow.color, opacity),
                x_offset: Val::Px(shadow.x),
                y_offset: Val::Px(shadow.y),
                spread_radius: Val::Px(shadow.spread),
                blur_radius: Val::Px(shadow.blur),
            })
            .collect(),
    )
}

/// The node's offset, scale and rotation.
pub(super) fn transform(transform: Transform) -> UiTransform {
    UiTransform {
        translation: Val2::px(transform.x, transform.y),
        scale: Vec2::splat(transform.scale),
        rotation: Rot2::radians(transform.rotation_deg.to_radians()),
    }
}

/// Every paint component of a style, in one place so a state override and the
/// base paint cannot drift. `inherited` is the opacity of every ancestor, which
/// the node's own multiplies.
pub(super) fn paint(paint: &Paint, inherited: f32) -> PaintBundle {
    let mut bundle = PaintBundle::default();
    let opacity = paint.opacity * inherited;
    if let Some(fill) = &paint.fill {
        let (background, gradient) = background(fill, opacity);
        bundle.background = Some(background);
        bundle.gradient = gradient;
    }
    if let Some(edge) = paint.border {
        let (border_color, width) = border(edge, opacity);
        bundle.border_color = Some(border_color);
        bundle.border_width = Some(width);
    }
    if let Some(corners) = paint.radius {
        bundle.radius = Some(radius(corners));
    }
    if !paint.shadows.is_empty() {
        bundle.shadow = Some(shadows(&paint.shadows, opacity));
    }
    if paint.transform != Transform::default() {
        bundle.transform = Some(transform(paint.transform));
    }
    bundle
}

/// The paint components one style sets, each present only when the style does.
#[derive(Default)]
pub(super) struct PaintBundle {
    pub background: Option<BackgroundColor>,
    pub gradient: Option<BackgroundGradient>,
    pub border_color: Option<BorderColor>,
    pub border_width: Option<UiRect>,
    pub radius: Option<BorderRadius>,
    pub shadow: Option<BoxShadow>,
    pub transform: Option<UiTransform>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use unmei_engine::ui::Color;

    /// A colour's alpha, as the drawn component carries it.
    fn alpha(background: BackgroundColor) -> f32 {
        background.0.alpha()
    }

    fn red() -> Paint {
        Paint {
            fill: Some(Fill::Color(Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            })),
            opacity: 0.5,
            ..default()
        }
    }

    /// §9's effective opacity: the node's own times its ancestors', so a control
    /// under a half-opaque box draws at a quarter and one under `opacity: 0`
    /// draws at nothing.
    #[test]
    fn a_nodes_colours_draw_at_its_own_opacity_times_its_ancestors() {
        let alone = paint(&red(), 1.0);
        assert!((alpha(alone.background.unwrap()) - 0.5).abs() < 1e-6);

        let under_half = paint(&red(), 0.5);
        assert!((alpha(under_half.background.unwrap()) - 0.25).abs() < 1e-6);

        let under_nothing = paint(&red(), 0.0);
        assert_eq!(alpha(under_nothing.background.unwrap()), 0.0);
    }

    /// The border and the shadows are dimmed by the same product, so one
    /// ancestor hides the whole paint and not just the fill.
    #[test]
    fn the_border_and_the_shadows_draw_at_the_same_product() {
        let style = Paint {
            border: Some(unmei_engine::ui::Border {
                color: Color {
                    r: 0.0,
                    g: 0.0,
                    b: 1.0,
                    a: 1.0,
                },
                width: 2.0,
            }),
            shadows: vec![unmei_engine::ui::Shadow {
                color: Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
                x: 0.0,
                y: 0.0,
                spread: 0.0,
                blur: 4.0,
            }],
            opacity: 0.5,
            ..default()
        };
        let drawn = paint(&style, 0.5);
        assert!((drawn.border_color.unwrap().top.alpha() - 0.25).abs() < 1e-6);
        assert!((drawn.shadow.unwrap().0[0].color.alpha() - 0.25).abs() < 1e-6);
    }
}
