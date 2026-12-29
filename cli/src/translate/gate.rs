use std::collections::BTreeMap;

use serde::Deserialize;
use unmei_engine::author::{AuthorProfile, Linter};
use unmei_engine::content::{Pack, Speakers};
use unmei_engine::copy;
use unmei_engine::lang::MAX_COPY_CHARS;
use unmei_engine::placeholder::compare;

use super::files::SceneFile;
use super::plan::{scene_sources, DraftEntry};

#[derive(Clone, Debug)]
pub struct Accepted {
    pub entries: BTreeMap<DraftEntry, String>,
    pub name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct MetaReply {
    #[serde(default, deserialize_with = "unmei_engine::pack_ron::some")]
    name: Option<String>,
    #[serde(default, deserialize_with = "unmei_engine::pack_ron::some")]
    pack_name: Option<String>,
    #[serde(default, deserialize_with = "unmei_engine::pack_ron::some")]
    tagline: Option<String>,
    #[serde(default)]
    speakers: BTreeMap<String, String>,
    #[serde(default)]
    values: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    copy: BTreeMap<String, String>,
}

fn ron_slice(raw: &str) -> &str {
    let trimmed = raw.trim();
    match (trimmed.find('('), trimmed.rfind(')')) {
        (Some(open), Some(close)) if close > open => &trimmed[open..=close],
        _ => trimmed,
    }
}

fn parse_failure<T>(raw: &str, what: &str) -> Result<T, Vec<String>>
where
    T: for<'de> Deserialize<'de>,
{
    ron::from_str::<T>(ron_slice(raw)).map_err(|error| {
        vec![format!(
            "the reply was not valid RON for {what}: {error}; reply with only one RON object of the requested shape"
        )]
    })
}

fn check_placeholders(source: &str, translated: &str, label: &str, corrections: &mut Vec<String>) {
    let expected = unmei_engine::placeholder::placeholders(source).unwrap_or_default();
    match compare(translated, expected.iter().map(String::as_str)) {
        Err(reason) => corrections.push(format!(
            "translation for {label} has a malformed placeholder: {reason}"
        )),
        Ok(changes) => {
            for missing in changes.missing {
                corrections.push(format!(
                    "translation for {label} drops the placeholder `{{{missing}}}`"
                ));
            }
            for extra in changes.extra {
                corrections.push(format!(
                    "translation for {label} adds the placeholder `{{{extra}}}`, which the source does not have"
                ));
            }
        }
    }
}

fn check_copy(id: &str, text: &str, label: &str, corrections: &mut Vec<String>) {
    if text.trim().is_empty() {
        corrections.push(format!("translation for {label} is blank"));
        return;
    }
    let Some(key) = copy::key(id) else {
        corrections.push(format!(
            "translation for {label} uses copy key `{id}`, which the copy table does not have [lang.copy.unknown]"
        ));
        return;
    };
    let count = text.chars().count();
    if count > MAX_COPY_CHARS {
        corrections.push(format!(
            "copy override `{id}` holds {count} characters; the cap is {MAX_COPY_CHARS}"
        ));
    }
    match compare(text, key.placeholders.iter().copied()) {
        Err(reason) => {
            corrections.push(format!(
                "translation for {label} has a malformed placeholder: {reason}"
            ));
        }
        Ok(changes) => {
            for missing in changes.missing {
                corrections.push(format!(
                    "copy override `{id}` drops the placeholder `{{{missing}}}`"
                ));
            }
            for extra in changes.extra {
                corrections.push(format!(
                    "copy override `{id}` names the placeholder `{{{extra}}}`, which the key does not declare"
                ));
            }
        }
    }
}

fn lint_text(
    linter: Option<&Linter<'_>>,
    scene: &str,
    speaker: &str,
    text: &str,
    label: &str,
    corrections: &mut Vec<String>,
) {
    if let Some(linter) = linter {
        for broken in linter.judge(scene, speaker, text) {
            corrections.push(format!(
                "translation for {label} breaks `{}` — {}",
                broken.rule, broken.message
            ));
        }
    }
}

/// A tagline the reply put a control character in is skipped like a blank one.
fn one_line(text: &str) -> &str {
    let text = text.trim();
    if text.chars().any(char::is_control) {
        ""
    } else {
        text
    }
}

/// Record one requested entry's reply text: a correction when the reply has
/// none, an acceptance when the text is non-blank, and — for a scene entry
/// only — a correction when the reply left it blank.
fn accept_entry(
    corrections: &mut Vec<String>,
    accepted: &mut BTreeMap<DraftEntry, String>,
    entry: &DraftEntry,
    found: Option<&str>,
    blank_is_error: bool,
) {
    let label = entry.label();
    let Some(text) = found else {
        corrections.push(format!("missing translation for {label}"));
        return;
    };
    let text = text.trim();
    if text.is_empty() {
        if blank_is_error {
            corrections.push(format!("translation for {label} is blank"));
        }
        return;
    }
    accepted.insert(entry.clone(), text.to_string());
}

pub fn validate_scene(
    raw: &str,
    pack: &Pack,
    profile: Option<&AuthorProfile>,
    tag: &str,
    scene_id: &str,
    entries: &[DraftEntry],
) -> Result<Accepted, Vec<String>> {
    let reply: SceneFile = parse_failure(raw, "a scene translation")?;
    let scene = pack
        .scenes
        .get(scene_id)
        .ok_or_else(|| vec![format!("scene `{scene_id}` is not loaded in the pack")])?;
    let (source_say, source_choices) = scene_sources(scene);
    let linter = profile.and_then(|profile| Linter::translation(profile, tag, pack));
    let mut corrections = Vec::new();
    let mut accepted = BTreeMap::new();

    for (speaker, source) in reply.say.keys() {
        if !source_say.contains(&(speaker.clone(), source.clone())) {
            corrections.push(format!(
                "the reply includes say ({speaker:?}, {source:?}), which is not a line in scene `{scene_id}`"
            ));
        }
    }
    for source in reply.choices.keys() {
        if !source_choices.contains(source) {
            corrections.push(format!(
                "the reply includes choice {source:?}, which is not an option in scene `{scene_id}`"
            ));
        }
    }

    for entry in entries {
        let found = match entry {
            DraftEntry::Say { speaker, source } => reply
                .say
                .get(&(speaker.clone(), source.clone()))
                .map(String::as_str),
            DraftEntry::Choice { source } => reply.choices.get(source).map(String::as_str),
            _ => continue,
        };
        if let (DraftEntry::Say { speaker, source }, Some(text)) = (entry, found) {
            let text = text.trim();
            if !text.is_empty() {
                let label = entry.label();
                check_placeholders(source, text, &label, &mut corrections);
                lint_text(
                    linter.as_ref(),
                    scene_id,
                    speaker,
                    text,
                    &label,
                    &mut corrections,
                );
            }
        }
        accept_entry(&mut corrections, &mut accepted, entry, found, true);
    }

    if corrections.is_empty() {
        Ok(Accepted {
            entries: accepted,
            name: None,
        })
    } else {
        Err(corrections)
    }
}

pub fn validate_meta(
    raw: &str,
    pack: &Pack,
    profile: Option<&AuthorProfile>,
    tag: &str,
    entries: &[DraftEntry],
) -> Result<Accepted, Vec<String>> {
    let reply: MetaReply = parse_failure(raw, "pack metadata")?;
    let speakers = Speakers::new(&pack.npcs);
    let linter = profile.and_then(|profile| Linter::translation(profile, tag, pack));
    let mut corrections = Vec::new();
    let mut accepted: BTreeMap<DraftEntry, String> = BTreeMap::new();

    let mut name = None;
    if let Some(raw_name) = &reply.name {
        let trimmed = raw_name.trim();
        if trimmed.is_empty() {
            corrections.push("the language name is blank".to_string());
        } else if trimmed.contains('\n') || trimmed.contains('\r') {
            corrections.push("the language name contains a line break".to_string());
        } else {
            name = Some(trimmed.to_string());
        }
    }
    if let Some(pack_name) = &reply.pack_name {
        if pack_name.trim().is_empty() {
            corrections.push("translation for pack_name is blank".to_string());
        }
    }
    if let Some(tagline) = &reply.tagline {
        let trimmed = tagline.trim();
        if trimmed.is_empty() {
            corrections.push("translation for tagline is blank".to_string());
        } else if trimmed.chars().any(char::is_control) {
            corrections.push(
                "translation for tagline contains a control character; it must be one line"
                    .to_string(),
            );
        }
    }
    for (key, value) in &reply.speakers {
        if value.trim().is_empty() {
            corrections.push(format!("translation for speaker {key:?} is blank"));
        }
    }
    for (key, values) in &reply.values {
        for (value, text) in values {
            if text.trim().is_empty() {
                corrections.push(format!("translation for value {key:?}[{value:?}] is blank"));
            }
        }
    }
    for (id, text) in &reply.copy {
        let label = format!("copy {id:?}");
        check_copy(id, text, &label, &mut corrections);
    }

    for entry in entries {
        let found = match entry {
            DraftEntry::PackName { .. } => reply.pack_name.as_deref(),
            DraftEntry::Speaker { key, .. } => {
                reply.speakers.get(key).map(String::as_str).or_else(|| {
                    reply
                        .speakers
                        .iter()
                        .find(|(other, _)| speakers.applies(other, key))
                        .map(|(_, text)| text.as_str())
                })
            }
            DraftEntry::Value { key, value } => reply
                .values
                .get(key)
                .and_then(|values| values.get(value))
                .map(String::as_str),
            DraftEntry::Copy { id, .. } => reply.copy.get(id).map(String::as_str),
            DraftEntry::Tagline { .. } => reply.tagline.as_deref().map(one_line),
            _ => continue,
        };
        accept_entry(&mut corrections, &mut accepted, entry, found, false);
    }

    for (id, text) in &reply.copy {
        let entry = DraftEntry::Copy {
            id: id.clone(),
            source: copy::key(id)
                .map(|key| key.text.to_string())
                .unwrap_or_default(),
        };
        if !accepted.contains_key(&entry) && !entries.iter().any(|target| {
            matches!(target, DraftEntry::Copy { id: target_id, .. } if target_id == id)
        }) {
            let trimmed = text.trim();
            if !trimmed.is_empty() && copy::key(id).is_some() {
                accepted.insert(entry, trimmed.to_string());
            }
        }
    }
    for (key, values) in &reply.values {
        if !matches!(pack.state.get(key), Some(unmei_engine::StateValue::Str(_))) {
            continue;
        }
        for (value, text) in values {
            let entry = DraftEntry::Value {
                key: key.clone(),
                value: value.clone(),
            };
            let trimmed = text.trim();
            if !accepted.contains_key(&entry)
                && !entries.iter().any(|target| matches!(target, DraftEntry::Value { key: target_key, value: target_value } if target_key == key && target_value == value))
                && !trimmed.is_empty()
            {
                accepted.insert(entry, trimmed.to_string());
            }
        }
    }

    for (entry, text) in &accepted {
        lint_text(
            linter.as_ref(),
            "",
            "",
            text,
            &entry.label(),
            &mut corrections,
        );
    }

    if corrections.is_empty() {
        Ok(Accepted {
            entries: accepted,
            name,
        })
    } else {
        Err(corrections)
    }
}
