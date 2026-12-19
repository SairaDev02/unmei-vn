//! The one-to-one map between the engine's control ids and the player's
//! [`MenuFocus`]: the fixed table, the indexed families and the two lookups.

#[cfg(test)]
use unmei_engine::keiko::CONTROL_IDS;

use crate::menu::MenuFocus;

/// Every `MenuFocus` the §3.2 table names, with its id. The one map: a control
/// added later adds a row here and an id in the engine's table.
pub fn focus_ids() -> Vec<(MenuFocus, &'static str)> {
    vec![
        (MenuFocus::TitleContinue, "title.continue"),
        (MenuFocus::TitleNewGame, "title.new-game"),
        (MenuFocus::TitleSettings, "title.settings"),
        (MenuFocus::TitleGallery, "title.gallery"),
        (MenuFocus::TitleQuit, "title.quit"),
        (MenuFocus::SaveTab, "overlay.save-tab"),
        (MenuFocus::LoadTab, "overlay.load-tab"),
        (MenuFocus::Card(0), "overlay.slot.1"),
        (MenuFocus::Card(1), "overlay.slot.2"),
        (MenuFocus::Card(2), "overlay.slot.3"),
        (MenuFocus::Card(3), "overlay.slot.autosave"),
        (MenuFocus::Resume, "overlay.resume"),
        (MenuFocus::ExitToTitle, "overlay.exit-to-title"),
        (MenuFocus::SettingsButton, "overlay.settings"),
        (MenuFocus::GalleryButton, "overlay.gallery"),
        (MenuFocus::TimelineButton, "overlay.timeline"),
        (MenuFocus::BacklogButton, "contents.section.backlog"),
        (MenuFocus::LegacyCard, "overlay.legacy"),
        (MenuFocus::LegacyTarget(0), "legacy.target.1"),
        (MenuFocus::LegacyTarget(1), "legacy.target.2"),
        (MenuFocus::LegacyTarget(2), "legacy.target.3"),
        (MenuFocus::LegacyCancel, "legacy.cancel"),
        (MenuFocus::SettingsBack, "settings.back"),
        (MenuFocus::AudioMaster, "settings.master"),
        (MenuFocus::AudioMusic, "settings.music"),
        (MenuFocus::AudioSfx, "settings.sfx"),
        (MenuFocus::AudioMute, "settings.mute"),
        (MenuFocus::VoiceBlips, "settings.voice-blips"),
        (MenuFocus::AudioReset, "settings.reset-audio"),
        (MenuFocus::TextSpeed, "settings.text-speed"),
        (MenuFocus::Language, "settings.language"),
        (MenuFocus::PlayAuto, "settings.auto"),
        (MenuFocus::PlayFullscreen, "settings.fullscreen"),
        (MenuFocus::ReduceMotion, "settings.reduce-motion"),
        (MenuFocus::PlayReset, "settings.reset-play"),
        (MenuFocus::KeyRow, "settings.key"),
        (MenuFocus::CopyKeyPath, "settings.copy-path"),
        (MenuFocus::ClearKey, "settings.clear-key"),
        (MenuFocus::ConfirmYes, "confirm.yes"),
        (MenuFocus::ConfirmNo, "confirm.no"),
        (MenuFocus::QuickSave, "play.save"),
        (MenuFocus::QuickLoad, "play.load"),
        (MenuFocus::QuickAuto, "play.auto"),
        (MenuFocus::QuickSkip, "play.skip"),
        (MenuFocus::QuickLog, "play.log"),
        (MenuFocus::QuickMenu, "play.menu"),
    ]
}

/// The id a focus target carries, when the table names it.
pub fn id_for_focus(focus: MenuFocus) -> Option<String> {
    match focus {
        MenuFocus::GalleryCard(index) => return Some(gallery_card_id(index)),
        MenuFocus::TimelineCard(index) => return Some(timeline_card_id(index)),
        MenuFocus::Choice(index) => return Some(choice_id(index)),
        _ => {}
    }
    focus_ids()
        .into_iter()
        .find(|(candidate, _)| *candidate == focus)
        .map(|(_, id)| id.to_string())
}

