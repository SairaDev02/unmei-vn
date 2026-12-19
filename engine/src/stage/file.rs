//! `stage/stage.ron`: the format version, the five positions and the `auto`
//! arrangement the stage plugin places sprites with (stage plugin spec §1, §2).
//!
//! The file is the folder's entry point — the file that says which format
//! version the folder is written in — so its rules decide whether the rest of
//! the folder is read at all. The format version is read from the raw value
//! before the file's shape, so a version this build does not read reports
//! `stage.version` whatever fields that version adds. The field shape is
//! derived: a field the format does not accept is `stage.parse`, and a later
//! ticket's field joins the derived types without touching this pass. Every
//! position's own finding names its field, so a missing or misspelled position
//! says which one it is.

use std::collections::BTreeMap;

use crate::finding::{rules, Finding, Location};
use crate::plugin_folder::{check_relative, Source};

use super::caps::MAX_BACKGROUND_ENTRIES;
use super::description::{
    AutoArrangement, BackgroundFrame, BackgroundStyle, Backgrounds, Color, Fit, Placement,
    Position, Positions, Stage, Tracks, Treatment,
};
use super::effects::{self, Effects};
use super::focus::Focus;
use super::images;
use super::npcs::RawNpcEntry;
use super::FOLDER;

/// The stage file, relative to the plugin folder.
pub(super) const FILE: &str = "stage.ron";

/// The format version this build reads, matched exactly (spec §1).
pub const FORMAT_VERSION: u32 = 1;

/// The version field alone, read before the rest of the file's shape. Unknown
/// fields are left to the shape pass, so a version this build does not read
/// reports its version rather than its fields.
#[derive(serde::Deserialize)]
struct VersionOnly {
    format_version: u32,
}

/// `stage/stage.ron` as this build reads it. A field outside this shape is a
/// parse failure, so a misspelling is reported rather than dropped.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStage {
    #[allow(
        dead_code,
        reason = "the version pass reads it before the shape parse; the field stays so the shape accepts it"
    )]
    format_version: u32,
    positions: BTreeMap<String, RawPlacement>,
    auto: RawAuto,
    #[serde(default)]
    npcs: BTreeMap<String, RawNpcEntry>,
    #[serde(default)]
    backgrounds: BTreeMap<String, RawBackground>,
    #[serde(default, deserialize_with = "some")]
    focus: Option<RawFocus>,
}

/// The `focus` entry as the file writes it: the brightness and saturation the
/// sprites that are not speaking draw with (spec §6).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFocus {
    brightness: f32,
    saturation: f32,
}

/// One `backgrounds` entry as the file writes it: either empty `()`, which is
/// every default, or a field map (spec §5).
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum RawBackground {
    Unit(()),
    Fields(Box<RawBackgroundFields>),
}

/// One `backgrounds` entry's fields: every field is optional, so an omitted
/// field keeps the default (spec §5).
#[derive(Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBackgroundFields {
    #[serde(default)]
    fit: Fit,
    #[serde(default, deserialize_with = "some")]
    image: Option<String>,
    #[serde(default, deserialize_with = "some")]
    tint: Option<RawColor>,
    #[serde(default, deserialize_with = "some")]
    brightness: Option<f32>,
    #[serde(default, deserialize_with = "some")]
    saturation: Option<f32>,
    #[serde(default, deserialize_with = "some")]
    vignette: Option<f32>,
}

/// Read an optional field authored as its bare value: `vignette: 0.5` rather
/// than RON's `Some(0.5)`, as the UI manifest's `text_speed` does.
fn some<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// A colour literal as the UI plugin's token table writes one: all four
/// channels, each from 0 to 1.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawColor {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

/// One position as the file writes it: every field but `flip` is required, and
/// `flip` defaults to no mirroring.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlacement {
    x: f32,
    y: f32,
    scale: f32,
    layer: i32,
    #[serde(default)]
    flip: bool,
}

/// The `auto` arrangement as the file writes it.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAuto {
    spacing: f32,
    y: f32,
    scale: f32,
    layer: i32,
}

