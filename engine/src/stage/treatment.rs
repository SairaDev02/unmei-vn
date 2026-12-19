//! The treatment fields a `backgrounds` entry and a `looks` entry share
//! (stage plugin spec §5, §6): an optional `tint`, `brightness`, `saturation`
//! and `vignette`, each validated where it is authored with the same ranges
//! and the same messages.

use crate::finding::{rules, Finding};

use super::description::{Color, Treatment};
use super::motion::push;

/// One treatment's authored fields, each optional so an omitted field keeps
/// its neutral value.
#[derive(Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawTreatment {
    #[serde(default, deserialize_with = "some")]
    pub(super) tint: Option<RawColor>,
    #[serde(default, deserialize_with = "some")]
    pub(super) brightness: Option<f32>,
    #[serde(default, deserialize_with = "some")]
    pub(super) saturation: Option<f32>,
    #[serde(default, deserialize_with = "some")]
    pub(super) vignette: Option<f32>,
}

/// A colour literal as the UI plugin's token table writes one: all four
/// channels, each from 0 to 1.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawColor {
    pub(super) r: f32,
    pub(super) g: f32,
    pub(super) b: f32,
    pub(super) a: f32,
}

/// Read an optional field authored as its bare value: `vignette: 0.5` rather
/// than RON's `Some(0.5)`, as the UI manifest's `text_speed` does.
pub(super) fn some<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// Judge every authored field of one treatment, reporting each bad one at its
/// own path. `None` means at least one field failed, so the entry is dropped.
pub(super) fn parse(
    raw: RawTreatment,
    path: &str,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Treatment> {
    let mut ok = true;
    let mut treatment = Treatment::default();
    if let Some(tint) = raw.tint {
        let property = format!("{path}.tint");
        let mut color = Color::default();
        let mut valid = true;
        for (channel, value, slot) in [
            ("r", tint.r, &mut color.r),
            ("g", tint.g, &mut color.g),
            ("b", tint.b, &mut color.b),
            ("a", tint.a, &mut color.a),
        ] {
            if !(0.0..=1.0).contains(&value) || !value.is_finite() {
                push(
                    findings,
                    file,
                    &format!("{property}.{channel}"),
                    rules::STAGE_PARSE,
                    format!("a colour channel runs from 0 to 1, found {value}"),
                );
                valid = false;
            } else {
                *slot = value;
            }
        }
        if valid {
            treatment.tint = color;
        } else {
            ok = false;
        }
    }
    for (name, value, slot) in [
        ("brightness", raw.brightness, &mut treatment.brightness),
        ("saturation", raw.saturation, &mut treatment.saturation),
    ] {
        if let Some(value) = value {
            if value.is_finite() {
                *slot = value;
            } else {
                push(
                    findings,
                    file,
                    &format!("{path}.{name}"),
                    rules::STAGE_PARSE,
                    format!("expected a finite number, found {value}"),
                );
                ok = false;
            }
        }
    }
    if let Some(vignette) = raw.vignette {
        if (0.0..=1.0).contains(&vignette) {
            treatment.vignette = vignette;
        } else {
            push(
                findings,
                file,
                &format!("{path}.vignette"),
                rules::STAGE_PARSE,
                format!("a vignette strength runs from 0 to 1, found {vignette}"),
            );
            ok = false;
        }
    }
    ok.then_some(treatment)
}