/// A gallery card's id, 1-based in order.
pub fn gallery_card_id(index: usize) -> String {
    format!("gallery.card.{}", index + 1)
}

/// A timeline card's id, 1-based in order.
pub fn timeline_card_id(index: usize) -> String {
    format!("timeline.card.{}", index + 1)
}

/// A play option's id, 1-based in option order.
pub fn choice_id(index: usize) -> String {
    format!("play.choice.{}", index + 1)
}

/// The focus target an id names: the reverse map, and the indexed families.
pub fn focus_for_id(id: &str) -> Option<MenuFocus> {
    if let Some(index) = indexed(id, "gallery.card.") {
        return Some(MenuFocus::GalleryCard(index));
    }
    if let Some(index) = indexed(id, "timeline.card.") {
        return Some(MenuFocus::TimelineCard(index));
    }
    if let Some(index) = indexed(id, "play.choice.") {
        return Some(MenuFocus::Choice(index));
    }
    focus_ids()
        .into_iter()
        .find(|(_, candidate)| *candidate == id)
        .map(|(focus, _)| focus)
}

pub(crate) fn indexed(id: &str, family: &str) -> Option<usize> {
    let rest = id.strip_prefix(family)?;
    let number: usize = rest.parse().ok()?;
    number.checked_sub(1)
}

/// Every id in the engine's table maps to a focus target and back.
#[cfg(test)]
pub fn the_table_is_one_to_one() -> Result<(), String> {
    let mut fixed: Vec<&str> = Vec::new();
    for (focus, id) in focus_ids() {
        if focus_for_id(id) != Some(focus) {
            return Err(format!("`{id}` does not map back to its focus target"));
        }
        fixed.push(id);
    }
    for id in CONTROL_IDS {
        if id.starts_with("gallery.card.")
            || id.starts_with("timeline.card.")
            || id.starts_with("play.choice.")
        {
            continue;
        }
        if !fixed.contains(id) {
            return Err(format!("control id `{id}` has no focus target"));
        }
    }
    for (focus, id) in focus_ids() {
        if matches!(
            focus,
            MenuFocus::GalleryCard(_) | MenuFocus::TimelineCard(_) | MenuFocus::Choice(_)
        ) {
            continue;
        }
        if !CONTROL_IDS.contains(&id) {
            return Err(format!("`{id}` is not in the engine's control table"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use crate::menu::MenuFocus;

    /// Rule 10: the id table maps every fixed control to one focus and back,
    /// and every id is in the engine's table.
    #[test]
    fn the_control_id_table_is_one_to_one() {
        super::the_table_is_one_to_one().unwrap();
    }

    /// The indexed families are bounded only by what a pack declares, so their
    /// ids must stay distinct and round-trip past any fixed pool.
    #[test]
    fn indexed_control_ids_stay_distinct_and_round_trip() {
        assert_ids_unique(40, super::gallery_card_id, MenuFocus::GalleryCard);
        assert_ids_unique(40, super::timeline_card_id, MenuFocus::TimelineCard);
        assert_ids_unique(40, super::choice_id, MenuFocus::Choice);
    }

    fn assert_ids_unique(
        count: usize,
        id_of: fn(usize) -> String,
        focus_of: fn(usize) -> MenuFocus,
    ) {
        let ids: Vec<String> = (0..count).map(id_of).collect();
        let distinct: HashSet<&str> = ids.iter().map(String::as_str).collect();
        assert_eq!(distinct.len(), ids.len(), "duplicate ids: {ids:?}");

        for (index, id) in ids.iter().enumerate() {
            assert_eq!(
                super::focus_for_id(id),
                Some(focus_of(index)),
                "{id} did not round-trip"
            );
        }
    }
}