/// Read and judge `stage/stage.ron`, returning the stage description the later
/// passes and the player draw from. `None` means the file failed, so the folder
/// is never read on.
pub(super) fn check(source: &dyn Source, findings: &mut Vec<Finding>) -> Option<Stage> {
    let file = source.display(FILE);
    if !FOLDER.require(source, FILE, findings) {
        return None;
    }
    let value = FOLDER.read_ron(source, FILE, "stage file", findings)?;

    let version: VersionOnly = match value.clone().into_rust() {
        Ok(version) => version,
        Err(error) => {
            findings.push(parse_finding(&file, format!("invalid RON: {error}")));
            return None;
        }
    };
    if version.format_version != FORMAT_VERSION {
        findings.push(Finding::new(
            file,
            Location::Field("format_version".to_string()),
            FOLDER.rules().version,
            format!(
                "format_version is {}; this build reads version {FORMAT_VERSION}",
                version.format_version
            ),
        ));
        return None;
    }

    let mut value = value;
    let (track_value, effect_value, transitions_value, default_transition) = match &mut value {
        ron::Value::Map(map) => (
            map.remove(&ron::Value::String("tracks".to_string())),
            map.remove(&ron::Value::String("effects".to_string())),
            map.remove(&ron::Value::String("transitions".to_string())),
            map.remove(&ron::Value::String("default_transition".to_string())),
        ),
        _ => (None, None, None, None),
    };
    let raw: RawStage = match value.into_rust() {
        Ok(raw) => raw,
        Err(error) => {
            findings.push(parse_finding(&file, format!("invalid RON: {error}")));
            return None;
        }
    };
    let positions = positions(&raw.positions, &file, findings)?;
    let npcs = super::npcs::map(raw.npcs, &file, findings)?;
    let backgrounds = backgrounds(&raw.backgrounds, source, &file, findings);
    let focus = focus_entry(raw.focus.as_ref(), &file, findings)?;
    let tracks = match track_value {
        Some(value) => super::motion::parse(value, &file, findings),
        None => Some(Tracks::NONE),
    };
    let effects = match effect_value {
        Some(value) => effects::parse(value, &file, findings),
        None => Some(Effects::empty()),
    };
    let transitions =
        super::transitions::parse(transitions_value, default_transition, &file, findings);
    Some(Stage {
        background: BackgroundFrame::STAGE,
        positions,
        auto: AutoArrangement {
            spacing: raw.auto.spacing,
            y: raw.auto.y,
            scale: raw.auto.scale,
            layer: raw.auto.layer,
        },
        npcs,
        backgrounds: backgrounds?,
        tracks: tracks?,
        transitions: transitions?,
        focus,
        effects: effects?,
    })
}

