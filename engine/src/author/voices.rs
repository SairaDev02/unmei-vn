//! The profile's voices, resolved (authoring-profile spec §2): each voice's
//! guidance text, from the Markdown file it names or from the string it writes
//! itself, with the samples it adds.
//!
//! A voice gives exactly one of the two, so both and neither are the parse rule,
//! and the file's path is confined to `author/` before anything opens it. The
//! text is what an author command sends on every draft, so it is resolved once
//! here rather than by each command. What a voice keys is the pack's business
//! rather than the folder's: [`voice_findings`] matches the keys against the
//! pack's NPCs and say-lines through the family's speaker match.

use std::collections::BTreeMap;

use crate::content::{Line, Pack, Speakers};
use crate::finding::{rules, Finding, Location};
use crate::plugin_folder::{check_relative, Source};

use super::profile::{self, Profile};
use super::{AuthorProfile, FOLDER};

/// A voice once its guidance is resolved: the text a draft sends, and the
/// sample say-lines beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    /// The Markdown the profile's `file` names, or the `text` it writes itself.
    pub text: String,
    /// Example say-line texts.
    pub samples: Vec<String>,
}

/// Where a validated voice's guidance comes from.
enum Guidance<'a> {
    File(&'a str),
    Text(&'a str),
}

/// The findings the pack gives the profile's voices (spec §2, §6): two keys that
/// name one speaker are the parse rule, and a key no say-line's speaker matches
/// in any scene is one warning. An error reports alone, so nothing is guessed
/// beside it (spec §11 rule 10).
///
/// [`key_collisions`] is the profile's own rule, which [`super::load`] runs
/// whenever it is given the pack, so a profile that reaches here has already
/// passed it. A load without a pack passes `None` and cannot resolve a key that
/// names an NPC by its display name, so the check, which holds the pack,
/// decides it here too.
pub fn voice_findings(profile: &AuthorProfile, pack: &Pack) -> Vec<Finding> {
    let speakers = Speakers::new(&pack.npcs);
    let file = FOLDER.display(profile::FILE);
    let keys: Vec<&String> = profile.voices.keys().collect();

    let mut findings = key_collisions(&keys, &speakers, &file);
    if !findings.is_empty() {
        return findings;
    }

    for key in keys {
        let spoken = pack.scenes.values().any(|scene| {
            scene
                .lines
                .iter()
                .any(|line| spoken_by(&speakers, line, key))
        });
        if spoken {
            continue;
        }
        findings.push(Finding::warning(
            file.clone(),
            Location::Field(format!("voices.{key}")),
            rules::AUTHOR_VOICE_UNMATCHED,
            format!("no say-line is spoken by `{key}`"),
        ));
    }
    findings
}

/// Two voice keys that resolve to one speaker are one voice written twice
/// (spec §2, §8), reported on the later of the two in key order.
fn key_collisions(keys: &[&String], cast: &Speakers<'_>, file: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (index, key) in keys.iter().enumerate() {
        let earlier = keys[..index]
            .iter()
            .find(|earlier| cast.applies(key, earlier));
        if let Some(earlier) = earlier {
            findings.push(Finding::new(
                file,
                Location::Field(format!("voices.{key}")),
                rules::AUTHOR_PARSE,
                format!("the voice keys `{earlier}` and `{key}` name the same speaker"),
            ));
        }
    }
    findings
}

/// Whether the say-line is spoken by a speaker the key names.
fn spoken_by(speakers: &Speakers, line: &Line, key: &str) -> bool {
    match line {
        Line::Say { speaker, .. } => speakers.applies(key, speaker),
        _ => false,
    }
}

/// Resolve every voice, or report the ones that fail and resolve none. `cast` is
/// the pack's speaker match: §2's duplicate-key rule resolves two keys through
/// it, so a folder read alone (`cast` is `None`) leaves that rule to its caller.
pub(super) fn resolve(
    profile: &Profile,
    source: &dyn Source,
    cast: Option<&Speakers<'_>>,
    findings: &mut Vec<Finding>,
) -> Option<BTreeMap<String, Voice>> {
    let file = source.display(profile::FILE);
    if let Some(cast) = cast {
        let keys: Vec<&String> = profile.voices.keys().collect();
        findings.extend(key_collisions(&keys, cast, &file));
        if !findings.is_empty() {
            return None;
        }
    }

    let mut validated = Vec::with_capacity(profile.voices.len());
    for (key, voice) in &profile.voices {
        if let Some(guidance) = check(key, voice, &file, findings) {
            validated.push((key, guidance, voice));
        }
    }
    if !findings.is_empty() {
        return None;
    }

    let mut voices = BTreeMap::new();
    for (key, guidance, voice) in validated {
        let text = match guidance {
            Guidance::File(path) => FOLDER.read_text(source, path, "voice", findings)?,
            Guidance::Text(text) => text.to_string(),
        };
        voices.insert(
            key.clone(),
            Voice {
                text,
                samples: voice.samples.clone(),
            },
        );
    }
    if !findings.is_empty() {
        return None;
    }
    Some(voices)
}

/// Exactly one of `file` and `text`, and that file's path confined to the
/// folder, judged before anything is opened.
fn check<'a>(
    key: &str,
    voice: &'a profile::Voice,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Guidance<'a>> {
    let guidance = match (voice.file.as_deref(), voice.text.as_deref()) {
        (Some(path), None) => Guidance::File(path),
        (None, Some(text)) => Guidance::Text(text),
        (Some(_), Some(_)) => {
            findings.push(Finding::new(
                file,
                Location::Field(format!("voices.{key}")),
                rules::AUTHOR_PARSE,
                format!("voice `{key}` gives both a file and a text; it takes exactly one"),
            ));
            return None;
        }
        (None, None) => {
            findings.push(Finding::new(
                file,
                Location::Field(format!("voices.{key}")),
                rules::AUTHOR_PARSE,
                format!("voice `{key}` gives neither a file nor a text; it takes exactly one"),
            ));
            return None;
        }
    };
    if let Guidance::File(path) = guidance {
        if let Err(reason) = check_relative(path) {
            findings.push(Finding::new(
                file,
                Location::Field(format!("voices.{key}.file")),
                rules::AUTHOR_PATH_ESCAPE,
                reason,
            ));
            return None;
        }
    }
    Some(guidance)
}
