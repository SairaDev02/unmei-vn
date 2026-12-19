//! The contextual card model: what `list_slots` implies for one slot, in the
//! player's words, and the legacy picker's target rows.

use unmei_engine::copy;
use unmei_engine::save::{Slot, SlotInfo, SlotStatus};

use super::state::{MenuMode, MenuState};

pub type CopyFn<'a> = &'a dyn Fn(&str) -> String;

fn builtin_copy(id: &str) -> String {
    copy::text(id).to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotAction {
    Write,
    Load,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardAction {
    pub label: String,
    pub enabled: bool,
    pub danger: bool,
    pub action: Option<SlotAction>,
}

impl CardAction {
    fn new(label: String, enabled: bool, danger: bool, action: Option<SlotAction>) -> Self {
        CardAction {
            label,
            enabled,
            danger,
            action,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardModel {
    pub slot: Slot,
    pub label: String,
    pub kind: String,
    pub status: String,
    pub detail: String,
    pub saved_at: String,
    pub action: CardAction,
}

fn slot_label_key(slot: Slot) -> &'static str {
    match slot {
        Slot::Manual(1) => "contents.slot.1",
        Slot::Manual(2) => "contents.slot.2",
        Slot::Manual(3) => "contents.slot.3",
        Slot::Autosave => "contents.slot.autosave",
        Slot::Manual(_) => "contents.slot.manual",
    }
}

pub fn slot_label(slot: Slot) -> &'static str {
    copy::text(slot_label_key(slot))
}

pub fn slot_label_in(slot: Slot, copy: CopyFn<'_>) -> String {
    copy(slot_label_key(slot))
}

fn slot_kind_key(slot: Slot) -> &'static str {
    match slot {
        Slot::Manual(_) => "contents.slot.kind.manual",
        Slot::Autosave => "contents.slot.kind.autosave",
    }
}

fn status_label_key(status: &SlotStatus) -> &'static str {
    match status {
        SlotStatus::Empty => "contents.slot.status.empty",
        SlotStatus::Ok { .. } => "contents.slot.status.ok",
        SlotStatus::Unreadable { .. } => "contents.slot.status.unreadable",
    }
}

fn status_detail(status: &SlotStatus, copy: CopyFn<'_>) -> String {
    match status {
        SlotStatus::Empty => copy("contents.slot.none"),
        SlotStatus::Ok { scene_id, .. } => scene_id.clone(),
        SlotStatus::Unreadable { reason } => reason.clone(),
    }
}

pub fn slot_index(slot: Slot) -> usize {
    match slot {
        Slot::Manual(1) => 0,
        Slot::Manual(2) => 1,
        Slot::Manual(3) => 2,
        Slot::Autosave => 3,
        Slot::Manual(_) => 0,
    }
}

pub fn format_saved_at(saved_at: Option<u64>) -> String {
    format_saved_at_in(saved_at, &builtin_copy)
}

pub(crate) fn format_saved_at_in(saved_at: Option<u64>, copy: CopyFn<'_>) -> String {
    let Some(seconds) = saved_at else {
        return copy("contents.slot.none");
    };
    let formatted = jiff::Timestamp::from_second(seconds as i64)
        .ok()
        .map(|timestamp| timestamp.to_zoned(jiff::tz::TimeZone::system()))
        .map(|zoned| zoned.strftime("%d %b %Y %H:%M").to_string());
    formatted.unwrap_or_else(|| seconds.to_string())
}

pub fn card_action(info: &SlotInfo, mode: MenuMode) -> CardAction {
    card_action_in(info, mode, &builtin_copy)
}

fn card_action_in(info: &SlotInfo, mode: MenuMode, copy: CopyFn<'_>) -> CardAction {
    let save_here = copy("contents.action.save-here");
    let overwrite = copy("contents.action.overwrite");
    let load = copy("contents.action.load");
    match (info.slot, &info.status, mode) {
        (Slot::Manual(_), SlotStatus::Empty, _) => {
            CardAction::new(save_here, true, false, Some(SlotAction::Write))
        }
        (Slot::Manual(_), SlotStatus::Ok { .. }, MenuMode::Save) => {
            CardAction::new(overwrite, true, true, Some(SlotAction::Write))
        }
        (Slot::Manual(_), SlotStatus::Ok { .. }, MenuMode::Load) => {
            CardAction::new(load, true, false, Some(SlotAction::Load))
        }
        (Slot::Manual(_), SlotStatus::Unreadable { .. }, _) => {
            CardAction::new(overwrite, true, true, Some(SlotAction::Write))
        }
        (Slot::Autosave, SlotStatus::Ok { .. }, MenuMode::Load) => {
            CardAction::new(load, true, false, Some(SlotAction::Load))
        }
        (Slot::Autosave, _, _) => {
            let label = if mode == MenuMode::Save {
                copy("contents.action.load-only")
            } else {
                load
            };
            CardAction::new(label, false, false, None)
        }
    }
}

pub fn card_model(info: &SlotInfo, mode: MenuMode) -> CardModel {
    card_model_in(info, mode, &builtin_copy)
}

fn card_model_in(info: &SlotInfo, mode: MenuMode, copy: CopyFn<'_>) -> CardModel {
    let saved_at = match &info.status {
        SlotStatus::Empty => copy("contents.slot.saved-at.none"),
        SlotStatus::Ok { saved_at, .. } => format_saved_at_in(*saved_at, copy),
        SlotStatus::Unreadable { .. } => copy("contents.slot.none"),
    };
    CardModel {
        slot: info.slot,
        label: slot_label_in(info.slot, copy),
        kind: copy(slot_kind_key(info.slot)),
        status: copy(status_label_key(&info.status)),
        detail: status_detail(&info.status, copy),
        saved_at,
        action: card_action_in(info, mode, copy),
    }
}

pub fn card_models(menu: &MenuState) -> Vec<CardModel> {
    card_models_in(menu, &builtin_copy)
}

pub fn card_models_in(menu: &MenuState, copy: CopyFn<'_>) -> Vec<CardModel> {
    menu.slots
        .iter()
        .map(|info| card_model_in(info, menu.mode, copy))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyTargetModel {
    pub slot: Slot,
    pub label: String,
    pub status: String,
    pub detail: String,
    pub overwrite: bool,
}

impl LegacyTargetModel {
    pub fn display(&self) -> String {
        self.display_in(&builtin_copy)
    }

    pub fn display_in(&self, copy: CopyFn<'_>) -> String {
        if self.overwrite {
            let text = copy("legacy-picker.target.overwrite");
            copy::fill(&text, &[("slot", &self.label)])
        } else {
            self.label.clone()
        }
    }
}

pub fn legacy_targets(menu: &MenuState) -> Vec<LegacyTargetModel> {
    legacy_targets_in(menu, &builtin_copy)
}

pub fn legacy_targets_in(menu: &MenuState, copy: CopyFn<'_>) -> Vec<LegacyTargetModel> {
    menu.slots
        .iter()
        .filter(|info| matches!(info.slot, Slot::Manual(_)))
        .map(|info| LegacyTargetModel {
            slot: info.slot,
            label: slot_label_in(info.slot, copy),
            status: copy(status_label_key(&info.status)),
            detail: status_detail(&info.status, copy),
            overwrite: !matches!(info.status, SlotStatus::Empty),
        })
        .collect()
}
