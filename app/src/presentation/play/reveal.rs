//! The typewriter reveal for the parked say-line: where it has drawn to, and the
//! speaker and prose the play frame shows for it.

use bevy::prelude::*;
#[cfg(test)]
use unmei_engine::copy;
use unmei_engine::runner::Wait;
use unmei_engine::Speakers;

use crate::language::RenderedSay;
use crate::presentation::render::UiLook;
use crate::settings::{self, SettingsState};
use crate::Runtime;

/// The typewriter reveal for the parked say-line: which line it belongs to and
/// how far it has drawn. A resource so the core's advance path can complete a
/// line in place; the presentation is its only writer and only reader of the
/// rendered slice. Nothing in `engine/` sees it.
#[derive(Resource, Default)]
pub(crate) struct TextReveal {
    line: Option<RevealLine>,
}

struct RevealLine {
    speaker: String,
    text: String,
    /// Revealed characters, fractional; advancing adds `delta / speed`, so a
    /// later speed change alters the rate but never rolls the line back. Frozen
    /// while the overlay is open, because [`advance_reveal`] returns before
    /// aging it.
    progress: f32,
    /// Set by the one press that completes a revealing line, so the shown count
    /// is never at the mercy of float rounding at the final character.
    completed: bool,
}

impl TextReveal {
    /// Arm (or drop) the reveal for a newly parked wait. Only a say-line with a
    /// non-zero pace reveals; at Instant the line is armed already complete, so
    /// a later change of pace leaves it whole. Every other park — a choice, the
    /// decision placeholder, the end-of-scene marker — is whole immediately,
    /// exactly as before.
    pub(crate) fn arm(&mut self, wait: &Option<Wait>, speed: f32) {
        self.line = match wait {
            Some(Wait::Say { speaker, text }) => Some(RevealLine {
                speaker: speaker.clone(),
                text: text.clone(),
                progress: 0.0,
                completed: speed <= 0.0,
            }),
            _ => None,
        };
    }

    /// Whether `wait` is the say-line this reveal belongs to. A stale reveal for
    /// a different line never completes or draws against the current park.
    pub(crate) fn is_current(&self, wait: &Wait) -> bool {
        match (&self.line, wait) {
            (Some(line), Wait::Say { speaker, text }) => {
                &line.speaker == speaker && &line.text == text
            }
            _ => false,
        }
    }

    /// How many `chars()` of the current line are drawn at `speed`. `speed <= 0`
    /// is Instant, and a `None`/stale reveal is treated as whole by the caller.
    #[cfg(test)]
    pub(crate) fn chars_shown(&self, speed: f32) -> usize {
        let total = self
            .line
            .as_ref()
            .map(|line| line.text.chars().count())
            .unwrap_or(0);
        self.chars_shown_for(speed, total)
    }

    pub(crate) fn chars_shown_for(&self, speed: f32, total: usize) -> usize {
        let Some(line) = &self.line else {
            return 0;
        };
        if line.completed || speed <= 0.0 {
            return total;
        }
        let shown = line.progress.floor();
        if !shown.is_finite() || shown <= 0.0 {
            return 0;
        }
        (shown as usize).min(total)
    }

    /// Drop the armed line entirely (New Game's reset). The next park re-arms
    /// through [`TextReveal::arm`].
    pub(crate) fn reset(&mut self) {
        self.line = None;
    }

    /// Whether every char of the current line is drawn.
    #[cfg(test)]
    pub(crate) fn is_complete(&self, speed: f32) -> bool {
        match &self.line {
            Some(line) => {
                self.chars_shown_for(speed, line.text.chars().count()) >= line.text.chars().count()
            }
            None => true,
        }
    }

    pub(crate) fn is_complete_for(&self, speed: f32, total: usize) -> bool {
        self.line.is_none() || self.chars_shown_for(speed, total) >= total
    }

    pub(crate) fn is_whole_for_text(&self, wait: &Wait, speed: f32, total: usize) -> bool {
        if speed <= 0.0 {
            return true;
        }
        self.is_current(wait) && self.is_complete_for(speed, total)
    }

    /// Age the reveal by `delta` unpaused seconds; a no-op unless `wait` is the
    /// armed line.
    pub(crate) fn advance(&mut self, delta: f32, wait: &Wait, speed: f32) {
        if !self.is_current(wait) || speed <= 0.0 {
            return;
        }
        let Some(line) = &mut self.line else {
            return;
        };
        if line.completed {
            return;
        }
        line.progress += delta.max(0.0) / speed;
    }

