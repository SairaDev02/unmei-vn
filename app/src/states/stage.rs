//! The background preview frames (stage plugin spec §12 rule 23): one frame per
//! `backgrounds` entry, named by the speaker frames' file-name rule.

use unmei_engine::keiko::{Expect, Step};

use super::{frame, surface, text_speed, CaseBuilder, Fixture, Outcome};

/// One `backgrounds` entry's preview frame: the background id the frame shows.
#[derive(Clone, Debug, PartialEq)]
pub struct StageBackgroundSample {
    pub id: String,
}

/// The frame stems for `ids`, in id order: `stage-bg-<id>`, lowercased with
/// every character outside `a`–`z` and `0`–`9` becoming `-`, and a repeated
/// name taking `-2`, `-3` and so on.
pub fn frame_stems(ids: &[String]) -> Vec<String> {
    super::frame_stems_for("stage-bg", ids)
}

pub(super) fn fixtures(ids: &[String]) -> Vec<Fixture> {
    ids.iter()
        .zip(frame_stems(ids))
        .map(|(id, name)| {
            let mut builder = CaseBuilder::default();
            builder.header(text_speed());
            builder.step(Step::NewGame);
            builder.step(Step::Expect(surface("play")));
            builder.step(Step::Expect(Expect::Bg(Some(id.clone()))));
            builder.step(frame(&name));
            Fixture {
                name,
                outcome: Outcome::Case(builder.finish()),
                speaker: None,
                stage_background: Some(StageBackgroundSample { id: id.clone() }),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frame name rule is the speaker frames' rule with the `stage-bg`
    /// prefix: lowercase, non-alphanumeric to `-`, repeats suffixed in id order.
    #[test]
    fn the_stage_background_frame_names_follow_the_speaker_rule() {
        let ids: Vec<String> = ["Gate Upper", "gate-upper", "gate_upper", "Plain"]
            .iter()
            .map(|id| (*id).to_string())
            .collect();
        assert_eq!(
            frame_stems(&ids),
            [
                "stage-bg-gate-upper",
                "stage-bg-gate-upper-2",
                "stage-bg-gate-upper-3",
                "stage-bg-plain",
            ]
        );
    }

    /// Each entry adds one fixture that shows that background alone and frames
    /// it under its file name (stage plugin spec §12 rule 23).
    #[test]
    fn one_fixture_shows_each_background_entry_by_its_name() {
        let ids = vec!["plain".to_string(), "night_gate".to_string()];
        let fixtures = fixtures(&ids);
        assert_eq!(
            fixtures
                .iter()
                .map(|fixture| fixture.name.as_str())
                .collect::<Vec<_>>(),
            ["stage-bg-plain", "stage-bg-night-gate"]
        );
        for (fixture, id) in fixtures.iter().zip(&ids) {
            assert_eq!(
                fixture
                    .stage_background
                    .as_ref()
                    .map(|sample| sample.id.as_str()),
                Some(id.as_str())
            );
            assert!(matches!(fixture.outcome, Outcome::Case(_)));
        }
    }
}
