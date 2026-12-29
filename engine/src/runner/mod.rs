//! Headless script runner: the runtime's script program counter, runtime-free.
//!
//! This is the pure core of the locked Bevy pattern: a script
//! ([`crate::content::Scene`] data) plus a `pc` index, stepped until it **parks**
//! on a say-line, a player `choice`, or a `decide` point. The Bevy runtime wraps
//! this in a resource; presentation consumes the returned [`RunOutcome`].
//!
//! Decisions are **not** called here — the runner parks on [`Wait::Decision`]
//! and the caller (the async decision layer, or a test's fake resolver) calls
//! [`ScriptRunner::resolve_decision`] with the chosen action id. That keeps the
//! runner synchronous, per the locked pattern.

mod state_values;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use crate::content::{Line, Pack, StateValue};
use crate::stage::Position;
use state_values::{condition_holds, interpolate};

/// Where the runner is parked, waiting for input or a decision answer.
///
/// Serialized into the save file: the wait is part of the saved position, so
/// restoring re-shows the same say/choice, or re-fires the same `decide` line.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Wait {
    Say {
        speaker: String,
        text: String,
    },
    Choice {
        /// (display text, target label), in script order.
        options: Vec<(String, String)>,
    },
    Decision {
        npc_id: String,
        question: String,
        prefix: String,
    },
}

/// A staging command the presentation layer applies (`bg`/`sprite`/…).
#[derive(Debug, Clone, PartialEq)]
pub enum StageCommand {
    Bg {
        id: String,
        transition: Option<String>,
    },
    Sprite {
        npc_id: String,
        pose: String,
        position: Option<Position>,
    },
    Hide(String),
    HideAll,
    /// A one-shot `fx` cue. It is never persistent staging: a save never
    /// replays it.
    Fx {
        name: String,
        args: Vec<String>,
    },
    Play(String),
    Stop(String),
}

/// What one [`ScriptRunner::run`] call did: staging effects since the last call,
/// the wait it parked on (`None` = end of script), and the scene it crossed into
/// (`None` unless a `jump` landed in a different scene file).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunOutcome {
    pub staged: Vec<StageCommand>,
    pub wait: Option<Wait>,
    /// The scene file a `jump` crossed into during this call. A local-label
    /// jump, a same-scene target (including the current scene's own id) and the
    /// initial run all leave it `None`.
    pub entered_scene: Option<String>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RunnerError {
    #[error("runner is not parked on the expected wait")]
    NotWaiting,
    #[error("choice index {index} is out of range (0..{len})")]
    BadChoice { index: usize, len: usize },
    #[error("decision action `{action}` has no label `{label}` in scene `{scene}`")]
    UnknownActionLabel {
        action: String,
        label: String,
        scene: String,
    },
    #[error("saved position names scene `{scene}`, which the loaded pack does not contain")]
    UnknownScene { scene: String },
    /// A `jump` in `scene` to `target` re-entered a position with the same
    /// state it had before, with no say-line, `choice` or `decide` in between:
    /// the script would loop forever. Pack load rejects a cycle with no `if`
    /// on it, so this is the cycle that is wait-free only on some state.
    #[error("`jump {target}` in scene `{scene}` closes a cycle that reaches no say-line, choice or decide")]
    WaitFreeCycle { scene: String, target: String },
    /// A decision landed on `label` in `scene` with the state it had at an
    /// earlier landing there, with no say-line or `choice` in between: the
    /// decide loop repeats forever. Pack load rejects a loop that every landing
    /// closes, so this is the loop the loader cannot see, or one a restored
    /// save entered.
    #[error("decision landing `{label}` in scene `{scene}` repeats with unchanged state and no say-line or choice in between")]
    RepeatedDecisionLanding { scene: String, label: String },
    /// A `decide` in `scene` would be the decision past `limit` in a row with
    /// no say-line or `choice` in between. The runner fails before it parks,
    /// so that decision is never asked.
    #[error(
        "scene `{scene}` chains more than {limit} decisions with no say-line or choice in between"
    )]
    DecisionChain { scene: String, limit: usize },
}

