//! The slate's fixture, outcome and plan values, shared by every state's
//! planner and the preview.

use unmei_engine::keiko::Case;
use unmei_engine::StateValue;

use super::speaker::SpeakerSample;
use super::stage::{StageBackgroundSample, StagePositionsSample};

/// One fixture state and what the slate plans for it.
#[derive(Clone, Debug)]
pub struct Fixture {
    /// The state's file stem: `say`, `contents-save`, `confirm-load`.
    pub name: String,
    pub outcome: Outcome,
    /// The speaker entry a sample-line fixture is named and judged for.
    pub speaker: Option<SpeakerSample>,
    /// The background a background-preview fixture shows.
    pub stage_background: Option<StageBackgroundSample>,
    /// The repeated sprite a `stage-positions` fixture places at all five
    /// positions.
    pub stage_positions: Option<StagePositionsSample>,
}

/// A state's plan.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// The case that reaches the state and frames it as `DIR/<name>.png`.
    Case(Case),
    /// Why this pack cannot reach the state.
    Unreachable(String),
}

/// What a slate plans with: the state overrides its cases carry and the picks
/// the script walk takes at each choice. The preview fills it from its CLI; the
/// check plans with none, so both build the same cases from the same code.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub state: Vec<(String, StateValue)>,
    pub picks: Vec<usize>,
    /// The plugin's speaker keys, in key order: one frame and one layout per
    /// entry (sounds and speaker style spec §10).
    pub speakers: Vec<String>,
    /// The stage plugin's background ids, in key order: one frame per entry
    /// (stage plugin spec §12 rule 23).
    pub stage_backgrounds: Vec<String>,
    /// Add the `stage-positions` frame when the pack has a loaded stage plugin.
    pub stage_positions: bool,
    /// Render every fixture in this language tag, via `setting language <tag>`;
    /// `None` is the pack's source language.
    pub language: Option<String>,
    /// The catalog that translates the cases' text assertions, when a language
    /// is requested.
    pub catalog: Option<std::sync::Arc<crate::language::LanguageCatalog>>,
}
