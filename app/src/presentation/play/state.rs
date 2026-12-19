//! The play surface's node markers, its two audio channels and the applied
//! caches that make each sync write only on change.

use bevy::prelude::*;
use std::collections::{BTreeMap, HashMap};
use unmei_engine::runner::{StageCommand, Wait};
use unmei_engine::stage::Placement;
use unmei_engine::StateValue;

use super::placement::SpriteAnimation;

#[derive(Component)]
pub(crate) struct NoticeText;

#[derive(Component)]
pub(crate) struct ErrorScreen;

#[derive(Component)]
pub(crate) struct BackgroundSprite;

/// What a `bg` line asked the play surface to play as the background changes:
/// the transition its `with` named, or `None` for a plain cut (stage plugin
/// spec §8). A transition is a playback cue, never saved state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BackgroundRequest {
    pub(crate) transition: Option<String>,
}

/// The last `bg` request the core applied, waiting for the play surface's next
/// staging sync to play it once and drop it.
#[derive(Resource, Default, Debug)]
pub(crate) struct BackgroundCue {
    pending: Option<BackgroundRequest>,
}

impl BackgroundCue {
    /// Record the transition each `bg` line in `staged` asks for; the last one
    /// wins because it is the background the sync ends up drawing.
    pub(crate) fn record(&mut self, staged: &[StageCommand]) {
        for command in staged {
            if let StageCommand::Bg { transition, .. } = command {
                self.pending = Some(BackgroundRequest {
                    transition: transition.clone(),
                });
            }
        }
    }

    pub(super) fn take(&mut self) -> Option<BackgroundRequest> {
        self.pending.take()
    }

    pub(super) fn clear(&mut self) {
        self.pending = None;
    }
}

#[derive(Component)]
pub(crate) struct NpcSprite {
    pub(crate) npc_id: String,
    pub(super) pose: String,
    pub(super) placement: Placement,
    pub(super) z: f32,
    pub(super) animation: Option<SpriteAnimation>,
    pub(super) hiding: bool,
}

#[cfg(test)]
impl NpcSprite {
    pub(crate) fn npc_id(&self) -> &str {
        &self.npc_id
    }

    pub(crate) fn pose(&self) -> &str {
        &self.pose
    }

    pub(crate) fn placement(&self) -> Placement {
        self.placement
    }

    pub(crate) fn is_animating(&self) -> bool {
        self.animation.is_some()
    }
}

/// The preview's `stage-positions` fixture: one repeated sprite drawn at each
/// of the five named positions instead of the runtime staging's sprite set.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub(crate) struct StagePositionsPreview {
    pub npc_id: String,
    pub pose: String,
}

#[derive(Component)]
pub(crate) struct ChoiceButton {
    pub(crate) index: usize,
}

// Audio channels: BGM and one-shot SFX stay independent so a choice sound never
// cuts the music.
#[derive(Resource)]
pub(crate) struct Bgm;

#[derive(Resource)]
pub(crate) struct Sfx;

/// What the audio layer last applied, so `play` is issued on change only. The
/// fields are private to this module ([ADR 0013](../../../../docs/adr/0013-presentation-surface-partition.md)):
/// callers request a replay through [`request_replay`] and never touch the
/// cache.
#[derive(Resource)]
pub(crate) struct AppliedAudio {
    pub(super) bgm: Option<String>,
    /// Force a stop+play even when the id is unchanged (after a load).
    pub(super) force: bool,
}

impl FromWorld for AppliedAudio {
    fn from_world(_: &mut World) -> Self {
        AppliedAudio {
            bgm: None,
            force: false,
        }
    }
}

/// The channel volumes last pushed to kira, in decibels, so `set_volume` is
/// called on change only. The default `0.0` is kira's identity, matching a
/// first launch at full volume.
#[derive(Resource)]
pub(crate) struct AppliedVolume {
    pub(super) bgm: f32,
    pub(super) sfx: f32,
}

