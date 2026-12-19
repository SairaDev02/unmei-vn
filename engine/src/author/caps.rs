//! The authoring profile's caps: §7's three file-level values and the ones that
//! count what the profile itself holds.
//!
//! A cap is an error naming the cap and the value found, and each one is
//! inclusive: 128 voices pass and the 129th fails. The folder's count and its
//! totals are [`crate::plugin_folder`]'s, which reads the source's sizes, so an
//! oversized folder is rejected without loading its files; the voices, samples,
//! rules and list entries are counted here, before the style guide is opened.
//! The two caps on one `regex` belong to the kind that compiles it.

use crate::finding::{rules, Finding, Location};

use super::profile::Profile;
use super::FOLDER;
use crate::plugin_folder::Source;

/// Files in the author folder.
pub const MAX_FILES: usize = 64;

/// One file in the author folder.
pub const MAX_FILE_BYTES: u64 = 256 * 1024;

/// Every file in the author folder, together.
pub const MAX_TOTAL_BYTES: u64 = 1024 * 1024;

/// Voices in one profile.
pub const MAX_VOICES: usize = 128;

/// Samples in one voice.
pub const MAX_SAMPLES: usize = 16;

/// Rules in one profile.
pub const MAX_RULES: usize = 128;

/// Translation entries in one profile.
pub const MAX_TRANSLATIONS: usize = 64;

/// Glossary entries in one translation.
pub const MAX_GLOSSARY_ENTRIES: usize = 512;

/// Rules in one translation.
pub const MAX_TRANSLATION_RULES: usize = 128;

/// Entries in one `words` or `allowed` list.
pub const MAX_LIST_ENTRIES: usize = 512;

pub(super) fn check_files(source: &dyn Source, findings: &mut Vec<Finding>) {
    FOLDER.check_caps(source, findings, |_, _, _| {});
}

pub(super) fn check_profile(profile: &Profile, file: &str, findings: &mut Vec<Finding>) {
    if profile.voices.len() > MAX_VOICES {
        findings.push(cap(
            file,
            "voices",
            format!(
                "the profile holds {} voices; the cap is {MAX_VOICES}",
                profile.voices.len()
            ),
        ));
    }
    for (key, voice) in &profile.voices {
        if voice.samples.len() > MAX_SAMPLES {
            findings.push(cap(
                file,
                format!("voices.{key}.samples"),
                format!(
                    "voice `{key}` holds {} samples; the cap is {MAX_SAMPLES}",
                    voice.samples.len()
                ),
            ));
        }
    }
    if profile.rules.len() > MAX_RULES {
        findings.push(cap(
            file,
            "rules",
            format!(
                "the profile holds {} rules; the cap is {MAX_RULES}",
                profile.rules.len()
            ),
        ));
    }
    for (index, rule) in profile.rules.iter().enumerate() {
        let lists = [("words", &rule.words), ("allowed", &rule.allowed)];
        for (name, list) in lists {
            let Some(list) = list else { continue };
            if list.len() > MAX_LIST_ENTRIES {
                findings.push(cap(
                    file,
                    format!("rules[{index}].{name}"),
                    format!(
                        "rule {}'s `{name}` list holds {} entries; the cap is {MAX_LIST_ENTRIES}",
                        index + 1,
                        list.len()
                    ),
                ));
            }
        }
    }
    if profile.translations.len() > MAX_TRANSLATIONS {
        findings.push(cap(
            file,
            "translations",
            format!(
                "the profile holds {} translations; the cap is {MAX_TRANSLATIONS}",
                profile.translations.len()
            ),
        ));
    }
    for (tag, translation) in &profile.translations {
        if translation.glossary.len() > MAX_GLOSSARY_ENTRIES {
            findings.push(cap(
                file,
                format!("translations.{tag}.glossary"),
                format!(
                    "translation `{tag}`'s glossary holds {} entries; the cap is {MAX_GLOSSARY_ENTRIES}",
                    translation.glossary.len()
                ),
            ));
        }
        if translation.rules.len() > MAX_TRANSLATION_RULES {
            findings.push(cap(
                file,
                format!("translations.{tag}.rules"),
                format!(
                    "translation `{tag}` holds {} rules; the cap is {MAX_TRANSLATION_RULES}",
                    translation.rules.len()
                ),
            ));
        }
        for (index, rule) in translation.rules.iter().enumerate() {
            let lists = [("words", &rule.words), ("allowed", &rule.allowed)];
            for (name, list) in lists {
                let Some(list) = list else { continue };
                if list.len() > MAX_LIST_ENTRIES {
                    findings.push(cap(
                        file,
                        format!("translations.{tag}.rules[{index}].{name}"),
                        format!(
                            "translation `{tag}`'s rule {}'s `{name}` list holds {} entries; the cap is {MAX_LIST_ENTRIES}",
                            index + 1,
                            list.len()
                        ),
                    ));
                }
            }
        }
    }
}

/// An `author.cap` finding: the rule it names and the value the cap found.
pub(super) fn cap(file: &str, path: impl Into<String>, message: String) -> Finding {
    Finding::new(
        file,
        Location::Field(path.into()),
        rules::AUTHOR_CAP,
        message,
    )
}
