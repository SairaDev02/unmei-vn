//! The live-session Backlog: the ordered history of say-lines, picked choices
//! and resolved decisions, stored on source keys, and its read-only input.
//!
//! The history is one app resource capped at 200 entries. It is appended by
//! the play path at park transitions and replacements, cleared only by a
//! successful position replacement, and never saved. [`render_entry_in`]
//! resolves entries through the active language and falls back to source text
//! when a translation is missing or stale.

use std::collections::{BTreeMap, HashMap};

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::input::ButtonInput;
use bevy::prelude::*;
use bevy::ui::ScrollPosition;
use unmei_engine::copy;
use unmei_engine::runner::Wait;
use unmei_engine::StateValue;

use crate::core::SkipState;
use crate::input::{app_input_ready, InputOwnership, InputQuarantine};
use crate::language::LanguageCatalog;
use crate::menu::{self, MenuState, MenuView};
use crate::Runtime;

/// The most entries the history keeps. Recording a 201st drops the oldest.
pub const MAX_BACKLOG_ENTRIES: usize = 200;

/// One recorded Backlog entry, stored on source keys.
#[derive(Debug, Clone, PartialEq)]
pub enum BacklogEntry {
    /// A parked say-line: its scene, raw speaker (`None` for narration),
    /// uninterpolated source template and the `{var}` values it referenced.
    Say {
        scene_id: String,
        speaker: Option<String>,
        source_template: String,
        captured_vars: BTreeMap<String, StateValue>,
    },
    /// A picked player choice: its scene and authored option text.
    Choice {
        scene_id: String,
        source_text: String,
    },
    /// A resolved decision: the NPC id.
    Decision { npc_id: String },
}

/// The rendered words of one Backlog entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderedEntry {
    Say {
        speaker: Option<String>,
        prose: String,
    },
    Choice {
        text: String,
    },
    Decision {
        npc: String,
    },
}

/// The live session's history, its observed park and a revision for rebuilds.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct BacklogState {
    /// The entries, oldest first.
    pub entries: Vec<BacklogEntry>,
    pub(crate) park: Option<(String, usize)>,
    pub(crate) revision: u64,
}

impl BacklogState {
    /// The entries, oldest first.
    pub fn entries(&self) -> &[BacklogEntry] {
        &self.entries
    }

    /// How many entries the history holds.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the history is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Append one entry, dropping the oldest past the cap.
    pub fn push(&mut self, entry: BacklogEntry) {
        if self.entries.len() >= MAX_BACKLOG_ENTRIES {
            self.entries.remove(0);
        }
        self.entries.push(entry);
        self.revision = self.revision.wrapping_add(1);
    }

