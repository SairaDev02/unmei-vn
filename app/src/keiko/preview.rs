//! The shared replay: turn the preview's request into cases (spec §9.1, §9.2,
//! §12).
//!
//! A selector — `--scene` or `--at` — maps onto `start`/`state` headers, the
//! `advance`/`pick` steps that reach its parks, and one `frame` step per park.
//! Without a selector the request covers §9.2's fixture states instead, one
//! generated case each. The preview runs every generated case through the same
//! take engine a test uses, so there is one replay and it cannot drift.

mod run;
mod states;

pub use run::run;

use unmei_engine::keiko::{parse_case, Case, Finding, Location};
use unmei_engine::runner::Wait;
use unmei_engine::{Pack, ScriptRunner, StateValue};

/// The preview's request, after its own argument parsing.
#[derive(Debug, Clone, Default)]
pub struct PreviewRequest {
    /// The scene to start at.
    pub scene: Option<String>,
    /// `(scene, line)` to reach and frame.
    pub at: Option<(String, u32)>,
    /// `--state` overrides, merged over the pack's initial state.
    pub state: Vec<(String, StateValue)>,
    /// The 1-based option to take at each successive choice.
    pub picks: Vec<usize>,
}

/// Which of a scene's parks the request frames (spec §9.1).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Parks {
    /// The one park this line produces.
    One(u32),
    /// Every park the scene meets until the replay leaves it.
    All,
}

impl Parks {
    /// The line a request names, when it names one.
    fn target(self) -> Option<u32> {
        match self {
            Parks::One(line) => Some(line),
            Parks::All => None,
        }
    }

    /// The frame name's prefix: `at-<scene>-<line>` or `scene-<id>-<line>`.
    fn prefix(self) -> &'static str {
        match self {
            Parks::One(_) => "at",
            Parks::All => "scene",
        }
    }
}

/// What one preview request covers.
pub enum Plan {
    /// The one case a selector builds (spec §9.1).
    One(Case),
    /// Every §9.2 fixture state with its own case, when no selector is named.
    Slate(Vec<states::Fixture>),
}

/// Plan a request: a selector builds one case, and its absence asks for
/// §9.2's fixture states (spec §9.1, §9.2).
pub fn plan(pack: &Pack, request: &PreviewRequest) -> Result<Plan, Finding> {
    if request.scene.is_none() && request.at.is_none() {
        return Ok(Plan::Slate(states::slate(pack, request)));
    }
    Ok(Plan::One(build_case(pack, request)?))
}

/// Turn a request that names one line or scene into an ordinary case.
pub fn build_case(pack: &Pack, request: &PreviewRequest) -> Result<Case, Finding> {
    let scene = request
        .at
        .as_ref()
        .map(|(scene, _)| scene.clone())
        .or_else(|| request.scene.clone())
        .ok_or_else(|| reference("the preview needs --scene or --at"))?;
    if !pack.scenes.contains_key(&scene) {
        return Err(reference(format!("unknown scene `{scene}`")));
    }
    let parks = match &request.at {
        Some((_, line)) => Parks::One(*line),
        None => Parks::All,
    };
    let walk = walk(pack, &scene, parks, request)?;

    let mut text = String::from("keiko 1\n");
    for point in &walk.holds {
        text.push_str(&format!("fault decision-hold {point}\n"));
    }
    text.push_str(&format!("start {scene}\n"));
    for (key, value) in &request.state {
        text.push_str(&format!("state {key} = {}\n", state_text(value)));
    }
    for step in &walk.steps {
        text.push_str(step);
        text.push('\n');
    }
    parse_case("preview", &text)
}

/// The steps that reach a request's parks, and the decision holds its frames
/// need.
#[derive(Default)]
struct Walk {
    steps: Vec<String>,
    holds: Vec<String>,
}