/// The most decisions [`ScriptRunner`] parks on in a row with no say-line or
/// `choice` in between; the next `decide` fails with
/// [`RunnerError::DecisionChain`]. A say-line, a `choice` or a restore starts
/// a new chain.
pub const DECISION_CHAIN_LIMIT: usize = 32;

type DecisionLanding = (String, usize, HashMap<String, StateValue>);

/// The runtime script program: a [`Pack`] plus the current scene, program
/// counter, flat state map, and current wait.
pub struct ScriptRunner {
    pack: Pack,
    scene_id: String,
    pc: usize,
    state: HashMap<String, StateValue>,
    wait: Option<Wait>,
    decision_landings: Vec<DecisionLanding>,
    chained_decisions: usize,
    chosen_scene: Option<String>,
}

impl ScriptRunner {
    /// Start at the manifest's entry scene with the pack's declared initial state.
    pub fn new(pack: Pack) -> Self {
        let scene_id = pack.manifest.entry.clone();
        let state = pack.state.clone();
        ScriptRunner {
            pack,
            scene_id,
            pc: 0,
            state,
            wait: None,
            decision_landings: Vec::new(),
            chained_decisions: 0,
            chosen_scene: None,
        }
    }

    pub fn pack(&self) -> &Pack {
        &self.pack
    }

    pub fn state(&self) -> &HashMap<String, StateValue> {
        &self.state
    }

    pub fn scene_id(&self) -> &str {
        &self.scene_id
    }

    /// Index into the current scene's `lines` of the next command to execute.
    pub fn pc(&self) -> usize {
        self.pc
    }

    pub fn wait(&self) -> Option<&Wait> {
        self.wait.as_ref()
    }

    /// The active say-line's authored source keys: scene id, raw speaker and
    /// uninterpolated source template.
    pub fn source_say_line(&self) -> Option<(&str, &str, &str)> {
        if !matches!(self.wait, Some(Wait::Say { .. })) {
            return None;
        }
        let index = self.pc.checked_sub(1)?;
        let line = self.pack.scenes.get(&self.scene_id)?.lines.get(index)?;
        match line {
            Line::Say { speaker, text } => Some((&self.scene_id, speaker, text)),
            _ => None,
        }
    }

    /// The active choice park's authored source options.
    pub fn source_choices(&self) -> Option<&[(String, String)]> {
        if !matches!(self.wait, Some(Wait::Choice { .. })) {
            return None;
        }
        let index = self.pc.checked_sub(1)?;
        let line = self.pack.scenes.get(&self.scene_id)?.lines.get(index)?;
        match line {
            Line::Choice(options) => Some(options.as_slice()),
            _ => None,
        }
    }

    /// The active choice park's authored option texts, in option order.
    pub fn source_choice_texts(&self) -> Option<Vec<String>> {
        self.source_choices()
            .map(|options| options.iter().map(|(text, _)| text.clone()).collect())
    }

    /// Overwrite the whole runtime position from a save file: state map, scene,
    /// pc, and the parked wait. This is the only writer of these fields outside
    /// [`run`](Self::run); it exists so the save/load seam ([`crate::save`])
    /// restores exactly what [`run`](Self::run) left behind.
    pub fn restore_position(
        &mut self,
        scene_id: String,
        pc: usize,
        state: HashMap<String, StateValue>,
        wait: Option<Wait>,
    ) -> Result<(), RunnerError> {
        if !self.pack.scenes.contains_key(&scene_id) {
            return Err(RunnerError::UnknownScene { scene: scene_id });
        }
        self.scene_id = scene_id;
        self.pc = pc;
        self.state = state;
        self.wait = wait;
        self.decision_landings.clear();
        self.chained_decisions = 0;
        self.chosen_scene = None;
        Ok(())
    }