    /// Clear the history and forget the observed park. Called only by a
    /// successful position replacement.
    pub(crate) fn on_position_replaced(&mut self) {
        self.entries.clear();
        self.park = None;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Forget the observed park when the play path leaves it.
    pub(crate) fn on_park_departure(&mut self) {
        self.park = None;
    }

    pub(crate) fn record_say(
        &mut self,
        scene_id: &str,
        speaker: Option<String>,
        source_template: &str,
        state: &HashMap<String, StateValue>,
    ) {
        self.push(BacklogEntry::Say {
            scene_id: scene_id.to_string(),
            speaker,
            source_template: source_template.to_string(),
            captured_vars: captured_vars(source_template, state),
        });
    }

    pub(crate) fn record_choice(&mut self, scene_id: &str, source_text: &str) {
        self.push(BacklogEntry::Choice {
            scene_id: scene_id.to_string(),
            source_text: source_text.to_string(),
        });
    }

    pub(crate) fn record_decision(&mut self, npc_id: &str) {
        self.push(BacklogEntry::Decision {
            npc_id: npc_id.to_string(),
        });
    }
}

fn referenced_vars(template: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = template;
    while let Some((_, after)) = rest.split_once('{') {
        let Some((name, tail)) = after.split_once('}') else {
            break;
        };
        if !names.contains(&name) {
            names.push(name);
        }
        rest = tail;
    }
    names
}

fn captured_vars(
    template: &str,
    state: &HashMap<String, StateValue>,
) -> BTreeMap<String, StateValue> {
    let mut captured = BTreeMap::new();
    for name in referenced_vars(template) {
        if let Some(value) = state.get(name) {
            captured.insert(name.to_string(), value.clone());
        }
    }
    captured
}

fn render_template(template: &str, captured: &BTreeMap<String, StateValue>) -> String {
    let owned: Vec<(&str, String)> = captured
        .iter()
        .map(|(name, value)| (name.as_str(), value.display()))
        .collect();
    let values: Vec<(&str, &str)> = owned
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    copy::fill(template, &values)
}

/// Render one recorded entry for the source language.
pub fn render_entry(entry: &BacklogEntry) -> RenderedEntry {
    match entry {
        BacklogEntry::Say {
            speaker,
            source_template,
            captured_vars,
            ..
        } => RenderedEntry::Say {
            speaker: speaker.clone(),
            prose: render_template(source_template, captured_vars),
        },
        BacklogEntry::Choice { source_text, .. } => RenderedEntry::Choice {
            text: source_text.clone(),
        },
        BacklogEntry::Decision { npc_id } => RenderedEntry::Decision {
            npc: npc_id.clone(),
        },
    }
}

pub fn render_entry_in(
    entry: &BacklogEntry,
    catalog: &LanguageCatalog,
    active: Option<&str>,
    pack: &unmei_engine::Pack,
) -> RenderedEntry {
    match entry {
        BacklogEntry::Say {
            scene_id,
            speaker,
            source_template,
            captured_vars,
        } => {
            let raw = speaker.as_deref().unwrap_or("Narrator");
            let state: HashMap<String, StateValue> = captured_vars
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect();
            let fallback = render_template(source_template, captured_vars);
            let prose = catalog.say_text(active, scene_id, raw, source_template, &state, &fallback);
            let speaker = speaker
                .as_deref()
                .map(|name| catalog.speaker_name(active, pack, name));
            RenderedEntry::Say { speaker, prose }
        }
        BacklogEntry::Choice {
            scene_id,
            source_text,
        } => RenderedEntry::Choice {
            text: catalog.choice_text(active, scene_id, source_text),
        },
        BacklogEntry::Decision { npc_id } => RenderedEntry::Decision {
            npc: catalog.speaker_name(active, pack, npc_id),
        },
    }
}

/// The live-session observer: records one entry when play first parks in a say
/// park, and marks the observed park for every other park.
pub(crate) fn observe_park(
    runtime: Option<Res<Runtime>>,
    menu: Res<MenuState>,
    mut backlog: ResMut<BacklogState>,
) {
    let Some(runtime) = runtime else {
        return;
    };
    if !menu::live_session(&menu) {
        return;
    }
    let park = (runtime.runner.scene_id().to_string(), runtime.runner.pc());
    if backlog.park.as_ref() == Some(&park) {
        return;
    }
    backlog.park = Some(park);
    if !matches!(runtime.runner.wait(), Some(Wait::Say { .. })) {
        return;
    }
    let Some((scene_id, speaker, template)) = runtime.runner.source_say_line() else {
        return;
    };
    let speaker = (speaker != "Narrator").then(|| speaker.to_string());
    backlog.record_say(scene_id, speaker, template, runtime.runner.state());
}

/// The play-frame doors (`L` and wheel-up) and the contents section's Backlog
/// view's read-only scrolling.
pub(crate) fn open_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut menu: ResMut<MenuState>,
    mut skip: ResMut<SkipState>,
    runtime: Option<Res<Runtime>>,
    mut wheel: Option<MessageReader<MouseWheel>>,
    ownership: Option<Res<InputOwnership>>,
    quarantine: Option<Res<InputQuarantine>>,
) {
    let mut wheel_up = false;
    if let Some(reader) = wheel.as_mut() {
        for event in reader.read() {
            let lines = match event.unit {
                MouseScrollUnit::Line => event.y,
                MouseScrollUnit::Pixel => event.y / 50.0,
            };
            if lines > 0.0 {
                wheel_up = true;
            }
        }
    }
    if !app_input_ready(ownership, quarantine) || runtime.is_none() {
        return;
    }
    if menu.open {
        return;
    }
    if keys.just_pressed(KeyCode::KeyL) || wheel_up {
        skip.end();
        menu::open_backlog(&mut menu);
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BacklogBody {
    pub anchored: bool,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BacklogEntryItem {
    pub index: usize,
}

fn entry_tops(entries: &Query<(&BacklogEntryItem, &ComputedNode)>) -> Vec<f32> {
    let mut heights: Vec<(usize, f32)> = entries
        .iter()
        .map(|(item, node)| (item.index, node.size().y * node.inverse_scale_factor()))
        .collect();
    heights.sort_by_key(|(index, _)| *index);
    let mut tops = Vec::with_capacity(heights.len());
    let mut top = 0.0;
    for (index, height) in heights {
        if index == tops.len() && height > 0.0 {
            tops.push(top);
            top += height;
        }
    }
    if !tops.is_empty() && top > 0.0 {
        tops.push(top);
    }
    tops
}

fn step_up(current: f32, tops: &[f32]) -> f32 {
    let mut target = 0.0;
    for top in tops {
        if *top < current - 0.5 {
            target = *top;
        } else {
            break;
        }
    }
    target
}

fn step_down(current: f32, tops: &[f32], max: f32) -> f32 {
    for top in tops {
        if *top > current + 0.5 {
            return top.min(max);
        }
    }
    max
}

/// The deep module's action for one scroll step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScrollIntent {
    Up(usize),
    Down(usize),
    PageUp,
    PageDown,
    Home,
    End,
}

fn scroll_target(intent: ScrollIntent, current: f32, viewport: f32, max: f32, tops: &[f32]) -> f32 {
    match intent {
        ScrollIntent::Home => 0.0,
        ScrollIntent::End => max,
        ScrollIntent::PageUp => (current - viewport).clamp(0.0, max),
        ScrollIntent::PageDown => (current + viewport).clamp(0.0, max),
        ScrollIntent::Up(count) => {
            let mut at = current;
            for _ in 0..count {
                at = step_up(at, tops);
            }
            at.clamp(0.0, max)
        }
        ScrollIntent::Down(count) => {
            let mut at = current;
            for _ in 0..count {
                at = step_down(at, tops, max);
            }
            at.clamp(0.0, max)
        }
    }
}

/// Read-only scrolling for the open Backlog section.
pub(crate) fn scroll_input(
    keys: Res<ButtonInput<KeyCode>>,
    menu: Res<MenuState>,
    mut bodies: Query<(&mut ScrollPosition, &BacklogBody, &ComputedNode)>,
    entries_query: Query<(&BacklogEntryItem, &ComputedNode)>,
    mut wheel: Option<MessageReader<MouseWheel>>,
    ownership: Option<Res<InputOwnership>>,
    quarantine: Option<Res<InputQuarantine>>,
) {
    let mut wheel_lines = 0.0_f32;
    if let Some(reader) = wheel.as_mut() {
        for event in reader.read() {
            wheel_lines += match event.unit {
                MouseScrollUnit::Line => event.y,
                MouseScrollUnit::Pixel => event.y / 50.0,
            };
        }
    }
    if !app_input_ready(ownership, quarantine)
        || !menu.open
        || menu.view != MenuView::Backlog
        || menu.confirm.is_some()
    {
        return;
    }
    let Ok((mut scroll, body, node)) = bodies.single_mut() else {
        return;
    };
    if !body.anchored {
        return;
    }
    let visible = node.size() * node.inverse_scale_factor();
    let content = node.content_size() * node.inverse_scale_factor();
    let max = (content.y - visible.y).max(0.0);
    let current = scroll.y.clamp(0.0, max);
    let tops = entry_tops(&entries_query);
    let intent = if keys.just_pressed(KeyCode::Home) {
        Some(ScrollIntent::Home)
    } else if keys.just_pressed(KeyCode::End) {
        Some(ScrollIntent::End)
    } else if keys.just_pressed(KeyCode::PageUp) {
        Some(ScrollIntent::PageUp)
    } else if keys.just_pressed(KeyCode::PageDown) {
        Some(ScrollIntent::PageDown)
    } else if keys.just_pressed(KeyCode::ArrowUp) {
        Some(ScrollIntent::Up(1))
    } else if keys.just_pressed(KeyCode::ArrowDown) {
        Some(ScrollIntent::Down(1))
    } else if wheel_lines > 0.0 {
        Some(ScrollIntent::Up(wheel_lines.ceil() as usize))
    } else if wheel_lines < 0.0 {
        Some(ScrollIntent::Down((-wheel_lines).ceil() as usize))
    } else {
        None
    };
    if let Some(intent) = intent {
        scroll.y = scroll_target(intent, current, visible.y.max(0.0), max, &tops);
    }
}

/// Anchor a freshly mounted Backlog body to the newest entry, once the layout
/// reports its content height.
pub(crate) fn anchor_scroll(
    mut bodies: Query<(&mut ScrollPosition, &mut BacklogBody, &ComputedNode)>,
) {
    for (mut scroll, mut body, node) in &mut bodies {
        if body.anchored {
            continue;
        }
        let scale = node.inverse_scale_factor();
        let size = node.size() * scale;
        let content = node.content_size() * scale;
        if size.y <= 0.0 && content.y <= 0.0 {
            continue;
        }
        scroll.y = (content.y - size.y).max(0.0);
        body.anchored = true;
    }
}
