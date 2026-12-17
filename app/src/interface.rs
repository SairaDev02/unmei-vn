//! The interface events: the eleven fixed names a player-facing activation or
//! transition reports, and the one system that derives the surface ones.
//!
//! Every site in [`docs/ui-sounds-speaker-style-spec.md` §1] sends one of these
//! messages and nothing calls the audio channel directly; the playback system
//! that turns them into sounds lives in [`crate::presentation::play`]. The
//! events are the same on every surface a plugin restyles, the title included.
//!
//! Messages are registered by [`RuntimeCorePlugin`](crate::RuntimeCorePlugin)
//! rather than by [`UnmeiPlugin`](crate::UnmeiPlugin), so the headless harnesses
//! that add only the core plugin can observe them.
//!
//! **The surface events are a chokepoint, not a per-site send.** Opening,
//! closing, changing level and raising a dialog each have many writers of
//! [`MenuState`], so [`announce_surface_changes`] compares the state frame to
//! frame instead: one system covers every writer, including the ones a later
//! surface adds. Focus is part of that comparison, which is also the only way
//! to keep the rule "not on the first focus a surface sets when it opens"
//! true for all of them.
//!
//! [`docs/ui-sounds-speaker-style-spec.md` §1]: ../../docs/ui-sounds-speaker-style-spec.md

use bevy::prelude::*;

use crate::input::ChoicePresses;
use crate::menu::{ConfirmKind, MenuAction, MenuFocus, MenuOrigin, MenuState, MenuView};

/// One interface event (spec §1). Each is sent once at its site; an activation
/// fires the most specific one, and [`InterfaceEvent::ControlPress`] only when
/// none of the others names it.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum InterfaceEvent {
    /// A choice option was picked, by key or pointer.
    ChoicePick,
    /// Focus moved to another control on any surface, choice options included.
    FocusMove,
    /// A control was activated and no other event names that activation.
    ControlPress,
    /// The Esc menu opened over play.
    MenuOpen,
    /// The Esc menu closed back to play.
    MenuClose,
    /// A view went back one level: Settings, Gallery, Timeline or a title door.
    MenuBack,
    /// A confirm dialog appeared.
    ConfirmShow,
    /// A say-line advanced, by a press or by auto. Never while text skip runs.
    LineAdvance,
    /// An NPC decision resolved, by the model or by its fallback.
    DecisionResolve,
    /// A save was written. A failed save sends nothing.
    SaveDone,
    /// A load completed. A failed load sends nothing.
    LoadDone,
    /// A voice blip: one revealed character's sound, the speaker entry's `blip`
    /// (sounds and speaker style spec §6). It is one event of its own on the
    /// SFX channel — a new blip replaces the last — and no manifest `sounds`
    /// key, so [`Self::name`] answers `None` and [`Self::ALL`] leaves it out.
    VoiceBlip,
}

impl InterfaceEvent {
    /// Every event, in the order spec §1's table lists them.
    pub(crate) const ALL: [InterfaceEvent; 11] = [
        InterfaceEvent::ChoicePick,
        InterfaceEvent::FocusMove,
        InterfaceEvent::ControlPress,
        InterfaceEvent::MenuOpen,
        InterfaceEvent::MenuClose,
        InterfaceEvent::MenuBack,
        InterfaceEvent::ConfirmShow,
        InterfaceEvent::LineAdvance,
        InterfaceEvent::DecisionResolve,
        InterfaceEvent::SaveDone,
        InterfaceEvent::LoadDone,
    ];

    /// The event's `sounds` key: the name the plugin's manifest writes and the
    /// engine's own [`EVENTS`](unmei_engine::ui::EVENTS) list holds. `None` for
    /// [`InterfaceEvent::VoiceBlip`], whose file is the speaker entry's `blip`.
    pub(crate) fn name(self) -> Option<&'static str> {
        match self {
            InterfaceEvent::ChoicePick => Some("choice.pick"),
            InterfaceEvent::FocusMove => Some("focus.move"),
            InterfaceEvent::ControlPress => Some("control.press"),
            InterfaceEvent::MenuOpen => Some("menu.open"),
            InterfaceEvent::MenuClose => Some("menu.close"),
            InterfaceEvent::MenuBack => Some("menu.back"),
            InterfaceEvent::ConfirmShow => Some("confirm.show"),
            InterfaceEvent::LineAdvance => Some("line.advance"),
            InterfaceEvent::DecisionResolve => Some("decision.resolve"),
            InterfaceEvent::SaveDone => Some("save.done"),
            InterfaceEvent::LoadDone => Some("load.done"),
            InterfaceEvent::VoiceBlip => None,
        }
    }
}

