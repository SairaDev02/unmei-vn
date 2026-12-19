//! Judge §12's fixture states with §9's rules, through the same state planner
//! and take runner the preview uses (ui-plugin spec §9, §10, §12, §24).
//!
//! The check judges the whole slate; the boot judges the states it builds at
//! launch. Both call [`findings`], so the rules, the app they lay out and the
//! way a state is reached cannot drift between them.

use std::path::Path;

use unmei_engine::keiko::rules as keiko_rules;
use unmei_engine::{Finding, Pack};

use crate::keiko::take;
use crate::states::{Fixture, Outcome};

/// The layout findings of every fixture given, deduplicated: the same surface
/// judges the same in several states, so a repeated finding is one problem.
pub(crate) fn findings(pack_root: &Path, pack: &Pack, fixtures: Vec<Fixture>) -> Vec<Finding> {
    judge_states(pack_root, pack, fixtures).0
}

/// The rule findings of every state, with the surfaces those states laid out:
/// the reference look's test reads the second half to prove every one of its
/// trees was judged, not only the nine a demo playthrough reaches.
pub(crate) fn judge_states(
    pack_root: &Path,
    pack: &Pack,
    fixtures: Vec<Fixture>,
) -> (Vec<Finding>, Vec<crate::layout::snapshot::LaidOut>) {
    let mut out = Vec::new();
    let mut laid = Vec::new();
    let mut session = take::Session::new();
    for (index, fixture) in fixtures.into_iter().enumerate() {
        let Fixture {
            name,
            outcome,
            speaker,
            stage_background,
            stage_positions: _,
        } = fixture;
        match outcome {
            Outcome::Unreachable(_) => {}
            Outcome::Case(case) => {
                let case = without_frames(&case);
                let result = session.run(take::TakeRequest {
                    case: &case,
                    case_file: format!("states/{name}.keiko"),
                    original_pack: pack_root,
                    pack,
                    take_index: index + 1,
                    keep: false,
                    live: None,
                    frames: None,
                    draw: false,
                    reference_look: false,
                    layout: true,
                    sample: speaker.clone(),
                    stage_background: stage_background.clone(),
                    stage_positions: None,
                });
                match result.outcome {
                    Ok(()) => {
                        match &speaker {
                            Some(sample) => {
                                for surface in result
                                    .surfaces
                                    .iter()
                                    .filter(|surface| surface.surface == "play")
                                {
                                    crate::layout::rules::speaker(surface, &sample.key, &mut out);
                                }
                            }
                            None => out.extend(crate::layout::findings(&result.surfaces)),
                        }
                        laid.extend(result.surfaces);
                    }
                    Err(finding) if unreached(&finding) => {}
                    Err(finding) => out.push(named(&name, finding)),
                }
            }
        }
    }
    (dedupe(out), laid)
}

/// The same finding repeated by several states is one finding: the state a name
/// is drawn in can move it a few pixels (the title's Settings door and the
/// contents page are two mountings of one body), and an author has one defect to
/// fix, not one per state.
fn dedupe(mut findings: Vec<Finding>) -> Vec<Finding> {
    findings.sort_by(|one, two| {
        (&one.file, one.path.to_string(), &one.rule).cmp(&(
            &two.file,
            two.path.to_string(),
            &two.rule,
        ))
    });
    findings
        .dedup_by(|one, two| one.file == two.file && one.path == two.path && one.rule == two.rule);
    findings
}

/// The case with its `frame` steps dropped. A state's case frames itself so the
/// preview writes that PNG; a layout take has no renderer and needs no picture,
/// and the state is already reached by the steps that lead to it.
fn without_frames(case: &unmei_engine::keiko::Case) -> unmei_engine::keiko::Case {
    unmei_engine::keiko::Case {
        headers: case.headers.clone(),
        steps: case
            .steps
            .iter()
            .filter(|line| !matches!(line.step, unmei_engine::keiko::Step::Frame(_)))
            .cloned()
            .collect(),
    }
}

/// A take's failure, named for the state whose take it was.
fn named(name: &str, mut finding: Finding) -> Finding {
    finding.message = format!("{name}: {}", finding.message);
    finding
}

/// Whether a take failed because a step could not reach its target, which for
/// the state slate is a state the pack cannot set up (spec §12).
fn unreached(finding: &Finding) -> bool {
    finding.rule == keiko_rules::STEP_NO_TARGET || finding.rule == keiko_rules::STEP_DISABLED
}
