//! The play frame drawn from the plugin's `play` surface: the dialogue box, the
//! name tab, the prose, the two markers, the choices, the quick row, the deciding
//! line and the end-of-scene line (Default look §1–§2, spec §11).
//!
//! The tree decides the look; this module decides what it says. Every frame it
//! reads the parked `Wait`, the reveal, the line the player just read, and the
//! auto and skip modes, and writes only what changed: the words, which slots have
//! anything to show, the option buttons, and the row's lit labels. Focus, keys
//! and walking stay the input code's, and a choice button carries its own index
//! for the click that picks it.
//!
//! The previous say-line is a presentation memory, not a script change: at a
//! choice-wait the box keeps it, fully revealed and without the advance mark, so
//! the options answer a question still on screen. A load clears the memory with
//! the rest of the replay caches, so a save restored onto a choice-wait shows an
//! empty box (§2).

use bevy::prelude::*;
use bevy::ui::Display;
use unmei_engine::runner::Wait;

use super::bind::{Choice, Frame};
use super::reveal::{displayed_say, line_speed, say_parts, TextReveal, NARRATOR};
use super::state::{AppliedUi, ChoiceButton, PlayInputs, SayMemory};
use crate::core::SkipState;
use crate::language::RenderedSay;
use crate::menu::MenuState;
use crate::presentation::render::numbered::numbered_item;
use crate::presentation::render::tree::EffectiveOpacity;
use crate::presentation::render::tree::Rendered;
use crate::presentation::render::{Bind, Surface, UiLook, UiStates};
use crate::presentation::style::TextFaces;
use crate::settings::SettingsState;
use crate::{Runtime, RuntimeConfig};
use unmei_engine::ui::SpeakerStyle;

/// The surface's id, as the plugin folder names it.
const SURFACE: &str = "play";

/// The quick row's six controls, in Default look §1's order.
const QUICK_ROW: [&str; 6] = [
    "play.save",
    "play.load",
    "play.auto",
    "play.skip",
    "play.log",
    "play.menu",
];

/// The play frame the renderer spawned, and what it currently shows.
#[derive(Resource, Default)]
pub(crate) struct PlayFrame {
    bound: Option<Rendered>,
    container: Option<Entity>,
    language: Option<String>,
    shown: PlayShown,
    applied_style: Option<SpeakerStyle>,
    options: Vec<Entity>,
    option_texts: Vec<String>,
    inputs: PlayInputs,
    reveal_incomplete: bool,
    shown_dirty: bool,
}

/// What the frame shows now: the whole of what the tree draws, so one answer
/// decides which slots have anything to show.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct PlayShown {
    pub(super) hidden: bool,
    pub(super) speaker: Option<String>,
    pub(super) prose: String,
    pub(super) advance: bool,
    pub(super) deciding: Option<String>,
    pub(super) scene_end: bool,
    pub(super) options: Vec<String>,
    pub(super) auto_lit: bool,
    pub(super) skip_lit: bool,
    pub(super) speaker_style: Option<SpeakerStyle>,
}

impl PlayFrame {
    /// The prose the player is reading, which the Keiko gate reports.
    pub(crate) fn prose(&self) -> Option<&str> {
        (!self.shown.prose.is_empty()).then_some(self.shown.prose.as_str())
    }

    /// The speaker the name tab shows, when the frame draws one.
    #[cfg(test)]
    pub(crate) fn speaker(&self) -> Option<&str> {
        self.shown.speaker.as_deref()
    }

    /// The frame's root node, so a test can read whether it is drawn.
    #[cfg(test)]
    pub(crate) fn root(&self) -> Option<Entity> {
        self.bound.as_ref().and_then(|bound| bound.root)
    }
}