    /// Apply commands until the script parks on a wait or ends. Non-parking
    /// commands (`set`, `label`, `jump`, staging) are applied in order and their
    /// staging effects returned. Already parked ⇒ returns the same wait.
    ///
    /// A run that would never park fails with [`RunnerError::WaitFreeCycle`]
    /// and discards its staging; the runner is left unparked at the repeated
    /// position, so only a restore moves it on. A `decide` past
    /// [`DECISION_CHAIN_LIMIT`] fails the same way with
    /// [`RunnerError::DecisionChain`], left unparked on that `decide`.
    pub fn run(&mut self) -> Result<RunOutcome, RunnerError> {
        let mut staged = Vec::new();
        if self.wait.is_some() {
            return Ok(RunOutcome {
                staged,
                wait: self.wait.clone(),
                entered_scene: None,
            });
        }
        let mut entered_scene = self.chosen_scene.take();
        // Every backward move is a `jump` (`if`/`else` only skip forward), and
        // state changes only by literal `set`, so the run is deterministic:
        // landing on the same position with the same state twice in one call
        // means it repeats forever. Each landing's states are kept to see that.
        let mut landings: HashMap<(String, usize), Vec<HashMap<String, StateValue>>> =
            HashMap::new();
        loop {
            let Some(line) = self
                .pack
                .scenes
                .get(&self.scene_id)
                .and_then(|scene| scene.lines.get(self.pc))
            else {
                return Ok(RunOutcome {
                    staged,
                    wait: None,
                    entered_scene,
                });
            };
            self.pc += 1;
            match line {
                Line::Say { speaker, text } => {
                    self.decision_landings.clear();
                    self.chained_decisions = 0;
                    let wait = Wait::Say {
                        speaker: speaker.clone(),
                        text: interpolate(text, &self.state),
                    };
                    self.wait = Some(wait.clone());
                    return Ok(RunOutcome {
                        staged,
                        wait: Some(wait),
                        entered_scene,
                    });
                }
                Line::Choice(options) => {
                    self.decision_landings.clear();
                    self.chained_decisions = 0;
                    let wait = Wait::Choice {
                        options: options.clone(),
                    };
                    self.wait = Some(wait.clone());
                    return Ok(RunOutcome {
                        staged,
                        wait: Some(wait),
                        entered_scene,
                    });
                }
                Line::Decide {
                    npc_id,
                    question,
                    prefix,
                } => {
                    if self.chained_decisions == DECISION_CHAIN_LIMIT {
                        self.pc -= 1;
                        return Err(RunnerError::DecisionChain {
                            scene: self.scene_id.clone(),
                            limit: DECISION_CHAIN_LIMIT,
                        });
                    }
                    self.chained_decisions += 1;
                    let wait = Wait::Decision {
                        npc_id: npc_id.clone(),
                        question: question.clone(),
                        prefix: prefix.clone(),
                    };
                    self.wait = Some(wait.clone());
                    return Ok(RunOutcome {
                        staged,
                        wait: Some(wait),
                        entered_scene,
                    });
                }
                Line::Set { name, value } => {
                    self.state.insert(name.clone(), value.clone().into());
                }
                Line::If {
                    condition,
                    else_index,
                    end_index,
                } => {
                    if !condition_holds(condition, &self.state) {
                        // Skip the then arm (and the else marker); resume after
                        // the block, or at the else arm's first line.
                        self.pc = match else_index {
                            Some(else_index) => else_index + 1,
                            None => end_index + 1,
                        };
                    }
                }
                Line::Else { end_index } => {
                    // Reached only after a taken then-arm: skip the else arm.
                    self.pc = end_index + 1;
                }
                Line::Label(_) => {}
                Line::Jump(target) => {
                    let from = self.scene_id.clone();
                    let target = target.clone();
                    if let Some(scene) = self.jump_to(&target) {
                        entered_scene = Some(scene);
                    }
                    let seen = landings
                        .entry((self.scene_id.clone(), self.pc))
                        .or_default();
                    if seen.contains(&self.state) {
                        return Err(RunnerError::WaitFreeCycle {
                            scene: from,
                            target,
                        });
                    }
                    seen.push(self.state.clone());
                }
                Line::Bg { id, transition } => staged.push(StageCommand::Bg {
                    id: id.clone(),
                    transition: transition.clone(),
                }),
                Line::Sprite {
                    npc_id,
                    pose,
                    position,
                } => staged.push(StageCommand::Sprite {
                    npc_id: npc_id.clone(),
                    pose: pose.clone(),
                    position: *position,
                }),
                Line::Hide(id) => staged.push(StageCommand::Hide(id.clone())),
                Line::HideAll => staged.push(StageCommand::HideAll),
                Line::Fx { name, args } => staged.push(StageCommand::Fx {
                    name: name.clone(),
                    args: args.clone(),
                }),
                Line::Play(id) => staged.push(StageCommand::Play(id.clone())),
                Line::Stop(id) => staged.push(StageCommand::Stop(id.clone())),
            }
        }
    }

