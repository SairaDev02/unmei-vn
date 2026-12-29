//! The pack's stage plugin: the optional `stage/` folder, the `stage.ron` it
//! holds, the images beside it and the stage description the play surface
//! draws from (stage plugin spec §1, §2, §11).
//!
//! The module is Bevy-free, and every source reaches the rules through one
//! function, [`load_from`]: the check, the boot and the tests therefore accept
//! exactly the same plugins. Everything a plugin's files must satisfy becomes a
//! [`Finding`] in its own outcome and never a reason for [`crate::load_pack`] to
//! fail, because the pack still plays and the UI plugin is unaffected (plugin
//! family F3). A stage plugin with any error is not used: [`StageOutcome::stage`]
//! is `None`, and the player draws [`description::Stage::reference`].
//!
//! The passes run in one order — §11's confinement over the source's paths, the
//! folder's file caps and every image's format and size, then `stage.ron`'s
//! version, its shape and its five positions — and each pass ends the plugin
//! when it found an error, so a folder that breaks a cap is never read on and a
//! version this build does not read is never judged further.

mod ambients;
mod backgrounds;
mod caps;
mod description;
mod effects;
mod file;
mod focus;
mod fx;
mod images;
mod layers;
mod looks;
mod loops;
mod motion;
mod npcs;
mod positions;
mod tracks;
mod transitions;
mod treatment;

use std::collections::BTreeSet;
use std::path::Path;

use crate::content::{Line, Pack};
use crate::finding::{rules, sort_findings, Finding, Location, Severity};
use crate::plugin_folder::{FileCaps, Folder, Rules};

pub use self::ambients::{Ambient, Ambients};
pub use self::backgrounds::{BackgroundFrame, BackgroundStyle, Backgrounds, Color, Fit, Treatment};
pub use self::caps::{
    MAX_AMBIENT_ENTRIES, MAX_BACKGROUND_ENTRIES, MAX_EFFECT_ENTRIES, MAX_FILES, MAX_FILE_BYTES,
    MAX_IMAGE_SIDE, MAX_KEYFRAMES, MAX_LOOK_ENTRIES, MAX_NPC_ENTRIES, MAX_TOTAL_BYTES,
    MAX_TRACK_MS, MAX_TRANSITION_ENTRIES,
};
pub use self::description::{
    AutoArrangement, NpcEntry, Offset, Placement, Position, Positions, Stage, SPRITE_Z_BASE,
    STAGE_HEIGHT, STAGE_WIDTH,
};
pub use self::effects::{color_layer_alpha, Effect, EffectKind, Effects};
pub use self::file::FORMAT_VERSION;
pub use self::focus::Focus;
pub use self::fx::fx_findings;
pub use self::layers::{ambient_z, colour_layer_z, sprite_z};
pub use self::looks::Looks;
pub use self::loops::{Loop, MIN_PERIOD_MS};
pub use self::npcs::npc_findings;
pub use self::positions::position_findings;
pub use self::tracks::{MoveTrack, Track, Tracks, Transition, Transitions};
pub use self::transitions::transition_findings;
pub use crate::plugin_folder::{MemorySource, Source};

/// The folder a stage plugin lives in, relative to the pack root: its name, the
/// rules it reports and the file-level caps of §11.
pub const FOLDER: Folder = Folder::new(
    "stage",
    Rules {
        file_read: rules::STAGE_FILE_READ,
        parse: rules::STAGE_PARSE,
        version: rules::STAGE_VERSION,
        path_escape: rules::STAGE_PATH_ESCAPE,
        cap: rules::STAGE_CAP,
    },
    FileCaps {
        files: caps::MAX_FILES,
        file_bytes: caps::MAX_FILE_BYTES,
        total_bytes: caps::MAX_TOTAL_BYTES,
    },
);