/// Spawn the play frame once the look is in place. A failed pack never gets a
/// look, so its error screen draws with no frame behind it.
pub(crate) fn spawn_play_frame(
    mut commands: Commands,
    look: Option<Res<UiLook>>,
    faces: Option<Res<TextFaces>>,
    mut frame: ResMut<PlayFrame>,
) {
    let (Some(look), Some(faces)) = (look, faces) else {
        return;
    };
    let active = look.active_language();
    if frame.bound.is_some() && frame.language.as_deref() == active {
        return;
    }
    if let Some(container) = frame.container.take() {
        commands.entity(container).despawn();
    }
    frame.bound = None;
    frame.options.clear();
    frame.option_texts.clear();
    frame.applied_style = None;
    let shown = PlayShown {
        hidden: true,
        ..frame.shown.clone()
    };
    let bind = Frame { shown: &shown };
    let surface = Surface {
        look: &look,
        faces: &faces,
        bind: &bind,
    };
    let container = commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        })
        .id();
    let mut bound = None;
    commands.entity(container).with_children(|parent| {
        bound = surface.spawn(SURFACE, parent);
    });
    frame.bound = bound;
    frame.container = Some(container);
    frame.language = active.map(str::to_string);
    frame.shown = shown;
    frame.shown_dirty = true;
}

