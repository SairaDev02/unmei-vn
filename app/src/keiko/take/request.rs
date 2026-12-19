//! What one take is asked for and what it leaves behind (ui-plugin spec §9: a
//! layout take also reads back the surfaces it drew).

use std::path::{Path, PathBuf};

use unmei_engine::keiko::Case;
use unmei_engine::Pack;

use super::super::observe::{LogLine, Observation};
use super::Live;
use unmei_engine::keiko::Finding;

/// Everything one take needs.
pub struct TakeRequest<'a> {
    pub case: &'a Case,
    pub case_file: String,
    pub original_pack: &'a Path,
    pub pack: &'a Pack,
    pub take_index: usize,
    pub keep: bool,
    pub live: Option<Live>,
    /// The folder a caller chooses for the frames, with each file named by its
    /// step alone (the preview, spec §9.1). `None` keeps §13's folder beside the
    /// real pack and its ordinal names.
    pub frames: Option<PathBuf>,
    /// Draw even when the case has no step that asks for it, so the focus
    /// check's visibility half runs (the menu walk, spec §9.5). A machine with
    /// no fallback adapter still does not draw.
    pub draw: bool,
    /// Draw every surface from the reference plugin, whatever the pack's `ui/`
    /// holds: the preview's look decision for a pack whose plugin failed a rule
    /// (ui-plugin spec §10). The take reports no Notice for it — the preview's
    /// findings are the report, and a frame must not carry a clock.
    pub reference_look: bool,
    /// Lay the app out at 1280×720 with no renderer and read the layout back
    /// when the case ends, so the layout rules judge the state it reached
    /// (ui-plugin spec §9, §10). Exclusive with `draw`: a layout take never
    /// draws, so a `frame` step fails as unavailable rather than waiting on a
    /// renderer the app does not have.
    pub layout: bool,
    /// A sample say-line in one speaker entry's style, replacing the pack's
    /// parked line once the take enters play (sounds and speaker style spec
    /// §10).
    pub sample: Option<crate::states::SpeakerSample>,
    /// A background preview frame's entry, shown alone once the take is in
    /// play (stage plugin spec §12 rule 23).
    pub stage_background: Option<crate::states::StageBackgroundSample>,
    /// The preview's `stage-positions` fixture: one repeated sprite at each of
    /// the five named positions instead of the runtime staging's sprite set.
    pub stage_positions: Option<crate::states::StagePositionsSample>,
}

/// What one take produced.
pub struct TakeResult {
    pub outcome: Result<(), Finding>,
    pub observation: Observation,
    /// One observation per settled step, in order.
    pub records: Vec<Observation>,
    /// Every funnel line the take wrote.
    pub log: Vec<LogLine>,
    pub kept: Option<PathBuf>,
    pub live: bool,
    /// Every surface the app drew when the case ended, read into plain data for
    /// the layout rules (`layout: true` only).
    pub surfaces: Vec<crate::layout::snapshot::LaidOut>,
}