/// What a pack's `stage/` folder gives the player: no folder at all, a stage
/// description this build reads, or the findings that stopped it. A failure is
/// the stage plugin's alone; the pack still plays and the UI plugin still
/// loads.
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "the loaded stage description is the common value and keeps its direct access"
)]
pub enum StageOutcome {
    /// The pack has no `stage/` folder, which is not a failure.
    Absent,
    /// The plugin passed every static rule.
    Loaded(Stage),
    /// The plugin's findings, in the order the check reports them. Every one is
    /// an error, so a failed plugin never draws.
    Failed(Vec<Finding>),
}

impl StageOutcome {
    /// The plugin's findings, in the order the check reports them: none when
    /// the pack has no plugin, and every finding of one that stopped.
    pub fn findings(&self) -> &[Finding] {
        match self {
            StageOutcome::Absent | StageOutcome::Loaded(_) => &[],
            StageOutcome::Failed(findings) => findings,
        }
    }

    /// The stage description the play surface draws from, when the plugin
    /// loaded.
    pub fn stage(&self) -> Option<&Stage> {
        match self {
            StageOutcome::Loaded(stage) => Some(stage),
            StageOutcome::Absent | StageOutcome::Failed(_) => None,
        }
    }

    fn failed(mut findings: Vec<Finding>) -> Self {
        sort_findings(&mut findings);
        StageOutcome::Failed(findings)
    }
}

/// Read the plugin in `pack_root`'s `stage/` folder (spec §1).
pub fn load(pack_root: &Path) -> StageOutcome {
    match FOLDER.open(pack_root) {
        Ok(Some(source)) => load_from(&source),
        Ok(None) => StageOutcome::Absent,
        Err(findings) => StageOutcome::failed(findings),
    }
}

/// Run every static stage rule over one source, for a folder just walked or a
/// plugin a caller holds in memory.
///
/// §11's confinement comes first: a path is checked before any file it names is
/// opened, and a source still holding one that leaves the folder stops here.
/// The caps come next, and the passes after them open files, so a folder over a
/// cap is exactly what those passes must not read: its content shapes no
/// finding beyond the cap itself.
pub fn load_from(source: &dyn Source) -> StageOutcome {
    let findings = FOLDER.check_paths(source);
    if stops(&findings) {
        return StageOutcome::failed(findings);
    }

    let mut findings = Vec::new();
    caps::check(source, &mut findings);
    if stops(&findings) {
        return StageOutcome::failed(findings);
    }

    let Some(stage) = file::check(source, &mut findings) else {
        return StageOutcome::failed(findings);
    };
    StageOutcome::Loaded(stage)
}

/// The findings the pack gives a loaded stage plugin (stage plugin spec §5,
/// §13): a `backgrounds` key no script's `bg <id>` uses is
/// `stage.background.unknown`, a warning that never fails the plugin.
pub fn background_findings(stage: &Stage, pack: &Pack) -> Vec<Finding> {
    let used: BTreeSet<&str> = pack
        .scenes
        .values()
        .flat_map(|scene| scene.lines.iter())
        .filter_map(|line| match line {
            Line::Bg { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    let file = FOLDER.display(file::FILE);
    stage
        .backgrounds
        .iter()
        .filter(|(id, _)| !used.contains(id.as_str()))
        .map(|(id, _)| {
            Finding::warning(
                file.clone(),
                Location::Field(format!("backgrounds.{id}")),
                rules::STAGE_BACKGROUND_UNKNOWN,
                format!("no script's `bg` uses `{id}`"),
            )
        })
        .collect()
}

/// A parser's report over a fixture `stage.ron`, for the stage modules' own
/// tests.
#[cfg(test)]
pub(super) fn test_report(findings: &mut Vec<Finding>) -> crate::plugin_value::Report<'_> {
    crate::plugin_value::Report::new(
        "stage/stage.ron",
        findings,
        rules::STAGE_PARSE,
        rules::STAGE_CAP,
    )
}

/// Whether a pass found an error. A stage plugin has no warning rule yet, so a
/// non-empty list always stops it (spec §13).
fn stops(findings: &[Finding]) -> bool {
    findings
        .iter()
        .any(|finding| finding.severity == Severity::Error)
}
