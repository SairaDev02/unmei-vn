//! Speaker focus (stage plugin spec §6, plugin family S8): the treatment the
//! sprites that are not speaking draw with while a matched say-line is shown.
//!
//! The match is the family's speaker match, [`Speakers`], read on the parked
//! line's source speaker text: the NPC whose `name` equals it, else the NPC
//! whose id equals it ignoring case. A line whose speaker names no NPC, or
//! names one that is not on stage, leaves every sprite unfocused, as does every
//! wait that is not a say-line.

use crate::content::Speakers;
use crate::runner::Wait;

use super::backgrounds::{Color, Treatment};
use super::description::Stage;

/// The brightness and saturation a stage's `focus` gives the sprites that are
/// not speaking (spec §6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focus {
    pub brightness: f32,
    pub saturation: f32,
}

impl Focus {
    /// The treatment a sprite that is not speaking draws with: the focus's
    /// brightness and saturation, no tint and no vignette.
    pub fn treatment(self) -> Treatment {
        Treatment {
            tint: Color::WHITE,
            brightness: self.brightness,
            saturation: self.saturation,
            vignette: 0.0,
        }
    }
}

impl Stage {
    /// The NPC id of the sprite the parked line speaks through, when speaker
    /// focus applies: the plugin defines a `focus`, the wait is a say-line, and
    /// the line's speaker matches a sprite on stage (spec §6). `None` leaves
    /// every sprite unfocused.
    pub fn speaking_sprite<'a>(
        &self,
        speakers: &Speakers<'_>,
        wait: Option<&Wait>,
        on_stage: impl IntoIterator<Item = &'a str>,
    ) -> Option<&'a str> {
        self.focus?;
        let Wait::Say { speaker, .. } = wait? else {
            return None;
        };
        let npc = speakers.npc(speaker)?;
        on_stage.into_iter().find(|npc_id| *npc_id == npc.id)
    }

    /// The treatment the sprite `npc_id` draws with while `speaking` is the
    /// sprite the parked line speaks through (spec §6): the focus's values for
    /// every other sprite, and the neutral treatment for the speaking sprite or
    /// when no line is matched.
    pub fn sprite_treatment(&self, npc_id: &str, speaking: Option<&str>) -> Treatment {
        match (self.focus, speaking) {
            (Some(focus), Some(speaking)) if speaking != npc_id => focus.treatment(),
            _ => Treatment::NEUTRAL,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use crate::content::Npc;

    use super::*;

    fn npc(id: &str, name: &str) -> Npc {
        Npc {
            id: id.to_string(),
            name: name.to_string(),
            model: None,
            decisions: HashMap::new(),
        }
    }

    fn focused_stage() -> Stage {
        Stage {
            focus: Some(Focus {
                brightness: 0.5,
                saturation: 0.25,
            }),
            ..Stage::reference()
        }
    }

    fn speakers() -> HashMap<String, Npc> {
        [("ace", "Ace Tanaka"), ("mira", "Mira")]
            .into_iter()
            .map(|(id, name)| (id.to_string(), npc(id, name)))
            .collect()
    }

    fn say(speaker: &str) -> Wait {
        Wait::Say {
            speaker: speaker.to_string(),
            text: "a line".to_string(),
        }
    }

    #[test]
    fn the_reference_stage_has_no_focus() {
        assert_eq!(Stage::reference().focus, None);
    }

    /// Spec §6: the speaker matches by NPC `name`, then by NPC id ignoring
    /// case, and only a sprite on stage can be the speaking one.
    #[test]
    fn a_matched_say_line_names_the_speaking_sprite_on_stage() {
        let npcs = speakers();
        let cast = Speakers::new(&npcs);
        let stage = focused_stage();
        let on_stage = ["ace", "mira"];

        for speaker in ["Ace Tanaka", "ace tanaka", "ACE", "ace"] {
            assert_eq!(
                stage.speaking_sprite(&cast, Some(&say(speaker)), on_stage),
                Some("ace"),
                "`{speaker}` speaks through ace"
            );
        }
        assert_eq!(
            stage.speaking_sprite(&cast, Some(&say("Mira")), on_stage),
            Some("mira")
        );
        assert_eq!(
            stage.speaking_sprite(&cast, Some(&say("Ace Tanaka")), ["mira"]),
            None,
            "a speaker whose sprite is not on stage focuses nothing"
        );
    }

    /// Spec §6, rule 12: narration, an unmatched speaker, a choice, a decision
    /// and a stage without `focus` leave every sprite unfocused.
    #[test]
    fn only_a_matched_say_line_focuses() {
        let npcs = speakers();
        let cast = Speakers::new(&npcs);
        let stage = focused_stage();
        let on_stage = ["ace", "mira"];

        assert_eq!(
            stage.speaking_sprite(&cast, Some(&say("Narrator")), on_stage),
            None,
            "narration names no NPC"
        );
        assert_eq!(
            stage.speaking_sprite(&cast, Some(&say("Teacher")), on_stage),
            None,
            "an unmatched speaker names no NPC"
        );
        assert_eq!(
            stage.speaking_sprite(
                &cast,
                Some(&Wait::Choice {
                    options: vec![("Yes".to_string(), "yes".to_string())],
                }),
                on_stage
            ),
            None
        );
        assert_eq!(
            stage.speaking_sprite(
                &cast,
                Some(&Wait::Decision {
                    npc_id: "ace".to_string(),
                    question: "greet".to_string(),
                    prefix: "greet".to_string(),
                }),
                on_stage
            ),
            None
        );
        assert_eq!(stage.speaking_sprite(&cast, None, on_stage), None);
        assert_eq!(
            Stage::reference().speaking_sprite(&cast, Some(&say("Ace Tanaka")), on_stage),
            None,
            "the reference stage has no focus"
        );
    }

    /// Spec §6: the sprites that are not speaking draw with the focus's
    /// brightness and saturation; the speaking sprite and an unfocused stage
    /// draw neutral.
    #[test]
    fn the_focus_treatment_dims_every_sprite_but_the_speaking_one() {
        let stage = focused_stage();
        let dimmed = stage.sprite_treatment("mira", Some("ace"));
        assert_eq!(dimmed.brightness, 0.5);
        assert_eq!(dimmed.saturation, 0.25);
        assert_eq!(dimmed.tint, Color::WHITE);
        assert_eq!(dimmed.vignette, 0.0);
        assert_eq!(
            stage.sprite_treatment("ace", Some("ace")),
            Treatment::NEUTRAL
        );
        assert_eq!(stage.sprite_treatment("mira", None), Treatment::NEUTRAL);
        assert_eq!(
            Stage::reference().sprite_treatment("mira", Some("ace")),
            Treatment::NEUTRAL
        );
    }
}
