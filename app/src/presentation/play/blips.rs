//! Voice blips: which revealed characters sound one, and the wall-clock gate
//! between them (sounds and speaker style spec §6).
//!
//! A blip plays once per revealed character that is not whitespace and not
//! Unicode punctuation (general category P), at most one every 50 ms. The gap is
//! wall-clock time, independent of the player's speed and the speaker's pace, so
//! a fast reveal thins its blips out instead of buzzing.

use bevy::prelude::*;
use unicode_general_category::{get_general_category, GeneralCategory};

/// The least wall-clock time between two voice blips (spec §6).
pub(crate) const MINIMUM_GAP_SECONDS: f32 = 0.05;

/// Seconds since the last voice blip, and the wall-clock gate every blip passes.
/// It starts ready, so a line's first blippable character sounds without waiting.
#[derive(Resource)]
pub(crate) struct BlipClock(f32);

impl Default for BlipClock {
    fn default() -> Self {
        BlipClock(MINIMUM_GAP_SECONDS)
    }
}

impl BlipClock {
    /// Age the clock by `delta` unpaused seconds; a zero, negative or non-finite
    /// delta leaves it where it stands.
    pub(crate) fn tick(&mut self, delta: f32) {
        if delta.is_finite() && delta > 0.0 {
            self.0 += delta;
        }
    }

    /// Whether a blip may sound now. When it may, the clock restarts from zero,
    /// so the next blip is a whole [`MINIMUM_GAP_SECONDS`] away.
    pub(crate) fn take(&mut self) -> bool {
        if self.0 >= MINIMUM_GAP_SECONDS {
            self.0 = 0.0;
            true
        } else {
            false
        }
    }
}

/// Whether the revealed character `character` sounds a blip: every character
/// that is not whitespace and not Unicode punctuation, general category P
/// (`。` and `、` included; spec §6).
pub(crate) fn sounds(character: char) -> bool {
    if character.is_whitespace() {
        return false;
    }
    !matches!(
        get_general_category(character),
        GeneralCategory::ConnectorPunctuation
            | GeneralCategory::DashPunctuation
            | GeneralCategory::ClosePunctuation
            | GeneralCategory::FinalPunctuation
            | GeneralCategory::InitialPunctuation
            | GeneralCategory::OtherPunctuation
            | GeneralCategory::OpenPunctuation
    )
}