/// Read the parked wait into what the frame should show, arming the reveal on a
/// new park first so the prose starts empty. Runs before the writers, so they
/// all read one answer. The row's lit labels are Default look §1's mode
/// indicator: `Skip Tab` is lit whenever skip is effective, held `Ctrl`
/// included, and `Auto A` only while auto runs and skip does not. Any open menu
/// surface hides the frame: the title's surfaces because they draw their own
/// backdrop, and Default look §4's contents page because it is opaque and draws
/// no play frame behind it.
#[allow(
    clippy::too_many_arguments,
    reason = "the frame read takes the live state it compares: runtime, menu, settings, skip, look, config, reveal, applied bookkeeping, the frame and the cached speaker cast"
)]
pub(crate) fn read_play_frame(
    runtime: Option<Res<Runtime>>,
    cast: Option<Res<crate::core::CastIndex>>,
    menu: Option<Res<MenuState>>,
    settings_state: Option<Res<SettingsState>>,
    skip: Option<Res<SkipState>>,
    look: Option<Res<UiLook>>,
    config: Option<Res<RuntimeConfig>>,
    mut reveal: Option<ResMut<TextReveal>>,
    mut applied: ResMut<AppliedUi>,
    mut frame: ResMut<PlayFrame>,
) {
    let Some(runtime) = runtime.as_deref() else {
        return;
    };
    let wait = runtime.runner.wait();
    let styled = config.as_deref().is_none_or(|config| config.speaker_styles);
    let skip_on = skip.as_deref().is_some_and(SkipState::is_on);
    let hidden = menu.as_deref().is_some_and(|menu| menu.open);
    let auto_lit = !skip_on && settings_state.as_deref().is_some_and(SettingsState::auto);
    let speakers = crate::core::speakers(cast.as_deref(), runtime);
    let speed = line_speed(settings_state.as_deref(), look.as_deref(), wait, &speakers);
    if !applied.ready || applied.wait.as_ref() != wait {
        let Some(reveal) = reveal.as_deref_mut() else {
            return;
        };
        let armed = wait.cloned();
        reveal.arm(&armed, speed);
        applied.wait = armed;
        applied.ready = true;
    } else if reveal.as_deref().is_none() {
        return;
    }
    let changed = frame.inputs.changed(
        wait,
        look.as_deref(),
        runtime,
        hidden,
        skip_on,
        auto_lit,
        speed,
        styled,
    );
    if !changed && !frame.reveal_incomplete {
        return;
    }
    let Some(reveal) = reveal.as_deref() else {
        return;
    };
    let style = |speaker: &str| -> Option<SpeakerStyle> {
        let look = look.as_deref()?;
        if !styled {
            return None;
        }
        look.speaker_style(&speakers, speaker).cloned()
    };
    let pack = runtime.runner.pack();
    let catalog = look.as_deref().and_then(UiLook::catalog);
    let active = look.as_deref().and_then(UiLook::active_language);
    let mut shown = PlayShown::default();
    let mut reveal_incomplete = false;
    if hidden {
        shown.hidden = true;
    } else {
        match wait {
            Some(say @ Wait::Say { speaker, text }) => {
                let rendered =
                    displayed_say(look.as_deref(), runtime).unwrap_or_else(|| RenderedSay {
                        raw_speaker: speaker.clone(),
                        speaker_tab: (speaker != NARRATOR).then(|| speaker.clone()),
                        prose: text.clone(),
                    });
                let (tab, prose) = say_parts(say, &rendered, reveal, speed);
                let total = rendered.prose.chars().count();
                reveal_incomplete = reveal.is_current(say) && !reveal.is_complete_for(speed, total);
                shown.speaker = tab;
                shown.prose = prose;
                shown.advance = reveal.is_whole_for_text(say, speed, total);
                shown.speaker_style = style(&rendered.raw_speaker);
                let (scene_id, mem_speaker, source_template) =
                    runtime.runner.source_say_line().unwrap_or_else(|| {
                        (runtime.runner.scene_id(), speaker.as_str(), text.as_str())
                    });
                let state = runtime.runner.state();
                let same = applied.say.as_ref().is_some_and(|memory| {
                    memory.scene_id == scene_id
                        && memory.speaker == mem_speaker
                        && memory.source_template == source_template
                        && &memory.state == state
                        && memory.fallback == *text
                });
                if !same {
                    applied.say = Some(SayMemory {
                        scene_id: scene_id.to_string(),
                        speaker: mem_speaker.to_string(),
                        source_template: source_template.to_string(),
                        state: state.clone(),
                        fallback: text.clone(),
                    });
                }
            }
            Some(Wait::Choice { options }) => {
                shown.options = match (catalog, active) {
                    (Some(catalog), active) => catalog
                        .runner_choice_texts(active, &runtime.runner)
                        .unwrap_or_else(|| options.iter().map(|(text, _)| text.clone()).collect()),
                    _ => options.iter().map(|(text, _)| text.clone()).collect(),
                };
                if let Some(memory) = &applied.say {
                    let prose = match (catalog, active) {
                        (Some(catalog), active) => catalog.say_text(
                            active,
                            &memory.scene_id,
                            &memory.speaker,
                            &memory.source_template,
                            &memory.state,
                            &memory.fallback,
                        ),
                        _ => memory.fallback.clone(),
                    };
                    shown.prose = prose;
                    shown.speaker = (memory.speaker != NARRATOR).then(|| match (catalog, active) {
                        (Some(catalog), active) => {
                            catalog.speaker_name(active, pack, &memory.speaker)
                        }
                        _ => memory.speaker.clone(),
                    });
                    shown.speaker_style = style(&memory.speaker);
                }
            }
            Some(Wait::Decision { npc_id, .. }) => {
                shown.deciding = Some(match (catalog, active) {
                    (Some(catalog), active) => catalog.speaker_name(active, pack, npc_id),
                    _ => npc_id.clone(),
                });
            }
            None => shown.scene_end = true,
        }
    }
    shown.skip_lit = skip_on;
    shown.auto_lit = auto_lit;
    if frame.shown != shown {
        frame.shown = shown;
        frame.shown_dirty = true;
    }
    if frame.reveal_incomplete != reveal_incomplete {
        frame.reveal_incomplete = reveal_incomplete;
    }
}

