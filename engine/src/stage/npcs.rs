//! The stage's `npcs` map: per-NPC offsets, mirroring opt-outs and idle loops,
//! the map's entry cap and the pack-aware warning for a key that names no NPC
//! (stage plugin spec §2, §9, §11, §13).

use std::collections::BTreeMap;

use crate::content::Pack;
use crate::finding::{rules, Finding, Location};

use super::caps::MAX_NPC_ENTRIES;
use super::description::{NpcEntry, Offset, Stage};
use super::loops;
use super::treatment::some;
use super::FOLDER;

/// One `npcs` entry as `stage.ron` writes it.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawNpc {
    #[serde(default)]
    offset: RawOffset,
    #[serde(default = "flip_default")]
    flip: bool,
    #[serde(default, deserialize_with = "some")]
    idle: Option<ron::Value>,
}

impl Default for RawNpc {
    fn default() -> Self {
        RawNpc {
            offset: RawOffset::default(),
            flip: flip_default(),
            idle: None,
        }
    }
}

/// An entry is either its fields or an empty unit, which takes both defaults.
#[derive(serde::Deserialize)]
#[serde(untagged)]
pub(super) enum RawNpcEntry {
    Empty(()),
    Named(RawNpc),
}

/// The offset an entry writes, both components defaulting to zero.
#[derive(serde::Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawOffset {
    #[serde(default)]
    x: f32,
    #[serde(default)]
    y: f32,
}

fn flip_default() -> bool {
    true
}

/// Judge the map's entry cap and turn each entry into its description value.
/// One entry over the cap fails the stage plugin with `stage.cap` at the map's
/// field.
pub(super) fn map(
    raw: BTreeMap<String, RawNpcEntry>,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<BTreeMap<String, NpcEntry>> {
    if raw.len() > MAX_NPC_ENTRIES {
        findings.push(Finding::new(
            file.to_string(),
            Location::Field("npcs".to_string()),
            rules::STAGE_CAP,
            format!(
                "the `npcs` map holds {} entries; the cap is {MAX_NPC_ENTRIES}",
                raw.len()
            ),
        ));
        return None;
    }
    Some(
        raw.into_iter()
            .map(|(key, raw)| {
                let entry = match raw {
                    RawNpcEntry::Empty(()) => RawNpc::default(),
                    RawNpcEntry::Named(entry) => entry,
                };
                let idle = match entry.idle {
                    Some(value) => {
                        let path = format!("npcs.{key}.idle");
                        let motion = loops::parse(value, &path, file, findings)?;
                        loops::check(&format!("idle of `{key}`"), &motion, &path, file, findings);
                        Some(motion)
                    }
                    None => None,
                };
                Some((
                    key,
                    NpcEntry {
                        offset: Offset {
                            x: entry.offset.x,
                            y: entry.offset.y,
                        },
                        flip: entry.flip,
                        idle,
                    },
                ))
            })
            .collect::<Option<BTreeMap<_, _>>>()?,
    )
}

/// The `stage.npc.unknown` warnings for a loaded stage plugin (spec §2, §13):
/// one warning per `npcs` key, in key order, that names no NPC in the pack. A
/// warning never fails the stage plugin or the pack.
pub fn npc_findings(stage: &Stage, pack: &Pack) -> Vec<Finding> {
    let file = FOLDER.display(super::file::FILE);
    stage
        .npcs
        .keys()
        .filter(|key| !pack.npcs.contains_key(*key))
        .map(|key| {
            Finding::warning(
                file.clone(),
                Location::Field(format!("npcs.{key}")),
                rules::STAGE_NPC_UNKNOWN,
                format!("the stage's `npcs` key `{key}` names no NPC in the pack"),
            )
        })
        .collect()
}
