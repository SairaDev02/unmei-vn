//! The profile's translation entries, resolved (language-pack spec §11).
//!
//! Each entry gives at most one of a confined Markdown file inside `author/`
//! and an inline string, both judged before any file is opened. The file's
//! path is checked with the folder's own confinement rule, so an escaping path
//! reports the escape rather than the read failure behind it.

use std::collections::BTreeMap;

use crate::finding::Finding;
use crate::plugin_folder::Source;

use super::profile::{self, Guidance, Profile};
use super::{TranslationGuidance, TranslationProfile, FOLDER};

pub(super) fn resolve(
    profile: &Profile,
    source: &dyn Source,
    findings: &mut Vec<Finding>,
) -> Option<BTreeMap<String, TranslationProfile>> {
    let mut own = Vec::new();
    let resolved = resolve_entries(profile, source, &mut own);
    findings.extend(own);
    resolved
}

fn resolve_entries(
    profile: &Profile,
    source: &dyn Source,
    findings: &mut Vec<Finding>,
) -> Option<BTreeMap<String, TranslationProfile>> {
    let file = source.display(profile::FILE);
    let mut checked = Vec::with_capacity(profile.translations.len());
    for (tag, raw) in &profile.translations {
        let Some(guidance) = profile::guidance(
            raw.file.as_deref(),
            raw.text.as_deref(),
            &file,
            "translation",
            tag,
            false,
            findings,
        ) else {
            continue;
        };
        checked.push((tag, guidance, raw));
    }
    if !findings.is_empty() {
        return None;
    }

    let mut translations = BTreeMap::new();
    for (tag, guidance, raw) in checked {
        let guidance = match guidance {
            Guidance::File(path) => Some(TranslationGuidance {
                file: Some(source.display(path)),
                text: FOLDER.read_text(source, path, "translation guidance", findings)?,
            }),
            Guidance::Text(text) => Some(TranslationGuidance {
                file: None,
                text: text.to_string(),
            }),
            Guidance::None => None,
        };
        translations.insert(
            tag.clone(),
            TranslationProfile {
                guidance,
                glossary: raw.glossary.clone(),
                rules: raw.rules.clone(),
                validated: Vec::new(),
            },
        );
    }
    if !findings.is_empty() {
        return None;
    }
    Some(translations)
}