impl FromWorld for AppliedVolume {
    fn from_world(_: &mut World) -> Self {
        AppliedVolume { bgm: 0.0, sfx: 0.0 }
    }
}

/// What sprite entities currently exist, so they are rebuilt only on change.
#[derive(Resource)]
pub(crate) struct AppliedVisuals {
    pub(super) bg: Option<String>,
    pub(super) sprites: BTreeMap<String, String>,
    pub(super) sprite_positions: BTreeMap<String, String>,
    pub(super) preview: Option<(String, String)>,
    /// The NPC id of the sprite the parked say-line speaks through, while
    /// speaker focus dims the other sprites; `None` leaves them unfocused.
    pub(super) speaking: Option<String>,
    /// The active look's name the sprites were last drawn with, so a changed
    /// look repaints their materials without rebuilding them.
    pub(super) look: Option<String>,
    /// Counts the replay requests, so one-shot stage effects can tell that a
    /// load or reset replaced the session and drop what was running.
    pub(super) replay_serial: u64,
    pub(super) force: bool,
    pub(super) initialized: bool,
}

impl FromWorld for AppliedVisuals {
    fn from_world(_: &mut World) -> Self {
        AppliedVisuals {
            bg: None,
            sprites: BTreeMap::new(),
            sprite_positions: BTreeMap::new(),
            preview: None,
            speaking: None,
            look: None,
            replay_serial: 0,
            force: false,
            initialized: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SayMemory {
    pub(crate) scene_id: String,
    pub(crate) speaker: String,
    pub(crate) source_template: String,
    pub(crate) state: HashMap<String, StateValue>,
    pub(crate) fallback: String,
}

/// What the dialogue/choice UI last showed, so it is rebuilt only on change.
#[derive(Resource)]
pub(crate) struct AppliedUi {
    pub(super) wait: Option<Wait>,
    pub(super) ready: bool,
    /// The say-line the player last read, kept so a choice-wait can show the
    /// question its options answer (Default look §2). A load clears it with the
    /// rest of the replay caches, so a save restored onto a choice-wait shows an
    /// empty box.
    pub(super) say: Option<SayMemory>,
}

impl FromWorld for AppliedUi {
    fn from_world(_: &mut World) -> Self {
        AppliedUi {
            wait: None,
            ready: false,
            say: None,
        }
    }
}

// The app's integration tests read these caches to assert the replay and
// title-silence behavior; their fields are written only by this module's own
// syncs and [`request_replay`].
#[cfg(test)]
impl AppliedAudio {
    pub(crate) fn current_bgm(&self) -> Option<&str> {
        self.bgm.as_deref()
    }

    pub(crate) fn is_forced(&self) -> bool {
        self.force
    }
}

#[cfg(test)]
impl AppliedVisuals {
    pub(crate) fn is_forced(&self) -> bool {
        self.force
    }
}

#[cfg(test)]
impl AppliedUi {
    pub(crate) fn is_ready(&self) -> bool {
        self.ready
    }
}

/// One replay request: force audio, visuals and the dialogue/choice UI to
/// replay from the top exactly as a load does. Shared by the load path, New
/// Game's reset and the Timeline restart, so the three call sites cannot
/// drift; the caller never sets a cache field itself. The reveal reset stays
/// behind [`TextReveal`]'s own methods.
pub(crate) fn request_replay(
    audio: &mut AppliedAudio,
    visuals: &mut AppliedVisuals,
    ui: &mut AppliedUi,
) {
    *audio = AppliedAudio {
        bgm: None,
        force: true,
    };
    let replay_serial = visuals.replay_serial.wrapping_add(1);
    *visuals = AppliedVisuals {
        bg: None,
        sprites: BTreeMap::new(),
        sprite_positions: BTreeMap::new(),
        preview: None,
        speaking: None,
        look: None,
        replay_serial,
        force: true,
        initialized: false,
    };
    *ui = AppliedUi {
        wait: None,
        ready: false,
        say: None,
    };
}
