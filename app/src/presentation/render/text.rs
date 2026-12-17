//! The text a node draws with: the face a typography resolves to, the tone it
//! resolves from, and the line height it states (spec §4, "Engine text").
//!
//! The face is the plugin's own when it ships that family and weight, else one of
//! the five the player embeds (spec §11, R19–R20). Nothing here reads a file:
//! [`super::look`] turned the plugin's fonts into handles once, at boot.

use bevy::prelude::*;
use bevy::text::{LetterSpacing, LineBreak, LineHeight, TextLayout};
use unmei_engine::ui::{Color, Fill, Style, Typography};

use crate::presentation::style::TextFaces;

use super::look::UiLook;
use super::paint;
use super::tree::Surface;

/// Style a text-bearing node: a `text` or `glyph` node, or the words a slot or
/// control draws. `inherited` is the opacity of every ancestor, which the node's
/// own multiplies (ui-plugin spec §9).
pub(super) fn style(
    entity: &mut EntityCommands<'_>,
    surface: &Surface<'_>,
    style: &Style,
    inherited: f32,
) {
    write(entity, surface.look, surface.faces, style, inherited);
}

/// Restyle a drawn slot's words at its own effective opacity, which already
/// multiplies every ancestor's (sounds and speaker style spec §4).
pub(super) fn restyle(
    entity: &mut EntityCommands<'_>,
    look: &UiLook,
    faces: &TextFaces,
    style: &Style,
    effective_opacity: f32,
) {
    let mut drawn = style.clone();
    drawn.paint.opacity = effective_opacity;
    write(entity, look, faces, &drawn, 1.0);
}

fn write(
    entity: &mut EntityCommands<'_>,
    look: &UiLook,
    faces: &TextFaces,
    style: &Style,
    inherited: f32,
) {
    let Some(typography) = &style.text.typography else {
        return;
    };
    entity.insert(font(look, faces, typography));
    entity.insert(super::tree::TextWeight(typography.weight));
    entity.insert(LineHeight::Px(typography.line_height_px));
    entity.insert(spacing(typography));
    entity.insert(TextLayout {
        linebreak: LineBreak::WordOrCharacter,
        ..default()
    });
    if let Some(tone) = tone_color(style, inherited) {
        entity.insert(TextColor::from(tone));
    }
}

/// The colour a node's words draw in, its effective opacity included: the tone a
/// loop dims.
pub(super) fn tone_color(style: &Style, inherited: f32) -> Option<bevy::prelude::Color> {
    let opacity = style.paint.opacity * inherited;
    tone(style).map(|tone| paint::color(tone, opacity))
}

/// The tone a node draws its text in: a `text` or `glyph` node's own `fill`,
/// then the tone an enclosing box sets; a slot or control takes the set tone
/// alone (spec §4).
fn tone(style: &Style) -> Option<Color> {
    style
        .text
        .color
        .or_else(|| fill_tone(style.paint.fill.as_ref()))
}

/// A fill's tone. A gradient has no single colour, so its first stop stands for
/// it: a text or glyph node draws one colour.
fn fill_tone(fill: Option<&Fill>) -> Option<Color> {
    match fill? {
        Fill::Color(color) => Some(*color),
        Fill::Linear { stops, .. } | Fill::Radial { stops, .. } => {
            stops.first().map(|stop| stop.color)
        }
    }
}

/// The space a typography adds after each letter, negative to tighten (spec §3).
pub(super) fn spacing(typography: &Typography) -> LetterSpacing {
    LetterSpacing::Px(typography.tracking_px)
}

/// The font a typography names, at its size.
pub(super) fn font(look: &UiLook, faces: &TextFaces, typography: &Typography) -> TextFont {
    let face = look
        .shipped_face(&typography.face, typography.weight)
        .or_else(|| faces.embedded(&typography.face, typography.weight));
    TextFont {
        font: face.unwrap_or_else(|| faces.sans_regular.clone()).into(),
        font_size: FontSize::Px(typography.size_px),
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unmei_engine::ui::{Paint, TextStyle};

    /// A half-opaque node whose words are white.
    fn style() -> Style {
        Style {
            paint: Paint {
                opacity: 0.5,
                ..default()
            },
            width: default(),
            height: default(),
            position: default(),
            offsets: default(),
            z_index: 0,
            motion: None,
            text: TextStyle {
                typography: None,
                color: Some(Color {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                }),
            },
        }
    }

    /// Words draw at the node's own opacity times its ancestors', like the paint
    /// behind them (ui-plugin spec §9).
    #[test]
    fn words_draw_at_the_same_product_as_the_paint() {
        let alone = tone_color(&style(), 1.0).unwrap();
        assert!((alone.alpha() - 0.5).abs() < 1e-6);

        let under_nothing = tone_color(&style(), 0.0).unwrap();
        assert_eq!(under_nothing.alpha(), 0.0);
    }
}
