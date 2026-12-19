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
use crate::plugin_folder::Source;

use super::ambients::{self, Ambients};
use super::backgrounds::{BackgroundFrame, BackgroundStyle, Backgrounds, Fit};
use super::caps::MAX_BACKGROUND_ENTRIES;
use super::description::{AutoArrangement, Placement, Position, Positions, Stage};
use super::effects::{self, Effects};
use super::focus::Focus;
use super::images;
use super::looks::{self, Looks};
use super::npcs::RawNpcEntry;
use super::tracks::Tracks;
use super::treatment::{self, RawColor, RawTreatment};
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
    #[serde(default, deserialize_with = "treatment::some")]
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
    #[serde(default, deserialize_with = "treatment::some")]
    image: Option<String>,
    #[serde(default, deserialize_with = "treatment::some")]
    tint: Option<RawColor>,
    #[serde(default, deserialize_with = "treatment::some")]
    brightness: Option<f32>,
    #[serde(default, deserialize_with = "treatment::some")]
    saturation: Option<f32>,
    #[serde(default, deserialize_with = "treatment::some")]
    vignette: Option<f32>,
    #[serde(default)]
    ambient: Vec<String>,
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
    let (
        track_value,
        effect_value,
        ambient_value,
        look_value,
        transitions_value,
        default_transition,
    ) = match &mut value {
        ron::Value::Map(map) => (
            map.remove(&ron::Value::String("tracks".to_string())),
            map.remove(&ron::Value::String("effects".to_string())),
            map.remove(&ron::Value::String("ambients".to_string())),
            map.remove(&ron::Value::String("looks".to_string())),
            map.remove(&ron::Value::String("transitions".to_string())),
            map.remove(&ron::Value::String("default_transition".to_string())),
        ),
        _ => (None, None, None, None, None, None),
    };
    let raw: RawStage = match value.into_rust() {
        Ok(raw) => raw,
        Err(error) => {
            findings.push(parse_finding(&file, format!("invalid RON: {error}")));
            return None;
        }
    };
    let positions = positions(&raw.positions, &file, findings)?;
    let ambients = match ambient_value {
        Some(value) => ambients::parse(value, source, &file, findings),
        None => Some(Ambients::empty()),
    }?;
    let looks = match look_value {
        Some(value) => looks::parse(value, &file, findings),
        None => Some(Looks::empty()),
    }?;
    let npcs = super::npcs::map(raw.npcs, &file, findings)?;
    let backgrounds = backgrounds(&raw.backgrounds, &ambients, source, &file, findings)?;
    let focus = focus_entry(raw.focus.as_ref(), &file, findings)?;
    let tracks = match track_value {
        Some(value) => super::motion::parse(value, &file, findings),
        None => Some(Tracks::NONE),
    }?;
    let effects = match effect_value {
        Some(value) => effects::parse(value, &file, &ambients, &looks, findings),
        None => Some(Effects::empty()),
    }?;
    let transitions =
        super::transitions::parse(transitions_value, default_transition, &file, findings);
    let stage = Stage {
        background: BackgroundFrame::STAGE,
        positions,
        auto: AutoArrangement {
            spacing: raw.auto.spacing,
            y: raw.auto.y,
            scale: raw.auto.scale,
            layer: raw.auto.layer,
        },
        npcs,
        backgrounds,
        tracks,
        transitions: transitions?,
        focus,
        effects,
        looks,
        ambients,
    };
    if super::stops(findings) {
        return None;
    }
    Some(stage)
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
    ambients: &Ambients,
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
                ambient: fields.ambient.clone(),
            },
        };
        match background(raw, &path, source, file, findings) {
            Some(style) => {
                let mut ok = true;
                for name in &style.ambient {
                    if !ambients.contains(name) {
                        findings.push(field_finding(
                            file,
                            &format!("{path}.ambient"),
                            rules::STAGE_PARSE,
                            format!("`{name}` names no ambient loop of the stage"),
                        ));
                        ok = false;
                    }
                }
                if ok {
                    map.insert(id.clone(), style);
                } else {
                    valid = false;
                }
            }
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
        ambient: raw.ambient,
        ..BackgroundStyle::default()
    };
    if let Some(image) = raw.image {
        match images::reference(image, &format!("{path}.image"), source, file, findings) {
            Some(image) => style.image = Some(image),
            None => ok = false,
        }
    }
    match treatment::parse(
        RawTreatment {
            tint: raw.tint,
            brightness: raw.brightness,
            saturation: raw.saturation,
            vignette: raw.vignette,
        },
        path,
        file,
        findings,
    ) {
        Some(parsed) => style.treatment = parsed,
        None => ok = false,
    }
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
