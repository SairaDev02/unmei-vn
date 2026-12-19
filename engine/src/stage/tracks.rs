//! The stage plugin's keyframed motion types: the sprite tracks `appear`,
//! `hide` and `move` and the background `transitions` map (stage plugin spec
//! §7, §8).

use std::collections::BTreeMap;

use crate::motion::{sample, Easing, Keyframe};

/// One keyframed sprite track (stage plugin spec §7): its duration, easing and
/// evenly spaced keyframes. Omitted keyframe properties are neutral.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub duration_ms: u32,
    pub easing: Easing,
    pub keyframes: Vec<Keyframe>,
}

impl Track {
    /// The keyframe this track holds `elapsed_ms` in: the keyframes are evenly
    /// spaced, and the track holds its last keyframe past its duration.
    pub fn frame_at(&self, elapsed_ms: f32) -> Keyframe {
        sample(&self.keyframes, self.duration_ms, self.easing, elapsed_ms)
    }

    /// Whether the first keyframe is neutral.
    pub fn starts_at_rest(&self) -> bool {
        self.keyframes.first().is_some_and(|frame| frame.is_rest())
    }

    /// Whether the last keyframe is neutral.
    pub fn ends_at_rest(&self) -> bool {
        self.keyframes.last().is_some_and(|frame| frame.is_rest())
    }
}

/// The `move` track: a duration and easing over which a placed sprite slides to
/// its new placement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveTrack {
    pub duration_ms: u32,
    pub easing: Easing,
}

/// A stage plugin's optional sprite tracks. `move_track` is the format's
/// `move` track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracks {
    pub appear: Option<Track>,
    pub hide: Option<Track>,
    pub move_track: Option<MoveTrack>,
}

impl Tracks {
    /// The reference stage's tracks: none, so every change stays instant.
    pub const NONE: Tracks = Tracks {
        appear: None,
        hide: None,
        move_track: None,
    };

    /// Whether the plugin defines no sprite track.
    pub fn is_empty(&self) -> bool {
        self.appear.is_none() && self.hide.is_none() && self.move_track.is_none()
    }
}

/// One `transitions` entry (stage plugin spec §8): the track the old background
/// leaves with and the track the new background enters with.
#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    pub from: Track,
    pub to: Track,
}

/// The parsed `transitions` map and the optional `default_transition` naming
/// one of its entries (stage plugin spec §8). An id the map does not name cuts,
/// as the reference stage does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transitions {
    entries: BTreeMap<String, Transition>,
    default: Option<String>,
}

impl Transitions {
    /// The map with no entries and no default.
    pub const fn empty() -> Transitions {
        Transitions {
            entries: BTreeMap::new(),
            default: None,
        }
    }

    /// The transition `name` defines, when the map names it.
    pub fn get(&self, name: &str) -> Option<&Transition> {
        self.entries.get(name)
    }

    /// Whether the map defines `name`.
    pub fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    /// The `default_transition`'s name, when the plugin names one.
    pub fn default_name(&self) -> Option<&str> {
        self.default.as_deref()
    }

    /// The `default_transition`'s entry, when the plugin names one the map
    /// defines.
    pub fn default_entry(&self) -> Option<&Transition> {
        self.default.as_deref().and_then(|name| self.get(name))
    }

    /// The entries, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Transition)> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn insert(&mut self, name: String, transition: Transition) {
        self.entries.insert(name, transition);
    }

    pub(super) fn set_default(&mut self, name: String) {
        self.default = Some(name);
    }
}