    /// Clear a say-wait; the next [`run`](Self::run) continues past the line.
    pub fn advance_say(&mut self) -> Result<(), RunnerError> {
        if matches!(self.wait, Some(Wait::Say { .. })) {
            self.wait = None;
            Ok(())
        } else {
            Err(RunnerError::NotWaiting)
        }
    }

    /// Pick a `choice` option; its target resolves exactly like `jump` (local
    /// label first, then a scene file).
    pub fn choose(&mut self, index: usize) -> Result<(), RunnerError> {
        let target = match &self.wait {
            Some(Wait::Choice { options }) => {
                let Some((_, target)) = options.get(index) else {
                    return Err(RunnerError::BadChoice {
                        index,
                        len: options.len(),
                    });
                };
                target.clone()
            }
            _ => return Err(RunnerError::NotWaiting),
        };
        self.wait = None;
        self.chosen_scene = self.jump_to(&target);
        Ok(())
    }

    /// Land a decision point on `<prefix>.<action>` and clear the wait.
    ///
    /// The caller is expected to pass an action that survives validation
    /// (a criterion id, `none`, or the author fallback). A label miss is a
    /// programming error, not a player-facing surprise: pack load already
    /// enforces label closure for every criterion and the fallback.
    pub fn resolve_decision(&mut self, action: &str) -> Result<(), RunnerError> {
        let label = match &self.wait {
            Some(Wait::Decision { prefix, .. }) => format!("{prefix}.{action}"),
            _ => return Err(RunnerError::NotWaiting),
        };
        let idx = self
            .pack
            .scenes
            .get(&self.scene_id)
            .and_then(|s| s.labels.get(&label))
            .copied();
        match idx {
            Some(idx) => {
                let landed = self.decision_landings.iter().any(|(scene, pc, state)| {
                    *scene == self.scene_id && *pc == idx && *state == self.state
                });
                if landed {
                    return Err(RunnerError::RepeatedDecisionLanding {
                        scene: self.scene_id.clone(),
                        label,
                    });
                }
                self.decision_landings
                    .push((self.scene_id.clone(), idx, self.state.clone()));
                self.pc = idx;
                self.wait = None;
                Ok(())
            }
            None => Err(RunnerError::UnknownActionLabel {
                action: action.to_string(),
                label,
                scene: self.scene_id.clone(),
            }),
        }
    }

    /// The single transition rule (`docs/content-format.md` §5): local label
    /// first, then `scenes/<name>.unmei` from the top. Unknown targets fall
    /// through — pack load rejects them, so this is unreachable for valid packs.
    ///
    /// Returns `Some(scene)` only when the jump crossed into a **different**
    /// scene file; a local label, a same-scene target and the current scene's
    /// own id all return `None`.
    fn jump_to(&mut self, target: &str) -> Option<String> {
        let label = self
            .pack
            .scenes
            .get(&self.scene_id)
            .and_then(|s| s.labels.get(target))
            .copied();
        if let Some(idx) = label {
            self.pc = idx;
            None
        } else if self.pack.scenes.contains_key(target) {
            let crossed = target != self.scene_id;
            self.scene_id = target.to_string();
            self.pc = 0;
            crossed.then(|| target.to_string())
        } else {
            None
        }
    }
}