/// The optional `focus` entry: both values must be finite numbers (spec §6).
fn focus_entry(
    raw: Option<&RawFocus>,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Option<Focus>> {
    let Some(raw) = raw else {
        return Some(None);
    };
    let mut valid = true;
    for (name, value) in [
        ("brightness", raw.brightness),
        ("saturation", raw.saturation),
    ] {
        if !value.is_finite() {
            findings.push(field_finding(
                file,
                &format!("focus.{name}"),
                rules::STAGE_PARSE,
                format!("expected a finite number, found {value}"),
            ));
            valid = false;
        }
    }
    valid.then_some(Some(Focus {
        brightness: raw.brightness,
        saturation: raw.saturation,
    }))
}

/// Read every `backgrounds` entry, reporting each bad field at its own path.
/// The map's entry cap is judged before any entry is read, so an oversized map
/// never feeds the entry rules.
fn backgrounds(
    raw: &BTreeMap<String, RawBackground>,
    source: &dyn Source,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Backgrounds> {
    if raw.len() > MAX_BACKGROUND_ENTRIES {
        findings.push(Finding::new(
            file,
            Location::File,
            rules::STAGE_CAP,
            format!(
                "the stage defines {} backgrounds entries; the cap is {MAX_BACKGROUND_ENTRIES}",
                raw.len()
            ),
        ));
        return None;
    }
    let mut map = Backgrounds::empty();
    let mut valid = true;
    for (id, raw) in raw {
        let path = format!("backgrounds.{id}");
        let raw = match raw {
            RawBackground::Unit(()) => RawBackgroundFields::default(),
            RawBackground::Fields(fields) => RawBackgroundFields {
                fit: fields.fit,
                image: fields.image.clone(),
                tint: fields.tint.as_ref().map(|color| RawColor {
                    r: color.r,
                    g: color.g,
                    b: color.b,
                    a: color.a,
                }),
                brightness: fields.brightness,
                saturation: fields.saturation,
                vignette: fields.vignette,
            },
        };
        match background(raw, &path, source, file, findings) {
            Some(style) => map.insert(id.clone(), style),
            None => valid = false,
        }
    }
    valid.then_some(map)
}

/// One entry's fields, each validated where it is authored. Any bad field
/// reports and drops the whole entry, so a half-applied background never
/// reaches the player.
fn background(
    raw: RawBackgroundFields,
    path: &str,
    source: &dyn Source,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<BackgroundStyle> {
    let mut ok = true;
    let mut style = BackgroundStyle {
        fit: raw.fit,
        ..BackgroundStyle::default()
    };
    if let Some(image) = raw.image {
        let property = format!("{path}.image");
        match check_relative(&image) {
            Err(reason) => {
                findings.push(field_finding(
                    file,
                    &property,
                    rules::STAGE_PATH_ESCAPE,
                    reason,
                ));
                ok = false;
            }
            Ok(()) if !source.paths().iter().any(|listed| listed == &image) => {
                findings.push(field_finding(
                    file,
                    &property,
                    rules::STAGE_FILE_READ,
                    format!("`{image}` is not a file in `stage/`"),
                ));
                ok = false;
            }
            Ok(()) if image == FILE || !images::is_png(&image) => {
                findings.push(field_finding(
                    file,
                    &property,
                    rules::STAGE_IMAGE_FORMAT,
                    format!("`{image}` is not a PNG; every stage image has a `.png` name"),
                ));
                ok = false;
            }
            Ok(()) => style.image = Some(image),
        }
    }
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
                findings.push(field_finding(
                    file,
                    &format!("{property}.{channel}"),
                    rules::STAGE_PARSE,
                    format!("a colour channel runs from 0 to 1, found {value}"),
                ));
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
                findings.push(field_finding(
                    file,
                    &format!("{path}.{name}"),
                    rules::STAGE_PARSE,
                    format!("expected a finite number, found {value}"),
                ));
                ok = false;
            }
        }
    }
    if let Some(vignette) = raw.vignette {
        if (0.0..=1.0).contains(&vignette) {
            treatment.vignette = vignette;
        } else {
            findings.push(field_finding(
                file,
                &format!("{path}.vignette"),
                rules::STAGE_PARSE,
                format!("a vignette strength runs from 0 to 1, found {vignette}"),
            ));
            ok = false;
        }
    }
    style.treatment = treatment;
    ok.then_some(style)
}

fn field_finding(file: &str, path: &str, rule: &str, message: String) -> Finding {
    Finding::new(file, Location::Field(path.to_string()), rule, message)
}

/// The five positions a stage plugin must place (spec §2). Every missing and
/// every unknown position is reported together, so an author fixes the map in
/// one pass.
fn positions(
    raw: &BTreeMap<String, RawPlacement>,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Positions> {
    let mut valid = true;
    let mut slots: [Option<Placement>; 5] = [None; 5];
    for (name, placement) in raw {
        let Some(position) = Position::parse(name) else {
            findings.push(Finding::new(
                file,
                Location::Field(format!("positions.{name}")),
                rules::STAGE_PARSE,
                format!(
                    "`{name}` is not a position; the five positions are `{}`",
                    Position::NAMES.join("`, `")
                ),
            ));
            valid = false;
            continue;
        };
        slots[position.index()] = Some(Placement {
            x: placement.x,
            y: placement.y,
            scale: placement.scale,
            layer: placement.layer,
            flip: placement.flip,
        });
    }

    let mut placements = Vec::with_capacity(Position::ALL.len());
    for position in Position::ALL {
        match slots[position.index()] {
            Some(placement) => placements.push(placement),
            None => {
                findings.push(Finding::new(
                    file,
                    Location::Field(format!("positions.{}", position.name())),
                    rules::STAGE_PARSE,
                    format!(
                        "the stage places no `{}` position; a stage plugin places all five",
                        position.name()
                    ),
                ));
                valid = false;
            }
        }
    }
    if !valid {
        return None;
    }
    placements.try_into().ok().map(Positions::new)
}

fn parse_finding(file: &str, message: String) -> Finding {
    Finding::new(file, Location::File, rules::STAGE_PARSE, message)
}
