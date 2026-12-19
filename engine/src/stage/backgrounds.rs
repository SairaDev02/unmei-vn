//! The background half of the stage description: its frame, the stage's
//! colours and treatments and the `backgrounds` map's fit, image override and
//! treatment (stage plugin spec §5, §6).

use std::collections::BTreeMap;

use super::description::{STAGE_HEIGHT, STAGE_WIDTH};

/// The frame the stage draws the background in, in stage pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackgroundFrame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl BackgroundFrame {
    /// The frame the reference stage stretches a background across: the whole
    /// 1280×720 stage, centred on the origin.
    pub const STAGE: BackgroundFrame = BackgroundFrame {
        x: 0.0,
        y: 0.0,
        width: STAGE_WIDTH,
        height: STAGE_HEIGHT,
    };

    /// The z the background draws at, behind every sprite layer.
    pub fn z(self) -> f32 {
        0.0
    }
}

/// An sRGB colour with alpha, each channel from 0 to 1, as the UI plugin's
/// colour literals spell one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    /// The neutral tint: white, which multiplies an image by one.
    pub const WHITE: Color = Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
}

impl Default for Color {
    fn default() -> Color {
        Color::WHITE
    }
}

/// The treatment a stage image draws with through the stage shader (spec §6):
/// its tint, brightness and saturation, and the vignette strength a background
/// or a look may add. Neutral values draw an image unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Treatment {
    /// The colour multiplied into the image; white is neutral.
    pub tint: Color,
    /// The multiplier on every channel; 1 is neutral.
    pub brightness: f32,
    /// The saturation factor; 1 is neutral and 0 is greyscale.
    pub saturation: f32,
    /// The vignette strength from 0 to 1; 0 is none.
    pub vignette: f32,
}

impl Treatment {
    /// The treatment that draws every stage image as a plain sprite.
    pub const NEUTRAL: Treatment = Treatment {
        tint: Color::WHITE,
        brightness: 1.0,
        saturation: 1.0,
        vignette: 0.0,
    };

    /// This treatment with `other` applied on top of it: the tints,
    /// brightnesses and saturations multiply, and the vignette strengths
    /// screen together (`1 - (1 - a)(1 - b)`), so a sum of strengths stays
    /// within 0..1 and either one alone is unchanged.
    pub fn combine(self, other: Treatment) -> Treatment {
        Treatment {
            tint: Color {
                r: self.tint.r * other.tint.r,
                g: self.tint.g * other.tint.g,
                b: self.tint.b * other.tint.b,
                a: self.tint.a * other.tint.a,
            },
            brightness: self.brightness * other.brightness,
            saturation: self.saturation * other.saturation,
            vignette: (1.0 - (1.0 - self.vignette) * (1.0 - other.vignette)).clamp(0.0, 1.0),
        }
    }
}

impl Default for Treatment {
    fn default() -> Treatment {
        Treatment::NEUTRAL
    }
}

/// How a background image fits the 1280×720 stage (spec §5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    /// Preserve the aspect, fill the stage and crop the overflow.
    Cover,
    /// Preserve the aspect and fit inside the stage, letterboxing on the
    /// stage's clear colour.
    Contain,
    /// Fill the 1280×720 stage exactly, today's behaviour.
    #[default]
    Stretch,
}

impl Fit {
    /// Each fit with the spelling a stage file authors.
    const ALL: [(Fit, &'static str); 3] = [
        (Fit::Cover, "cover"),
        (Fit::Contain, "contain"),
        (Fit::Stretch, "stretch"),
    ];

    /// The three authored spellings, in the order a message names them.
    pub const NAMES: [&'static str; 3] = [Fit::ALL[0].1, Fit::ALL[1].1, Fit::ALL[2].1];

    /// The fit `authored` names, or `None` when it is not one of the three.
    pub fn parse(authored: &str) -> Option<Fit> {
        Fit::ALL
            .iter()
            .find(|(_, name)| *name == authored)
            .map(|(fit, _)| *fit)
    }
}

impl<'de> serde::Deserialize<'de> for Fit {
    fn deserialize<D>(deserializer: D) -> Result<Fit, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let authored: String = serde::Deserialize::deserialize(deserializer)?;
        Fit::parse(&authored).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "`{authored}` is not one of `{}`",
                Fit::NAMES.join("`, `")
            ))
        })
    }
}

/// One `backgrounds` entry: its fit, an optional PNG inside `stage/` drawn
/// instead of the pack's own background, its treatment and the ambient loops
/// that run while it shows (spec §5, §9).
#[derive(Clone, Debug, PartialEq)]
pub struct BackgroundStyle {
    pub fit: Fit,
    /// A path inside `stage/` replacing `assets/backgrounds/<id>.png`.
    pub image: Option<String>,
    pub treatment: Treatment,
    /// The names of the ambient loops that run while this background shows.
    pub ambient: Vec<String>,
}

impl Default for BackgroundStyle {
    fn default() -> BackgroundStyle {
        BackgroundStyle {
            fit: Fit::Stretch,
            image: None,
            treatment: Treatment::NEUTRAL,
            ambient: Vec::new(),
        }
    }
}

/// The parsed `backgrounds` map, keyed by background id. An id the map does not
/// name draws the default style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Backgrounds {
    entries: BTreeMap<String, BackgroundStyle>,
}

impl Backgrounds {
    /// The map with no entries.
    pub const fn empty() -> Backgrounds {
        Backgrounds {
            entries: BTreeMap::new(),
        }
    }

    /// The style `id` draws with, defaulting to stretch and neutral.
    pub fn style(&self, id: &str) -> BackgroundStyle {
        self.entries.get(id).cloned().unwrap_or_default()
    }

    /// One entry, when the map names it.
    pub fn get(&self, id: &str) -> Option<&BackgroundStyle> {
        self.entries.get(id)
    }

    /// The entries, in id order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &BackgroundStyle)> {
        self.entries.iter()
    }

    /// The ids, in order, which the preview writes one frame per.
    pub fn ids(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn insert(&mut self, id: String, style: BackgroundStyle) {
        self.entries.insert(id, style);
    }
}