    /// Whether `wait` is the armed line and still revealing character by
    /// character: paced (not Instant) and not completed at once by a press. Only
    /// a character-aging reveal sounds voice blips (sounds and speaker style
    /// spec §6).
    pub(crate) fn is_revealing(&self, wait: &Wait, speed: f32) -> bool {
        match &self.line {
            Some(line) => speed > 0.0 && !line.completed && self.is_current(wait),
            None => false,
        }
    }

    /// Complete the armed line: the one press that consumes a revealing line.
    pub(crate) fn complete(&mut self, speed: f32) {
        if let Some(line) = &mut self.line {
            if speed > 0.0 {
                line.completed = true;
            }
        }
    }
}

/// The reveal speed for the parked `wait`: the player's pace scaled by the
/// speaker's `pace` token (`docs/ui-sounds-speaker-style-spec.md` §5), or the
/// player's pace alone for a park no speaker owns. Every reader of the reveal's
/// speed asks here, so the multiplication has one owner.
pub(crate) fn line_speed(
    settings: Option<&SettingsState>,
    look: Option<&UiLook>,
    runtime: &Runtime,
    wait: Option<&Wait>,
) -> f32 {
    let base = settings::effective_text_speed(settings);
    let pace = match wait {
        Some(Wait::Say { speaker, .. }) => look
            .and_then(|look| {
                look.speaker_style(&Speakers::new(&runtime.runner.pack().npcs), speaker)
            })
            .map_or(1.0, |style| style.pace),
        _ => 1.0,
    };
    settings::paced_text_speed(base, pace)
}

pub(crate) fn displayed_say(look: Option<&UiLook>, runtime: &Runtime) -> Option<RenderedSay> {
    let look = look?;
    let catalog = look.catalog()?;
    catalog.runner_say(
        look.active_language(),
        runtime.runner.pack(),
        &runtime.runner,
    )
}

pub(crate) fn say_parts(
    wait: &Wait,
    rendered: &RenderedSay,
    reveal: &TextReveal,
    speed: f32,
) -> (Option<String>, String) {
    let Wait::Say { .. } = wait else {
        return (rendered.speaker_tab.clone(), rendered.prose.clone());
    };
    let total = rendered.prose.chars().count();
    let shown = if reveal.is_current(wait) {
        reveal.chars_shown_for(speed, total)
    } else {
        total
    };
    let prose: String = rendered.prose.chars().take(shown).collect();
    let speaker = rendered.speaker_tab.clone().filter(|name| name != NARRATOR);
    (speaker, prose)
}

/// The speaker a say-line attributes itself to when nobody speaks: the app draws
/// no tab for it (Default look §1).
pub(crate) const NARRATOR: &str = "Narrator";

/// The dialogue band's two halves for a wait: the mono root text and the sans
/// prose span. A say-line's root is the complete `Speaker: ` prefix and its
/// span is the revealed `chars()` of the prose; every non-say wait renders
/// whole in the root with an empty span
/// (`docs/title-and-menu.md` § Type system §4).
#[cfg(test)]
pub(crate) fn rendered_line_parts(
    wait: &Option<Wait>,
    reveal: &TextReveal,
    speed: f32,
) -> (String, String) {
    let Some(wait) = wait else {
        return (copy::text("play.end-of-scene").to_string(), String::new());
    };
    match wait {
        Wait::Say { speaker, text } => {
            let shown = if reveal.is_current(wait) {
                reveal.chars_shown(speed)
            } else {
                text.chars().count()
            };
            let revealed: String = text.chars().take(shown).collect();
            (format!("{speaker}: "), revealed)
        }
        Wait::Choice { .. } => (String::new(), String::new()),
        Wait::Decision { npc_id, .. } => (
            copy::render("play.deciding", &[("npc", npc_id)]),
            String::new(),
        ),
    }
}

/// The one line the dialogue band shows for a wait, as one string. The pure
/// reveal tests read this; the app itself writes the two halves separately
/// through [`rendered_line_parts`].
#[cfg(test)]
pub(crate) fn rendered_line(wait: &Option<Wait>, reveal: &TextReveal, speed: f32) -> String {
    let (root, prose) = rendered_line_parts(wait, reveal, speed);
    format!("{root}{prose}")
}
