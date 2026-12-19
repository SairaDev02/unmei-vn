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

use super::description::{
    AutoArrangement, BackgroundFrame, Placement, Position, Positions, Stage, Tracks,
};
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
    let track_value = match &mut value {
        ron::Value::Map(map) => map.remove(&ron::Value::String("tracks".to_string())),
        _ => None,
    };
    let raw: RawStage = match value.into_rust() {
        Ok(raw) => raw,
        Err(error) => {
            findings.push(parse_finding(&file, format!("invalid RON: {error}")));
            return None;
        }
    };
    let positions = positions(&raw.positions, &file, findings)?;
    let tracks = match track_value {
        Some(value) => super::motion::parse(value, &file, findings)?,
        None => Tracks::NONE,
    };
    Some(Stage {
        background: BackgroundFrame::STAGE,
        positions,
        auto: AutoArrangement {
            spacing: raw.auto.spacing,
            y: raw.auto.y,
            scale: raw.auto.scale,
            layer: raw.auto.layer,
        },
        tracks,
    })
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
