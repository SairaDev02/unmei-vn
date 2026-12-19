//! The control-id table's app half: the one-to-one map between the engine's
//! stable role ids (spec §3.2) and the player's [`MenuFocus`], plus the
//! observation of the controls currently on screen.

use bevy::prelude::*;
use unmei_engine::save::Slot;

use super::observe::Control;
use crate::menu::{MenuAction, MenuFocus, MenuMode, MenuState, MenuView};
use crate::settings::AudioControl;

mod ids;
pub(crate) use ids::indexed;
pub use ids::{
    choice_id, focus_for_id, focus_ids, gallery_card_id, id_for_focus, timeline_card_id,
};

/// The current surface's control list (spec §3.2), in walk order. The
/// overlay's Settings, Gallery and Timeline views draw its top bar narrowed to
/// Save and Load, so their lists begin with those two; the title's doors draw
/// no top bar.
pub fn surface_ids(
    menu: &MenuState,
    gallery_entries: usize,
    timeline_entries: usize,
    choices: usize,
) -> Vec<String> {
    let mut ids = view_ids(menu, gallery_entries, timeline_entries, choices);
    let sub_view = matches!(
        menu.view,
        MenuView::Settings | MenuView::Gallery | MenuView::Timeline
    );
    let still = menu.view == MenuView::Gallery && menu.gallery_still;
    if menu.open && menu.confirm.is_none() && sub_view && !still && !menu.title_surface_up() {
        ids.splice(
            0..0,
            ["overlay.save-tab", "overlay.load-tab"].map(str::to_string),
        );
    }
    ids
}

/// The focus check (spec §4.3): a message naming the focus and the surface
/// when the surface lists controls and the focus names none of them.
///
/// The check runs only while a menu is open, so the play frame's own list —
/// the quick row and, at a choice, the options — is never judged by it.
pub fn hidden_focus(world: &World) -> Option<String> {
    let menu = world.get_resource::<MenuState>()?;
    let (gallery_entries, timeline_entries) = entry_counts(world);
    if !menu.open {
        return None;
    }
    let ids = surface_ids(menu, gallery_entries, timeline_entries, choice_count(world));
    if ids.is_empty() {
        return None;
    }
    let empty_grid = match menu.focus {
        MenuFocus::GalleryCard(_) => menu.view == MenuView::Gallery && gallery_entries == 0,
        MenuFocus::TimelineCard(_) => menu.view == MenuView::Timeline && timeline_entries == 0,
        _ => false,
    };
    if empty_grid {
        return None;
    }
    let focused = id_for_focus(menu.focus);
    if focused.as_ref().is_some_and(|id| ids.contains(id)) {
        return None;
    }
    let name = focused.unwrap_or_else(|| format!("{:?}", menu.focus));
    Some(format!(
        "the focus `{name}` is not on the {} surface's control list ({})",
        super::steps::surface_name(menu),
        ids.join(", ")
    ))
}

/// The current surface's control list, read from the world.
pub fn current_ids(world: &World) -> Vec<String> {
    let Some(menu) = world.get_resource::<MenuState>() else {
        return Vec::new();
    };
    let (gallery_entries, timeline_entries) = entry_counts(world);
    surface_ids(menu, gallery_entries, timeline_entries, choice_count(world))
}

fn choice_count(world: &World) -> usize {
    world
        .get_resource::<crate::Runtime>()
        .and_then(|runtime| match runtime.runner.wait() {
            Some(unmei_engine::runner::Wait::Choice { options }) => Some(options.len()),
            _ => None,
        })
        .unwrap_or(0)
}

fn entry_counts(world: &World) -> (usize, usize) {
    world
        .get_resource::<crate::Runtime>()
        .map(|runtime| {
            (
                runtime.runner.pack().gallery_entries().len(),
                runtime.runner.pack().timeline_entries().len(),
            )
        })
        .unwrap_or((0, 0))
}

