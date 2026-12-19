//! The per-speaker preview frame and check layout (sounds and speaker style
//! spec §10, §14 rules 13 and 16): one sample say-line per `speakers` entry,
//! named for the entry's key.

use std::collections::BTreeSet;

use unmei_engine::keiko::{Expect, Step};
use unmei_engine::{Pack, Speakers};

use super::{frame, surface, text_speed, CaseBuilder, Fixture, Outcome};

/// The words every speaker sample line shows.
const SAMPLE: &str = "The lanterns are lit.";

/// One speaker entry's fixture: the key its frame is named and judged for, and
/// the sample say-line spoken in that speaker's style.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeakerSample {
    pub key: String,
    pub speaker: String,
    pub line: String,
}

/// The fixture and file stem for each key, in key order: `play-speaker-<key>`,
/// lowercased with every character outside `a`–`z` and `0`–`9` becoming `-`,
/// and a repeated name taking `-2`, `-3` and so on until it is free.
pub fn frame_stems(keys: &[String]) -> Vec<String> {
    let mut used = BTreeSet::new();
    keys.iter()
        .map(|key| {
            let base = format!("play-speaker-{}", slug(key));
            let mut name = base.clone();
            let mut suffix = 2;
            while !used.insert(name.clone()) {
                name = format!("{base}-{suffix}");
                suffix += 1;
            }
            name
        })
        .collect()
}

fn slug(key: &str) -> String {
    key.to_lowercase()
        .chars()
        .map(|character| match character {
            'a'..='z' | '0'..='9' => character,
            _ => '-',
        })
        .collect()
}

/// The speaker text a key's sample line carries: the NPC's display name when
/// the key names one, else the key itself, so the name tab reads as it does in
/// play while the key still resolves to its entry.
fn speaker_text(pack: &Pack, key: &str) -> String {
    Speakers::new(&pack.npcs)
        .npc(key)
        .map(|npc| npc.name.clone())
        .unwrap_or_else(|| key.to_string())
}

pub(super) fn fixtures(pack: &Pack, keys: &[String]) -> Vec<Fixture> {
    keys.iter()
        .zip(frame_stems(keys))
        .map(|(key, name)| {
            let sample = SpeakerSample {
                key: key.clone(),
                speaker: speaker_text(pack, key),
                line: SAMPLE.to_string(),
            };
            let mut builder = CaseBuilder::default();
            builder.header(text_speed());
            builder.step(Step::NewGame);
            builder.step(Step::Expect(surface("play")));
            builder.step(Step::Expect(Expect::Speaker(Some(sample.speaker.clone()))));
            builder.step(Step::Expect(Expect::Revealed(true)));
            builder.step(frame(&name));
            Fixture {
                name,
                outcome: Outcome::Case(builder.finish()),
                speaker: Some(sample),
                stage_positions: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    /// The file-name rule: the key is lowercased, every character outside
    /// `a`–`z` and `0`–`9` becomes `-`, and a repeated name takes `-2`, `-3` and
    /// so on in key order (spec §10).
    #[test]
    fn the_frame_name_rule_lowercases_replaces_and_suffixes_repeats() {
        assert_eq!(
            frame_stems(&keys(&[
                "Ace",
                "Mira.Voss",
                "Mira_Voss",
                "Teacher 2",
                "Élodie",
                "ACE",
            ])),
            [
                "play-speaker-ace",
                "play-speaker-mira-voss",
                "play-speaker-mira-voss-2",
                "play-speaker-teacher-2",
                "play-speaker--lodie",
                "play-speaker-ace-2",
            ]
        );
    }

    /// A generated suffix never lands on a later key's own name: the second
    /// "a" takes `-2`, and the key that already slugs to `a-2` takes the next
    /// free suffix.
    #[test]
    fn a_suffix_never_collides_with_a_keys_own_name() {
        assert_eq!(
            frame_stems(&keys(&["a", "a", "a-2"])),
            ["play-speaker-a", "play-speaker-a-2", "play-speaker-a-2-2"]
        );
    }
}
