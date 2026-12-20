//! The Settings view's controls: the live labels and bars its syncs repaint, and
//! what the app mounts into the plugin's tree because the format cannot carry it.
//!
//! A tree names no node but a slot, a control and a list, so the pieces a row
//! holds without a name — the track a slider is dragged against, the fill that
//! shows its value, and the words that change while the view stays open — are
//! spawned here into the nodes the renderer reports. A slot draws one string,
//! resolved once at spawn, so a value that moves is a node of the app's, marked
//! and repainted in place by [`sync_settings_labels`](super::sync_settings_labels)
//! rather than rebuilt (`docs/title-and-menu.md` § Type system §2/§4).

use bevy::prelude::*;
use unmei_engine::copy;
use unmei_engine::ui::{Node as PluginNode, NodeKind};

use super::super::render::tree::{slot_holder, slot_style, DrawnName, Rendered, SlotHolder};
use super::super::render::UiLook;
use super::super::style::{TextFaces, TEXT};
use crate::language::PackLanguages;
use crate::settings::{AudioControl, SettingsState, TrackControl};

/// One of the Settings view's live text labels: a slider's percentage, or the
/// mute row's state. Updated in place so the overlay tree is never rebuilt for a
/// value change (which would drop a button's `Interaction` state mid-drag).
#[derive(Component)]
pub(crate) struct SettingsLabel {
    pub(crate) kind: SettingsLabelKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsLabelKind {
    Percent(AudioControl),
    Mute,
    VoiceBlips,
    TextSpeed,
    Language,
    Auto,
    Fullscreen,
    ReduceMotion,
}

/// The filled portion of one control's track; its width is the control's
/// position on its own scale (percent, or ladder step).
#[derive(Component)]
pub(crate) struct SettingsBar {
    pub(crate) control: TrackControl,
}

/// A track node — the geometry a pointer drag maps against, so the fraction is
/// taken over the track rather than the whole row (label + track + value).
#[derive(Component)]
pub(crate) struct SettingsTrack {
    pub(crate) control: TrackControl,
}

/// The face every value the app draws itself uses: the format's `typography.value`
/// role at its own size, because a tree cannot show a string that changes while
/// the view is open.
const SETTINGS_VALUE_SIZE: f32 = 16.0;

/// The gap between a switch row's label and its value, as the hand-built row
/// spaced them before the tree drew the row.
const SETTINGS_SWITCH_GAP: f32 = 8.0;

/// The padding a row's overlaid control takes, and the centring that keeps its own
/// label on the row's line: a `slot` accepts neither property, so a tree that lays
/// a control over its row cannot say them (`docs/ui-plugin-format.md` § Nodes). The
/// numbers are the tree's own `row` component, and the audio rows need neither
/// because their labels are in-flow slots.
const SETTINGS_ROW_PAD_X: f32 = 12.0;
const SETTINGS_ROW_PAD_Y: f32 = 6.0;

/// Put a row's overlaid control on the row's line: the padding and centring its
/// own label needs, with the size and position the tree gave it.
fn shape_row_control(commands: &mut Commands, entity: Entity) {
    commands
        .entity(entity)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.padding = UiRect::axes(Val::Px(SETTINGS_ROW_PAD_X), Val::Px(SETTINGS_ROW_PAD_Y));
            node.align_items = AlignItems::Center;
        });
}

/// The copy key a slider row's label draws.
pub(super) fn audio_control_key(control: AudioControl) -> &'static str {
    match control {
        AudioControl::Master => "settings.control.master",
        AudioControl::Music => "settings.control.music",
        AudioControl::Sfx => "settings.control.sfx",
    }
}

fn copy_in(settings: &SettingsState, languages: Option<&PackLanguages>, id: &str) -> String {
    match languages {
        Some(languages) => {
            let active = languages
                .catalog
                .active_for(settings.settings.play.language.as_deref());
            languages.catalog.copy(active.as_deref(), id).to_string()
        }
        None => copy::text(id).to_string(),
    }
}

fn on_off_in(settings: &SettingsState, languages: Option<&PackLanguages>, value: bool) -> String {
    if value {
        copy_in(settings, languages, "settings.value.on")
    } else {
        copy_in(settings, languages, "settings.value.off")
    }
}

const TEXT_SPEED_KEYS: [&str; 5] = [
    "settings.text-speed.instant",
    "settings.text-speed.fast",
    "settings.text-speed.normal",
    "settings.text-speed.slow",
    "settings.text-speed.slowest",
];

pub(super) fn text_speed_key(step: usize) -> &'static str {
    TEXT_SPEED_KEYS[step.min(TEXT_SPEED_KEYS.len() - 1)]
}