/// Spawn, respawn or clear the option buttons, and keep the frame's own record.
/// A steady choice keeps the option the player walked to; the pick input alone
/// decides where focus goes (`choice_input`). The item's numbered control
/// covers the option, so the player's pointer reaches the control: it carries
/// the pick as well as the focus state.
pub(crate) fn sync_play_options(
    mut commands: Commands,
    look: Option<Res<UiLook>>,
    faces: Option<Res<TextFaces>>,
    mut frame: ResMut<PlayFrame>,
) {
    let (Some(look), Some(faces)) = (look, faces) else {
        return;
    };
    if frame.option_texts == frame.shown.options {
        return;
    }
    let want = frame.shown.options.clone();
    for entity in frame.options.drain(..) {
        commands.entity(entity).despawn();
    }
    frame.option_texts = want.clone();
    let Some(bound) = &frame.bound else {
        return;
    };
    let (Some(list), Some(item)) = (
        bound.lists.get("choices").copied(),
        bound.items.get("choices").cloned(),
    ) else {
        return;
    };
    let numbering = look.numbering();
    let surface = Surface {
        look: &look,
        faces: &faces,
        bind: &Frame {
            shown: &frame.shown,
        },
    };
    let options = want;
    let mut spawned = Vec::with_capacity(options.len());
    commands.entity(list).with_children(|parent| {
        for (index, text) in options.iter().enumerate() {
            let control = crate::keiko::controls::choice_id(index);
            let template = numbered_item(&item.node, "play.choice", &control);
            let rendered = surface.spawn_item(
                &template,
                parent,
                &Choice {
                    number: numbering.label(index + 1),
                    text,
                    index,
                    control: &control,
                },
                Some(&control),
                item.opacity,
            );
            if let Some(root) = rendered.root {
                parent
                    .commands()
                    .entity(root)
                    .insert((Button, ChoiceButton { index }));
                spawned.push(root);
            }
            if let Some(entity) = rendered.controls.get(&control) {
                parent
                    .commands()
                    .entity(*entity)
                    .insert(ChoiceButton { index });
            }
        }
    });
    frame.options = spawned;
}

/// Write the words and the slots' visibility when the frame's answer changed,
/// and the row's lit state, which the renderer's state pass repaints in the
/// same frame.
#[allow(
    clippy::too_many_arguments,
    reason = "one frame sync reads the look, the spawned tree, its text and state slots in one pass"
)]
pub(crate) fn sync_play_frame(
    mut commands: Commands,
    look: Option<Res<UiLook>>,
    faces: Option<Res<TextFaces>>,
    mut frame: ResMut<PlayFrame>,
    opacities: Query<&EffectiveOpacity>,
    mut nodes: Query<&mut Node>,
    mut texts: Query<&mut Text>,
    mut states: Query<&mut UiStates>,
) {
    let Some(look) = look else {
        return;
    };
    if frame.applied_style.as_ref() != frame.shown.speaker_style.as_ref() {
        if let (Some(faces), Some(bound)) = (faces.as_deref(), frame.bound.as_ref()) {
            crate::presentation::render::speaker::apply(
                &mut commands,
                &look,
                faces,
                bound,
                &opacities,
                frame.shown.speaker_style.as_ref(),
            );
        }
        frame.applied_style = frame.shown.speaker_style.clone();
    }
    if !frame.shown_dirty {
        return;
    }
    let hidden = frame.shown.hidden;
    if let Some(bound) = frame.bound.as_ref() {
        let bind = Frame {
            shown: &frame.shown,
        };
        for (name, words) in [
            ("prose", bind.words("prose")),
            ("speaker", bind.words("speaker")),
            ("deciding", bind.words("deciding")),
            ("scene-end", bind.words("scene-end")),
        ] {
            let Some(entity) = bound.slots.get(name) else {
                continue;
            };
            let Some(words) = words else {
                continue;
            };
            let want = look.words(&words);
            if let Ok(mut text) = texts.get_mut(*entity) {
                if text.0 != want {
                    text.0 = want;
                }
            }
        }
        crate::presentation::render::tree::sync_visibility_with_root(
            &mut nodes,
            bound,
            &bind,
            Some(!hidden),
        );
        for name in QUICK_ROW {
            let lit = bind.state(name).lit;
            for entity in [bound.controls.get(name), bound.slots.get(name)]
                .into_iter()
                .flatten()
            {
                if let Ok(mut drawn) = states.get_mut(*entity) {
                    if drawn.lit != lit {
                        drawn.lit = lit;
                    }
                }
            }
        }
        if let Some(root) = bound.root {
            if let Ok(mut container) = nodes.get_mut(root) {
                let want = if hidden { Display::None } else { Display::Flex };
                if container.display != want {
                    container.display = want;
                }
            }
        }
    }
    frame.shown_dirty = false;
}
