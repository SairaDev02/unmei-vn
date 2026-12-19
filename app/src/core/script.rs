//! Stepping the runner: the one script pipeline that carries a park to the next
//! wait, starts a decision request, and applies any held answer first.

use bevy::prelude::*;
use unmei_engine::runner::{StageCommand, Wait};

use super::decision::{apply_resolution, start_decision, DecisionStart};
use super::{DecisionChannel, HeldDecision, PendingDecision, SkipState};
use crate::failure::{Failure, FailureRow, Failures};
use crate::presentation::play::{BackgroundCue, StageFxCues};
use crate::read_log::ReadLogState;
use crate::session_lines;
use crate::slots::PendingAutosave;
use crate::{InterfaceEvent, Runtime};
use unmei_engine::stage::Stage;

use crate::backlog::BacklogState;

/// Apply one run's staging commands to the snapshot and hand the last `bg`
/// line's transition request and every `fx` cue to the play surface, with the
/// loaded stage's effects so the toggle kinds leave the ambient set and the
/// active look. `park_at_entry` resets the snapshot instead, so a load never
/// asks for a transition.
pub(crate) fn apply_staged(
    runtime: &mut Runtime,
    stage: &Stage,
    cue: &mut BackgroundCue,
    fx: Option<&mut StageFxCues>,
    staged: &[StageCommand],
) {
    runtime.staging.apply_with(stage, staged);
    cue.record(staged);
    if let Some(fx) = fx {
        fx.enqueue(staged);
    }
}

/// Step the runner until it parks, staging as it goes; if it parks on a decision,
/// start the (async) call or resolve the fallback when no resolver is configured.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_script(
    mut runtime: ResMut<Runtime>,
    channel: Res<DecisionChannel>,
    mut pending: ResMut<PendingDecision>,
    mut held: ResMut<HeldDecision>,
    mut autosave: ResMut<PendingAutosave>,
    mut read_log: ResMut<ReadLogState>,
    mut backlog: ResMut<BacklogState>,
    mut skip: ResMut<SkipState>,
    mut cue: ResMut<BackgroundCue>,
    mut fx: Option<ResMut<StageFxCues>>,
    stage: Option<Res<crate::core::StageLook>>,
    mut interface: MessageWriter<InterfaceEvent>,
    mut failures: Failures,
) {
    let reference = Stage::reference();
    let stage = stage.as_deref().map_or(&reference, |look| &look.0);
    // A held answer applies the moment the overlay closes; the runner then
    // continues to its next wait in this same call, before the autosave writes.
    if let Some(resolved) = held.0.take() {
        apply_resolution(
            &resolved,
            &mut runtime,
            &mut backlog,
            &mut autosave,
            &mut read_log,
            &mut failures.outlets(),
            &mut interface,
        );
        if failures.hold.0 {
            return;
        }
    }

    if pending.0.is_some() {
        return;
    }

    if runtime.runner.wait().is_none() {
        let outcome = match runtime.runner.run() {
            Ok(outcome) => outcome,
            // Row 13 — defensive: a wait-free cycle the loader cannot see.
            // `report_runner_call` engages the hold.
            Err(error) => {
                failures.report_runner_call(error);
                return;
            }
        };
        apply_staged(
            &mut runtime,
            stage,
            &mut cue,
            fx.as_deref_mut(),
            &outcome.staged,
        );
        // A `jump` that landed in a different scene file is an autosave write
        // point; the app has applied the staged commands, so the snapshot it
        // captures matches the screen.
        autosave.arm_if_crossed(&outcome);
        // A crossing is a read-log flush moment and a scene entry.
        if let Some(scene_id) = &outcome.entered_scene {
            read_log.request_flush();
            session_lines::entered_scene(scene_id);
        }
        // The force-advance exemption applies only when the advance itself
        // lands on a say-park. A choice, a decision or the end of the scene
        // passed no say-line, so the exemption is void and the next say-park
        // (a decision fallback's landing, say) marks normally — the exemption
        // attaches to the advance, not to everything that follows while the key
        // is held (`docs/runtime-hardening.md` § Text skip §8).
        if !matches!(&outcome.wait, Some(Wait::Say { .. })) {
            skip.clear_force_advance();
        }
        if outcome.wait.is_none() {
            // Row 22 is not a failure: no log, no Notice, no hold.
            failures.report(Failure::new(FailureRow::EndOfScript, ""));
            return;
        }
    }

    let Some(wait) = runtime.runner.wait().cloned() else {
        return;
    };
    if !matches!(wait, Wait::Decision { .. }) {
        return;
    }

    // A decision park is not a say-park: the seen toggle cannot pass it. It
    // ends here, before an offline author fallback resolves and runs to its
    // landing in this same frame, so the decision stop is never bypassed and
    // the lit label never shows a mode the next frame would refuse
    // (`docs/runtime-hardening.md` § Text skip §3). A *force* hold suspends the
    // seen toggle without changing it, so only the toggle is ended here, and
    // only when no hold is effective: a held `Ctrl` still waits at the park
    // and resumes while down.
    if !skip.is_force_active() {
        skip.end();
    }

    match start_decision(&channel, &runtime.runner, &wait) {
        Some(DecisionStart::Immediate(resolved)) => {
            apply_resolution(
                &resolved,
                &mut runtime,
                &mut backlog,
                &mut autosave,
                &mut read_log,
                &mut failures.outlets(),
                &mut interface,
            );
            if !failures.hold.0 {
                // Offline fallback lands in the same frame so the UI never
                // flashes an end-of-scene state between resolve and the park.
                let outcome = match runtime.runner.run() {
                    Ok(outcome) => outcome,
                    // Row 13 — defensive: the landing runs into a wait-free cycle.
                    Err(error) => {
                        failures.report_runner_call(error);
                        return;
                    }
                };
                apply_staged(
                    &mut runtime,
                    stage,
                    &mut cue,
                    fx.as_deref_mut(),
                    &outcome.staged,
                );
                // A fallback resolve writes no autosave of its own, but a
                // scene crossing it lands on still does.
                autosave.arm_if_crossed(&outcome);
                if let Some(scene_id) = &outcome.entered_scene {
                    read_log.request_flush();
                    session_lines::entered_scene(scene_id);
                }
            }
        }
        Some(DecisionStart::Task(task)) => pending.0 = Some(task),
        // Row 11 — defensive: the loader's validation makes it unreachable.
        // `report` engages the hold from the row's posture.
        None => failures.report(Failure::new(
            FailureRow::DecidePointMissing,
            "decide point has no matching NPC/question in the loaded pack",
        )),
    }
}