/// A surface's own list, before the sub-views' narrowed top bar is added. For
/// the closed menu it is the play frame's list: the options while a choice is up,
/// then the six quick-row ids (`docs/keiko-spec.md` §3.2).
fn view_ids(
    menu: &MenuState,
    gallery_entries: usize,
    timeline_entries: usize,
    choices: usize,
) -> Vec<String> {
    if menu.confirm.is_some() {
        return vec!["confirm.yes".to_string(), "confirm.no".to_string()];
    }
    if !menu.open {
        let mut ids: Vec<String> = (0..choices).map(choice_id).collect();
        ids.extend(
            [
                "play.save",
                "play.load",
                "play.auto",
                "play.skip",
                "play.log",
                "play.menu",
            ]
            .into_iter()
            .map(str::to_string),
        );
        return ids;
    }
    match menu.view {
        MenuView::Title => [
            "title.continue",
            "title.new-game",
            "title.settings",
            "title.gallery",
            "title.quit",
        ]
        .into_iter()
        .map(str::to_string)
        .collect(),
        MenuView::Slots => {
            let mut ids: Vec<String> = [
                "overlay.save-tab",
                "overlay.load-tab",
                "contents.section.backlog",
                "overlay.slot.1",
                "overlay.slot.2",
                "overlay.slot.3",
                "overlay.slot.autosave",
                "overlay.resume",
                "overlay.settings",
                "overlay.gallery",
                "overlay.timeline",
            ]
            .into_iter()
            .map(str::to_string)
            .collect();
            if menu.legacy_importable {
                ids.push("overlay.legacy".to_string());
            }
            if crate::menu::exit_to_title_shown(menu) {
                ids.push("overlay.exit-to-title".to_string());
            }
            if let Some(picker) = &menu.picker {
                let _ = picker;
                ids.extend(
                    [
                        "legacy.target.1",
                        "legacy.target.2",
                        "legacy.target.3",
                        "legacy.cancel",
                    ]
                    .into_iter()
                    .map(str::to_string),
                );
            }
            ids
        }
        MenuView::Backlog => {
            let mut ids: Vec<String> = [
                "contents.section.backlog",
                "overlay.save-tab",
                "overlay.load-tab",
                "overlay.timeline",
                "overlay.gallery",
                "overlay.settings",
                "overlay.resume",
            ]
            .into_iter()
            .map(str::to_string)
            .collect();
            if crate::menu::exit_to_title_shown(menu) {
                ids.push("overlay.exit-to-title".to_string());
            }
            ids
        }
        MenuView::Settings => {
            let mut ids: Vec<String> = [
                "settings.master",
                "settings.music",
                "settings.sfx",
                "settings.mute",
                "settings.voice-blips",
                "settings.reset-audio",
                "settings.text-speed",
            ]
            .into_iter()
            .map(str::to_string)
            .collect();
            if menu.language_available {
                ids.push("settings.language".to_string());
            }
            ids.extend(
                [
                    "settings.auto",
                    "settings.fullscreen",
                    "settings.reduce-motion",
                    "settings.reset-play",
                    "settings.key",
                    "settings.copy-path",
                    "settings.clear-key",
                ]
                .into_iter()
                .map(str::to_string),
            );
            if menu.title_surface_up() {
                ids.push("settings.back".to_string());
            }
            if crate::menu::exit_to_title_shown(menu) {
                ids.push("overlay.exit-to-title".to_string());
            }
            ids
        }
        MenuView::Gallery => {
            if menu.gallery_still {
                return Vec::new();
            }
            let mut ids: Vec<String> = (0..gallery_entries).map(gallery_card_id).collect();
            ids.extend(foot_ids(menu));
            ids
        }
        MenuView::Timeline => {
            let mut ids: Vec<String> = (0..timeline_entries).map(timeline_card_id).collect();
            ids.extend(foot_ids(menu));
            ids
        }
    }
}

/// The page's foot, which every section sharing the page's column draws: the
/// Gallery's and the Timeline's walks end on it as the ledger's does
/// (`docs/title-and-menu.md` § Default look §4).
fn foot_ids(menu: &MenuState) -> Vec<String> {
    if menu.title_surface_up() {
        return Vec::new();
    }
    let mut ids = vec!["overlay.resume".to_string()];
    if crate::menu::exit_to_title_shown(menu) {
        ids.push("overlay.exit-to-title".to_string());
    }
    ids
}

