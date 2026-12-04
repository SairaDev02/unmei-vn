//! The script walk a slate plans with: how the engine's runner is stepped past
//! each park, the picks a choice takes, and the text a `state` line writes.
//!
//! These lived in the preview until #119: the check and the boot reach their
//! fixture states through the same walk, so the helper moved beside the slate it
//! serves rather than the slate reaching back into the preview.

use unmei_engine::keiko::{Finding, Location};
use unmei_engine::runner::Wait;
use unmei_engine::{Pack, ScriptRunner, StateValue};

/// Move the runner past the park it waits on, taking the default picks and
/// the author's decision fallbacks (spec §9.1). Both walkers of the script use
/// it, so they stop for the same reasons. A taken choice returns its 1-based
/// option.
pub(crate) fn move_past(
    runner: &mut ScriptRunner,
    pack: &Pack,
    wait: &Wait,
    picks: &mut impl Iterator<Item = usize>,
) -> Result<Option<u32>, Refused> {
    let stops = |error| Refused::Stops(format!("the script stops: {error}"));
    match wait {
        Wait::Say { .. } => runner.advance_say().map(|()| None).map_err(stops),
        Wait::Choice { options } => {
            let index = picks.next().unwrap_or(1);
            let highest = options.len().min(MAX_PICK);
            if index < 1 || index > highest {
                return Err(Refused::Pick(format!(
                    "--pick {index} is outside 1..={highest}: the choice has {} options and a pick takes 1 to {MAX_PICK}",
                    options.len()
                )));
            }
            runner
                .choose(index - 1)
                .map(|()| Some(index as u32))
                .map_err(stops)
        }
        Wait::Decision {
            npc_id, question, ..
        } => {
            let landing = pack
                .npcs
                .get(npc_id)
                .and_then(|npc| npc.decisions.get(question))
                .map(|config| config.fallback.landing_key())
                .ok_or_else(|| {
                    Refused::Stops(format!(
                        "decision `{npc_id}.{question}` has no fallback to land"
                    ))
                })?;
            runner
                .resolve_decision(&landing)
                .map(|()| None)
                .map_err(stops)
        }
    }
}

/// Why the replay cannot move past a park.
pub(crate) enum Refused {
    /// A `--pick` the choice cannot take.
    Pick(String),
    /// The script itself stops.
    Stops(String),
}

impl Refused {
    pub(crate) fn message(self) -> String {
        match self {
            Refused::Pick(message) | Refused::Stops(message) => message,
        }
    }
}

/// The highest option a `pick` step can take (spec §6).
const MAX_PICK: usize = 9;

/// How many parks a walk may meet before the scene counts as never ending.
pub(crate) const MAX_PARKS: usize = 10_000;

pub(crate) fn reference(message: impl Into<String>) -> Finding {
    Finding::new(
        "preview",
        Location::File,
        unmei_engine::keiko::rules::CASE_REFERENCE,
        message,
    )
}

pub(crate) fn park_line(runner: &ScriptRunner) -> Option<u32> {
    let scene = runner.pack().scenes.get(runner.scene_id())?;
    let index = runner.pc().saturating_sub(1);
    let line = scene.source_line(index);
    (line > 0).then_some(line as u32)
}

/// A state value in the case's `state <key> = <value>` form.
pub(crate) fn state_text(value: &StateValue) -> String {
    match value {
        StateValue::Str(text) => {
            let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{escaped}\"")
        }
        StateValue::Num(number) => number.to_string(),
        StateValue::Bool(flag) => flag.to_string(),
    }
}