/// The rendered value of one live Settings label, repainted in place by
/// [`sync_settings_labels`](super::sync_settings_labels). The spawned words
/// derive the same value; the switch states are the machine value alone, since
/// the row's sans label is a separate node (`docs/title-and-menu.md`
/// § Type system §2/§4).
pub(super) fn settings_label_text(
    kind: SettingsLabelKind,
    settings: &SettingsState,
    languages: Option<&PackLanguages>,
) -> String {
    match kind {
        SettingsLabelKind::Percent(control) => format!("{}%", settings.percent(control)),
        SettingsLabelKind::TextSpeed => copy_in(
            settings,
            languages,
            text_speed_key(settings.text_speed_step()),
        ),
        SettingsLabelKind::Language => match languages {
            Some(languages) => languages.catalog.label(settings.language()),
            None => unmei_engine::lang::DEFAULT_LANGUAGE.to_string(),
        },
        SettingsLabelKind::Mute => on_off_in(settings, languages, settings.muted()),
        SettingsLabelKind::VoiceBlips => on_off_in(settings, languages, settings.voice_blips()),
        SettingsLabelKind::Auto => on_off_in(settings, languages, settings.auto()),
        SettingsLabelKind::Fullscreen => on_off_in(settings, languages, settings.fullscreen()),
        SettingsLabelKind::ReduceMotion => on_off_in(settings, languages, settings.reduce_motion()),
    }
}

/// The colour a track's filled part draws: the token the plugin rings its
/// controls with. The format has no fill property, so a fill cannot take a
/// colour of its own (`docs/ui-plugin-format.md` § Known limits).
fn fill(look: &UiLook) -> Option<BackgroundColor> {
    look.color("focus").map(BackgroundColor)
}

/// The filled portion of one track: its width is the control's value on its own
/// scale, and it draws the look's fill tone where the look names one.
fn mount_bar(
    parent: &mut ChildSpawnerCommands,
    look: &UiLook,
    control: TrackControl,
    percent: u32,
) {
    let mut bar = parent.spawn((
        SettingsBar { control },
        Node {
            width: Val::Percent(percent as f32),
            height: Val::Percent(100.0),
            ..default()
        },
    ));
    if let Some(fill) = fill(look) {
        bar.insert(fill);
    }
}

/// Mount one audio row inside the tree's item: the track the pointer drags
/// against, its filled portion and the live percentage label. The row's own
/// slot, label, value and control are the tree's; only what a slot cannot carry
/// is the app's.
pub(super) fn mount_audio_row(
    parent: &mut ChildSpawnerCommands,
    look: &UiLook,
    spawned: &Rendered,
    item: &PluginNode,
    control: AudioControl,
    percent: u32,
) {
    let tracked = TrackControl::Audio(control);
    if let Some(track) = track_entity(spawned, item) {
        parent
            .commands()
            .entity(track)
            .insert(SettingsTrack { control: tracked })
            .with_children(|node| mount_bar(node, look, tracked, percent));
    }
    if let Some(value) = spawned.slots.get("settings.audio.value").copied() {
        parent.commands().entity(value).insert(SettingsLabel {
            kind: SettingsLabelKind::Percent(control),
        });
    }
}

/// Mount a switch row's live value beside the tree's own label: a slot draws one
/// string, so the value the toggle turns is the app's node.
pub(super) fn mount_switch(
    parent: &mut ChildSpawnerCommands,
    look: &UiLook,
    spawned: &Rendered,
    slot: &str,
    kind: SettingsLabelKind,
    value: bool,
    faces: &TextFaces,
) {
    let Some(control) = spawned.controls.get(slot).copied() else {
        return;
    };
    let words = if value {
        look.copy("settings.value.on")
    } else {
        look.copy("settings.value.off")
    }
    .to_string();
    shape_row_control(&mut parent.commands(), control);
    parent.commands().entity(control).with_children(|node| {
        node.spawn((
            SettingsLabel { kind },
            Text::new(words),
            faces.mono(SETTINGS_VALUE_SIZE),
            TextColor::from(slot_tone(spawned, slot)),
            Node {
                margin: UiRect::left(Val::Px(SETTINGS_SWITCH_GAP)),
                ..default()
            },
        ));
    });
}