/// Whether a control can be activated right now. A ledger row whose action is
/// disabled — an empty autosave in Save, an unreadable slot in Load — is drawn
/// muted and does nothing (`docs/title-and-menu.md` § Default look §4).
pub fn is_enabled(menu: &MenuState, id: &str, world: &World) -> bool {
    match id {
        "title.continue" => menu.continue_enabled,
        "overlay.legacy" => menu.legacy_importable,
        "settings.clear-key" => world
            .get_resource::<crate::credentials::CredentialsState>()
            .is_some_and(|state| !state.row.is_from_environment()),
        id if id.starts_with("overlay.slot.") || id == "overlay.legacy" => {
            let slot = match id {
                "overlay.slot.1" => Slot::Manual(1),
                "overlay.slot.2" => Slot::Manual(2),
                "overlay.slot.3" => Slot::Manual(3),
                "overlay.slot.autosave" => Slot::Autosave,
                _ => return true,
            };
            menu.slots
                .iter()
                .find(|info| info.slot == slot)
                .map(|info| crate::menu::card_action(info, menu.mode).action.is_some())
                .unwrap_or(false)
        }
        id if id.starts_with("timeline.card.") => {
            let Some(index) = indexed(id, "timeline.card.") else {
                return false;
            };
            let Some(runtime) = world.get_resource::<crate::Runtime>() else {
                return false;
            };
            let entries = runtime.runner.pack().timeline_entries();
            let Some(scene) = entries.get(index) else {
                return false;
            };
            world
                .get_resource::<crate::read_log::ReadLogState>()
                .is_some_and(|read_log| read_log.is_visited(scene))
        }
        _ => true,
    }
}

/// The action a control id carries; the one map a click or an observation
/// resolves an id through.
pub(super) fn action_for_id(id: &str) -> Option<MenuAction> {
    let action = match id {
        "title.continue" => MenuAction::Continue,
        "title.new-game" => MenuAction::NewGame,
        "title.settings" => MenuAction::OpenSettings,
        "title.gallery" => MenuAction::Gallery,
        "title.quit" => MenuAction::Quit,
        "play.save" => MenuAction::QuickSave,
        "play.load" => MenuAction::QuickLoad,
        "play.auto" => MenuAction::QuickAuto,
        "play.skip" => MenuAction::QuickSkip,
        "play.log" => MenuAction::QuickLog,
        "play.menu" => MenuAction::QuickMenu,
        "overlay.save-tab" => MenuAction::SetMode(MenuMode::Save),
        "overlay.load-tab" => MenuAction::SetMode(MenuMode::Load),
        "contents.section.backlog" => MenuAction::OpenBacklog,
        "overlay.slot.1" => MenuAction::Card(0),
        "overlay.slot.2" => MenuAction::Card(1),
        "overlay.slot.3" => MenuAction::Card(2),
        "overlay.slot.autosave" => MenuAction::Card(3),
        "overlay.resume" => MenuAction::Resume,
        "overlay.exit-to-title" => MenuAction::ExitToTitle,
        "overlay.settings" => MenuAction::OpenSettings,
        "overlay.gallery" => MenuAction::OpenGallery,
        "overlay.timeline" => MenuAction::OpenTimeline,
        "overlay.legacy" => MenuAction::LegacyImport,
        "legacy.target.1" => MenuAction::LegacyTarget(Slot::Manual(1)),
        "legacy.target.2" => MenuAction::LegacyTarget(Slot::Manual(2)),
        "legacy.target.3" => MenuAction::LegacyTarget(Slot::Manual(3)),
        "legacy.cancel" => MenuAction::LegacyCancel,
        "settings.back" => MenuAction::BackToSlots,
        "settings.master" => MenuAction::AudioSlider(AudioControl::Master),
        "settings.music" => MenuAction::AudioSlider(AudioControl::Music),
        "settings.sfx" => MenuAction::AudioSlider(AudioControl::Sfx),
        "settings.mute" => MenuAction::AudioMute,
        "settings.voice-blips" => MenuAction::VoiceBlips,
        "settings.reset-audio" => MenuAction::AudioReset,
        "settings.text-speed" => MenuAction::TextSpeed,
        "settings.language" => MenuAction::Language,
        "settings.auto" => MenuAction::PlayAuto,
        "settings.fullscreen" => MenuAction::PlayFullscreen,
        "settings.reduce-motion" => MenuAction::ReduceMotion,
        "settings.reset-play" => MenuAction::PlayReset,
        "settings.key" => MenuAction::KeyRow,
        "settings.copy-path" => MenuAction::CopyKeyPath,
        "settings.clear-key" => MenuAction::ClearKey,
        "confirm.yes" => MenuAction::ConfirmAccept,
        "confirm.no" => MenuAction::ConfirmCancel,
        id if id.starts_with("gallery.card.") => {
            MenuAction::GalleryCard(indexed(id, "gallery.card.")?)
        }
        id if id.starts_with("timeline.card.") => {
            MenuAction::TimelineCard(indexed(id, "timeline.card.")?)
        }
        id if id.starts_with("play.choice.") => MenuAction::Choice(indexed(id, "play.choice.")?),
        _ => return None,
    };
    Some(action)
}

