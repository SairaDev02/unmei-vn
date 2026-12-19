use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use unmei_engine::author::{AuthorProfile, Linter};
use unmei_engine::content::{Pack, Speakers};
use unmei_engine::copy;
use unmei_engine::lang::{placeholders, MAX_COPY_CHARS};

use super::files::SceneFile;
use super::plan::DraftEntry;

#[derive(Clone, Debug)]
pub struct Accepted {
    pub entries: BTreeMap<DraftEntry, String>,
    pub name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct MetaReply {
    #[serde(default, deserialize_with = "some")]
    name: Option<String>,
    #[serde(default, deserialize_with = "some")]
    pack_name: Option<String>,
    #[serde(default, deserialize_with = "some")]
    tagline: Option<String>,
    #[serde(default)]
    speakers: BTreeMap<String, String>,
    #[serde(default)]
    values: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    copy: BTreeMap<String, String>,
}

fn some<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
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
    let found = match placeholders(translated) {
        Ok(found) => found,
        Err(reason) => {
            corrections.push(format!(
                "translation for {label} has a malformed placeholder: {reason}"
            ));
            return;
        }
    };
    let expected = placeholders(source).unwrap_or_default();
    for missing in expected.difference(&found) {
        corrections.push(format!(
            "translation for {label} drops the placeholder `{{{missing}}}`"
        ));
    }
    for extra in found.difference(&expected) {
        corrections.push(format!(
            "translation for {label} adds the placeholder `{{{extra}}}`, which the source does not have"
        ));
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
    let found = match placeholders(text) {
        Ok(found) => found,
        Err(reason) => {
            corrections.push(format!(
                "translation for {label} has a malformed placeholder: {reason}"
            ));
            return;
        }
    };
    let declared: BTreeSet<&str> = key.placeholders.iter().copied().collect();
    let found_refs: BTreeSet<&str> = found.iter().map(String::as_str).collect();
    for missing in declared.difference(&found_refs) {
        corrections.push(format!(
            "copy override `{id}` drops the placeholder `{{{missing}}}`"
        ));
    }
    for extra in found_refs.difference(&declared) {
        corrections.push(format!(
            "copy override `{id}` names the placeholder `{{{extra}}}`, which the key does not declare"
        ));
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
        match entry {
            DraftEntry::Say { speaker, source } => {
                let label = entry.label();
                let Some(text) = reply
                    .say
                    .get(&(speaker.clone(), source.clone()))
                    .map(|text| text.trim())
                else {
                    corrections.push(format!("missing translation for {label}"));
                    continue;
                };
                if text.is_empty() {
                    corrections.push(format!("translation for {label} is blank"));
                    continue;
                }
                check_placeholders(source, text, &label, &mut corrections);
                lint_text(
                    linter.as_ref(),
                    scene_id,
                    speaker,
                    text,
                    &label,
                    &mut corrections,
                );
                accepted.insert(entry.clone(), text.to_string());
            }
            DraftEntry::Choice { source } => {
                let label = entry.label();
                let Some(text) = reply.choices.get(source).map(|text| text.trim()) else {
                    corrections.push(format!("missing translation for {label}"));
                    continue;
                };
                if text.is_empty() {
                    corrections.push(format!("translation for {label} is blank"));
                    continue;
                }
                accepted.insert(entry.clone(), text.to_string());
            }
            _ => {}
        }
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

fn scene_sources(
    scene: &unmei_engine::content::Scene,
) -> (BTreeSet<(String, String)>, BTreeSet<String>) {
    let mut say = BTreeSet::new();
    let mut choices = BTreeSet::new();
    for line in &scene.lines {
        match line {
            unmei_engine::content::Line::Say { speaker, text } => {
                say.insert((speaker.clone(), text.clone()));
            }
            unmei_engine::content::Line::Choice(options) => {
                for (text, _) in options {
                    choices.insert(text.clone());
                }
            }
            _ => {}
        }
    }
    (say, choices)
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
        match entry {
            DraftEntry::PackName { .. } => {
                let Some(text) = reply.pack_name.as_deref().map(str::trim) else {
                    corrections.push("missing translation for pack_name".to_string());
                    continue;
                };
                if text.is_empty() {
                    continue;
                }
                accepted.insert(entry.clone(), text.to_string());
            }
            DraftEntry::Tagline { .. } => {
                let Some(text) = reply.tagline.as_deref().map(str::trim) else {
                    corrections.push("missing translation for tagline".to_string());
                    continue;
                };
                if text.is_empty() || text.chars().any(char::is_control) {
                    continue;
                }
                accepted.insert(entry.clone(), text.to_string());
            }
            DraftEntry::Speaker { key, .. } => {
                let label = entry.label();
                let found = reply.speakers.get(key).map(|text| text.trim()).or_else(|| {
                    reply
                        .speakers
                        .iter()
                        .find(|(other, _)| speakers.applies(other, key))
                        .map(|(_, text)| text.trim())
                });
                let Some(text) = found else {
                    corrections.push(format!("missing translation for {label}"));
                    continue;
                };
                if text.is_empty() {
                    continue;
                }
                accepted.insert(entry.clone(), text.to_string());
            }
            DraftEntry::Value { key, value } => {
                let label = entry.label();
                let Some(text) = reply
                    .values
                    .get(key)
                    .and_then(|values| values.get(value))
                    .map(|text| text.trim())
                else {
                    corrections.push(format!("missing translation for {label}"));
                    continue;
                };
                if text.is_empty() {
                    continue;
                }
                accepted.insert(entry.clone(), text.to_string());
            }
            DraftEntry::Copy { id, .. } => {
                let label = entry.label();
                let Some(text) = reply.copy.get(id).map(|text| text.trim()) else {
                    corrections.push(format!("missing translation for {label}"));
                    continue;
                };
                if text.is_empty() {
                    continue;
                }
                accepted.insert(entry.clone(), text.to_string());
            }
            _ => {}
        }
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