pub(super) fn mount_language(
    parent: &mut ChildSpawnerCommands,
    look: &UiLook,
    spawned: &Rendered,
    faces: &TextFaces,
) {
    let Some(control) = spawned.controls.get("settings.language").copied() else {
        return;
    };
    shape_row_control(&mut parent.commands(), control);
    parent.commands().entity(control).with_children(|node| {
        node.spawn((
            SettingsLabel {
                kind: SettingsLabelKind::Language,
            },
            Text::new(look.language_label()),
            faces.mono(SETTINGS_VALUE_SIZE),
            TextColor::from(slot_tone(spawned, "settings.language")),
            Node {
                margin: UiRect::left(Val::Px(SETTINGS_SWITCH_GAP)),
                ..default()
            },
        ));
    });
}

/// Mount the stepped text-speed row's fill and current step beside the tree's
/// own label. The row's track box is the tree's, so its paint and size are the
/// plugin's; the fill is the app's, because the format has no fill property.
///
/// The control's words move into the row's label column, the box the tree
/// leaves for them, so a longer translation wraps inside the column and the row
/// grows to hold it, as an audio row's label does; the column keeps the width
/// the tree gave it and the track gives way instead. The words carry the
/// control's name, so the layout rules still judge the words the control draws.
pub(super) fn mount_text_speed(
    parent: &mut ChildSpawnerCommands,
    look: &UiLook,
    spawned: &Rendered,
    settings: Option<&SettingsState>,
    faces: &TextFaces,
) {
    let Some(SlotHolder { boxes, .. }) = slot_holder(spawned, "settings.text-speed") else {
        return;
    };
    if let Some(control) = spawned.controls.get("settings.text-speed").copied() {
        shape_row_control(&mut parent.commands(), control);
    }
    let (label_column, track, value) = match boxes[..] {
        [label, track, value] => (Some(label), track, value),
        [.., track, value] => (None, track, value),
        _ => return,
    };
    if let Some(label_column) = label_column {
        if let Some(words) = spawned.slots.get("settings.text-speed").copied() {
            parent.commands().entity(words).insert((
                ChildOf(label_column),
                DrawnName {
                    name: "settings.text-speed".to_string(),
                    control: false,
                },
            ));
        }
        parent
            .commands()
            .entity(label_column)
            .entry::<Node>()
            .and_modify(|mut node| node.flex_shrink = 0.0);
    }
    let percent = settings
        .map(|state| state.text_speed_percent())
        .unwrap_or(0);
    let name = settings
        .map(|state| {
            look.copy(text_speed_key(state.text_speed_step()))
                .to_string()
        })
        .unwrap_or_else(|| look.copy("settings.text-speed.instant").to_string());
    parent
        .commands()
        .entity(track)
        .insert(SettingsTrack {
            control: TrackControl::TextSpeed,
        })
        .with_children(|node| mount_bar(node, look, TrackControl::TextSpeed, percent));
    parent.commands().entity(value).with_children(|node| {
        node.spawn((
            SettingsLabel {
                kind: SettingsLabelKind::TextSpeed,
            },
            Text::new(name),
            faces.mono(SETTINGS_VALUE_SIZE),
            TextColor::from(slot_tone(spawned, "settings.text-speed")),
        ));
    });
}

/// The tone a value the app mounts takes: the tone the tree drew its control in,
/// which is the reference look's own when the plugin names the same colour. A
/// value beside the tree's label must follow the plugin's palette, or a light
/// mood draws the player's value in the reference look's off-white (spec §4,
/// "Engine text").
fn slot_tone(spawned: &Rendered, slot: &str) -> Color {
    slot_style(spawned, slot)
        .and_then(|style| style.text.color)
        .map(|tone| Color::srgba(tone.r, tone.g, tone.b, tone.a))
        .unwrap_or(TEXT)
}

/// The track the engine fills inside one audio row: the item's one box with no
/// children. The format gives no node a name, so the row's empty box is the
/// place the plugin leaves for the control's value, and the renderer's spawn
/// order — a node, then its children — is how its entity is read back.
fn track_entity(spawned: &Rendered, item: &PluginNode) -> Option<Entity> {
    let mut seen = 0;
    let index = empty_box(item, &mut seen)?;
    spawned.nodes.get(index).copied()
}

fn empty_box(node: &PluginNode, seen: &mut usize) -> Option<usize> {
    let here = *seen;
    *seen += 1;
    match &node.kind {
        NodeKind::Box(container) => {
            if container.children.is_empty() {
                return Some(here);
            }
            container
                .children
                .iter()
                .find_map(|child| empty_box(child, seen))
        }
        NodeKind::Slot(slot) => slot
            .children
            .iter()
            .find_map(|child| empty_box(child, seen)),
        NodeKind::List(list) => empty_box(&list.item, seen),
        _ => None,
    }
}