/// Walk the scene from its top, framing each park the request covers, and stop
/// where it leaves the scene or the script ends.
fn walk(pack: &Pack, scene: &str, parks: Parks, request: &PreviewRequest) -> Result<Walk, Finding> {
    let mut runner = ScriptRunner::new(pack.clone());
    let mut state = pack.state.clone();
    // The overrides move the control flow the replay walks, so the generated
    // steps describe the path the take will really take (spec §13 rule 23).
    for (key, value) in &request.state {
        state.insert(key.clone(), value.clone());
    }
    runner
        .restore_position(scene.to_string(), 0, state, None)
        .map_err(|error| reference(format!("scene `{scene}` could not be started: {error}")))?;

    let mut walk = Walk::default();
    let mut picks = request.picks.iter().copied();
    let mut framed = false;
    let mut parks_met = 0usize;
    let stopped = |why: String| {
        let stopped = match parks.target() {
            Some(line) => format!("the replay stopped before line {line}: {why}"),
            None => format!("the replay stopped: {why}"),
        };
        Finding::new(
            "preview",
            Location::File,
            unmei_engine::keiko::rules::DEFENSIVE,
            stopped,
        )
    };
    for _ in 0..MAX_PARKS {
        // A cycle with no say-line, choice or decide stops the player with a
        // defensive failure (row 13). The replay must report why it stopped
        // rather than hand back a case that quietly ends short of the line.
        let outcome = runner.run().map_err(|error| stopped(error.to_string()))?;
        let Some(wait) = outcome.wait else {
            break;
        };
        // A jump into another scene ends this scene's parks (spec §9.1).
        if runner.scene_id() != scene {
            break;
        }
        let Some(line) = park_line(&runner) else {
            break;
        };
        parks_met += 1;
        let frame = parks.target().is_none_or(|target| target == line);
        if frame {
            walk.steps.push(format!(
                "frame {}-{}-{line}",
                parks.prefix(),
                super::render::sanitize(scene)
            ));
            if parks.target() == Some(line) {
                framed = true;
                break;
            }
        }
        if let Wait::Decision {
            npc_id, question, ..
        } = &wait
        {
            // A held decision is what makes a parked decision observable, so
            // a framed one declares the fault and releases it to move on.
            if frame {
                let point = format!("{npc_id}.{question}");
                if !walk.holds.contains(&point) {
                    walk.holds.push(point.clone());
                }
                walk.steps.push(format!("release-decision {point}"));
            }
        }
        let moved =
            move_past(&mut runner, pack, &wait, &mut picks).map_err(|refused| match refused {
                Refused::Pick(message) => reference(message),
                Refused::Stops(why) => stopped(why),
            })?;
        match moved {
            Some(index) => walk.steps.push(format!("pick {index}")),
            None if matches!(wait, Wait::Say { .. }) => walk.steps.push("advance".to_string()),
            None => {}
        }
    }
    if let Some(line) = parks.target() {
        if !framed {
            return Err(reference(format!(
                "the replay reaches no park at line {line} of scene `{scene}`"
            )));
        }
    }
    // A scene that never leaves is an authoring defect, and a case holding
    // 10 000 frames is not something a preview can render.
    if parks_met == MAX_PARKS {
        return Err(Finding::new(
            "preview",
            Location::File,
            unmei_engine::keiko::rules::DEFENSIVE,
            format!("scene `{scene}` did not end within {MAX_PARKS} parks"),
        ));
    }
    Ok(walk)
}

/// Move the runner past the park it waits on, taking the default picks and
/// the author's decision fallbacks (spec §9.1). Both walkers of the script use
/// it, so they stop for the same reasons. A taken choice returns its 1-based
/// option.
pub(super) fn move_past(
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
pub(super) enum Refused {
    /// A `--pick` the choice cannot take.
    Pick(String),
    /// The script itself stops.
    Stops(String),
}

impl Refused {
    pub(super) fn message(self) -> String {
        match self {
            Refused::Pick(message) | Refused::Stops(message) => message,
        }
    }
}

/// The highest option a `pick` step can take (spec §6).
const MAX_PICK: usize = 9;

/// How many parks a walk may meet before the scene counts as never ending.
const MAX_PARKS: usize = 10_000;

fn reference(message: impl Into<String>) -> Finding {
    Finding::new(
        "preview",
        Location::File,
        unmei_engine::keiko::rules::CASE_REFERENCE,
        message,
    )
}

fn park_line(runner: &ScriptRunner) -> Option<u32> {
    let scene = runner.pack().scenes.get(runner.scene_id())?;
    let index = runner.pc().saturating_sub(1);
    let line = scene.source_line(index);
    (line > 0).then_some(line as u32)
}

/// A state value in the case's `state <key> = <value>` form.
fn state_text(value: &StateValue) -> String {
    match value {
        StateValue::Str(text) => {
            // The case grammar's quoted token accepts exactly these two escapes.
            let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{escaped}\"")
        }
        StateValue::Num(number) => number.to_string(),
        StateValue::Bool(flag) => flag.to_string(),
    }
}

/// A `state` override parsed into the map's form.
pub fn parse_state(value: &str) -> Option<StateValue> {
    unmei_engine::keiko::parse_state_value(value)
}

#[cfg(test)]
mod tests;
