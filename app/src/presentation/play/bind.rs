use crate::menu::MenuAction;
use crate::presentation::render::{Bind, ControlState, Words};

use super::frame::PlayShown;

/// What the frame draws from: the answer, and the numbering its option badges
/// follow.
pub(super) struct Frame<'a> {
    pub(super) shown: &'a PlayShown,
}

impl Bind for Frame<'_> {
    fn words(&self, name: &str) -> Option<Words> {
        match name {
            "prose" => Some(Words::text(self.shown.prose.clone())),
            "speaker" => self.shown.speaker.clone().map(Words::text),
            "deciding" => self
                .shown
                .deciding
                .as_deref()
                .map(|npc| Words::with("play.deciding", &[("npc", npc)])),
            "scene-end" => Some(Words::new("play.end-of-scene")),
            "play.save" => Some(Words::new("play.quick.save")),
            "play.load" => Some(Words::new("play.quick.load")),
            "play.auto" => Some(Words::new("play.quick.auto")),
            "play.skip" => Some(Words::new("play.quick.skip")),
            "play.log" => Some(Words::new("play.quick.log")),
            "play.menu" => Some(Words::new("play.quick.menu")),
            _ => None,
        }
    }

    fn shows(&self, name: &str) -> bool {
        match name {
            "prose" => !self.shown.prose.is_empty(),
            "speaker" => self.shown.speaker.is_some(),
            "advance-marker" => self.shown.advance,
            "deciding" | "deciding-marker" => self.shown.deciding.is_some(),
            "scene-end" => self.shown.scene_end,
            _ => true,
        }
    }

    fn action(&self, name: &str) -> Option<MenuAction> {
        match name {
            "play.save" => Some(MenuAction::QuickSave),
            "play.load" => Some(MenuAction::QuickLoad),
            "play.auto" => Some(MenuAction::QuickAuto),
            "play.skip" => Some(MenuAction::QuickSkip),
            "play.log" => Some(MenuAction::QuickLog),
            "play.menu" => Some(MenuAction::QuickMenu),
            _ => None,
        }
    }

    fn state(&self, name: &str) -> ControlState {
        match name {
            "play.auto" => ControlState {
                lit: self.shown.auto_lit,
                ..ControlState::default()
            },
            "play.skip" => ControlState {
                lit: self.shown.skip_lit,
                ..ControlState::default()
            },
            _ => ControlState::default(),
        }
    }
}

/// One option's words and control: its number in the plugin's style, the
/// script's own text, and the item control the list numbers for it
/// (Default look §2, spec rule 46).
pub(super) struct Choice<'a> {
    pub(super) number: String,
    pub(super) text: &'a str,
    pub(super) index: usize,
    pub(super) control: &'a str,
}

impl Bind for Choice<'_> {
    fn words(&self, name: &str) -> Option<Words> {
        match name {
            "choice.number" => Some(Words::text(self.number.clone())),
            "choice.text" => Some(Words::text(self.text.to_string())),
            _ => None,
        }
    }

    fn action(&self, name: &str) -> Option<MenuAction> {
        (name == self.control).then_some(MenuAction::Choice(self.index))
    }
}