/// Observe every control on the current surface, in walk order.
pub fn observe_controls(world: &mut World) -> Vec<Control> {
    let Some(menu) = world.get_resource::<MenuState>().cloned() else {
        return Vec::new();
    };
    let (gallery_entries, timeline_entries) = world
        .get_resource::<crate::Runtime>()
        .map(|runtime| {
            (
                runtime.runner.pack().gallery_entries().len(),
                runtime.runner.pack().timeline_entries().len(),
            )
        })
        .unwrap_or((0, 0));

    let ids = surface_ids(
        &menu,
        gallery_entries,
        timeline_entries,
        choice_count(world),
    );
    let labels = labels_by_action(world);
    let focused = id_for_focus(menu.focus);
    ids.iter()
        .filter_map(|id| {
            let action = action_for_id(id)?;
            let label = labels
                .iter()
                .find(|(candidate, _)| *candidate == action)
                .map(|(_, label)| label.clone())
                .unwrap_or_default();
            Some(Control {
                id: id.clone(),
                label,
                enabled: is_enabled(&menu, id, world),
                focused: focused.as_deref() == Some(id.as_str()),
            })
        })
        .collect()
}

/// Every `MenuAction` node's rendered label, collected from its text children.
fn labels_by_action(world: &mut World) -> Vec<(MenuAction, String)> {
    let mut query = world.query::<(&MenuAction, Entity)>();
    let nodes: Vec<(MenuAction, Entity)> = query
        .iter(world)
        .map(|(action, entity)| (*action, entity))
        .collect();
    nodes
        .into_iter()
        .map(|(action, entity)| (action, super::labels::node_label(world, entity)))
        .filter(|(_, label)| !label.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stage plugin spec §14 and §16 rule 19: Keiko addresses
    /// `settings.reduce-motion` through the Settings control list and its
    /// action.
    #[test]
    fn keiko_addresses_the_reduce_motion_control() {
        let mut menu = MenuState::default();
        menu.open = true;
        menu.view = MenuView::Settings;
        let ids = surface_ids(&menu, 0, 0, 0);
        let reduce = ids
            .iter()
            .position(|id| id == "settings.reduce-motion")
            .unwrap_or_else(|| panic!("the control is on the Settings list: {ids:?}"));
        assert_eq!(ids[reduce - 1], "settings.fullscreen");
        assert_eq!(ids[reduce + 1], "settings.reset-play");
        assert_eq!(
            action_for_id("settings.reduce-motion"),
            Some(MenuAction::ReduceMotion)
        );
        assert_eq!(
            focus_for_id("settings.reduce-motion"),
            Some(MenuFocus::ReduceMotion)
        );
    }
}