/// A voice blip's sound: the `.ogg` file the speaker's `speakers` entry names,
/// sent for a revealed character the 50 ms gate allows (sounds and speaker style
/// spec §6). Its event is [`InterfaceEvent::VoiceBlip`]; this message carries
/// the file that event plays, which is not the manifest's.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub(crate) struct VoiceBlip {
    pub(crate) file: String,
}

impl MenuAction {
    /// The interface event one activation fires: spec §1's most specific event,
    /// or `None` when the activation's whole effect is a surface transition that
    /// [`announce_surface_changes`] reports itself — the spec's `control.press`
    /// "only where no other event applies".
    pub(crate) fn interface_event(self) -> Option<InterfaceEvent> {
        match self {
            MenuAction::Resume => None,
            MenuAction::BackToSlots | MenuAction::GalleryBack | MenuAction::TimelineBack => None,
            MenuAction::QuickSave | MenuAction::QuickLoad | MenuAction::QuickMenu => None,
            MenuAction::Choice(_) => None,
            _ => Some(InterfaceEvent::ControlPress),
        }
    }
}

/// The frame-local interface record: the surface [`announce_surface_changes`]
/// last announced and whether an activation already fired this frame.
///
/// An activation owns its frame: a control the pointer focuses on its way in
/// sounds once, as the activation, rather than again as [`InterfaceEvent::FocusMove`].
#[derive(Resource, Default)]
pub(crate) struct InterfaceFrame {
    seen: Option<Seen>,
    activated: bool,
}

impl InterfaceFrame {
    /// Record that an activation fired this frame.
    pub(crate) fn activated(&mut self) {
        self.activated = true;
    }

    fn take_activation(&mut self) -> bool {
        std::mem::take(&mut self.activated)
    }
}

/// The surface fields a frame's events are derived from. Any change is a
/// surface opening, closing, changing level or raising a dialog, so the frame's
/// focus is that surface's first focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Surface {
    open: bool,
    view: MenuView,
    confirm: Option<ConfirmKind>,
    picker: Option<usize>,
    still: bool,
    settings_origin: MenuOrigin,
    gallery_origin: MenuOrigin,
}

impl Surface {
    fn of(menu: &MenuState) -> Self {
        Surface {
            open: menu.open,
            view: menu.view,
            confirm: menu.confirm,
            picker: menu.picker.map(|picker| picker.target),
            still: menu.gallery_still,
            settings_origin: menu.settings_origin,
            gallery_origin: menu.gallery_origin,
        }
    }

    /// Where a back control or `Esc` from this view lands. The door a level was
    /// opened from is part of the state, so a forward move (the page's
    /// `Settings` or `Gallery` entry) is never mistaken for a back.
    fn back_target(&self) -> Option<MenuView> {
        let origin = match self.view {
            MenuView::Settings => self.settings_origin,
            MenuView::Gallery => self.gallery_origin,
            MenuView::Timeline => return Some(MenuView::Slots),
            MenuView::Title | MenuView::Slots => return None,
        };
        Some(match origin {
            MenuOrigin::Slots => MenuView::Slots,
            MenuOrigin::Title => MenuView::Title,
        })
    }

    /// The surface event this frame's change is, if any. A close outranks the
    /// level it closes, so a Timeline jump that ends the overlay is one event.
    fn transition(&self, now: &Surface) -> Option<InterfaceEvent> {
        if self.open != now.open {
            return if now.open && now.view != MenuView::Title {
                Some(InterfaceEvent::MenuOpen)
            } else if !now.open && self.view != MenuView::Title {
                Some(InterfaceEvent::MenuClose)
            } else {
                None
            };
        }
        if self.view != now.view && self.back_target() == Some(now.view) {
            return Some(InterfaceEvent::MenuBack);
        }
        (self.confirm.is_none() && now.confirm.is_some()).then_some(InterfaceEvent::ConfirmShow)
    }
}

/// The surface and focus one frame reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
    surface: Surface,
    focus: MenuFocus,
}

/// Announce the frame's surface transitions and focus moves.
///
/// It runs last in the core chain, after every writer of [`MenuState`] for the
/// frame, and before the presentation's playback system reads the messages. A
/// choice list appearing is not a focus move either: its first option takes
/// focus as the list opens ([`ChoicePresses::options_appeared`]).
pub(crate) fn announce_surface_changes(
    menu: Res<MenuState>,
    choices: Res<ChoicePresses>,
    mut frame: ResMut<InterfaceFrame>,
    mut interface: MessageWriter<InterfaceEvent>,
) {
    let now = Seen {
        surface: Surface::of(&menu),
        focus: menu.focus,
    };
    let activated = frame.take_activation();
    let Some(previous) = frame.seen.replace(now) else {
        return;
    };
    if let Some(event) = previous.surface.transition(&now.surface) {
        interface.write(event);
        return;
    }
    let moved = previous.focus != now.focus;
    if moved && !activated && !choices.options_appeared() {
        interface.write(InterfaceEvent::FocusMove);
    }
}
