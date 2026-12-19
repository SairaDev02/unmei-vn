use std::collections::BTreeSet;

use crate::content::{Line, Pack, Speakers, StateValue};
use crate::finding::{rules, Finding, Location};

use super::file::LanguageFile;
use super::scene::SceneTranslation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Completeness {
    pub translated: usize,
    pub total: usize,
    pub percent: u8,
}

impl Completeness {
    pub fn new(translated: usize, total: usize) -> Self {
        Completeness {
            translated,
            total,
            percent: percentage(translated, total),
        }
    }

    pub fn is_complete(&self) -> bool {
        self.translated >= self.total
    }

    pub fn is_partial(&self) -> bool {
        self.translated < self.total
    }
}

pub fn percentage(translated: usize, total: usize) -> u8 {
    if total == 0 || translated >= total {
        return 100;
    }
    let floor = (translated as u128 * 100) / total as u128;
    floor.min(99) as u8
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SpeakerId {
    Npc(String),
    Raw(String),
}

impl SpeakerId {
    fn text(&self) -> &str {
        match self {
            SpeakerId::Npc(id) => id,
            SpeakerId::Raw(text) => text,
        }
    }
}

pub(super) fn evaluate(
    tag: &str,
    language: &LanguageFile,
    scenes: &std::collections::BTreeMap<String, SceneTranslation>,
    pack: &Pack,
) -> (Completeness, Vec<Finding>) {
    let cast = Speakers::new(&pack.npcs);
    let lang_file = format!("lang/{tag}/lang.ron");
    let mut findings = Vec::new();
    stale_scenes(
        tag,
        language,
        scenes,
        pack,
        &cast,
        &lang_file,
        &mut findings,
    );
    let completeness = completeness(language, scenes, pack, &cast);
    if completeness.is_partial() {
        findings.push(Finding::warning(
            lang_file,
            Location::File,
            rules::LANG_PARTIAL,
            format!(
                "{tag} is partial: {}/{} entries translated ({}%)",
                completeness.translated, completeness.total, completeness.percent
            ),
        ));
    }
    (completeness, findings)
}

fn stale_scenes(
    tag: &str,
    language: &LanguageFile,
    scenes: &std::collections::BTreeMap<String, SceneTranslation>,
    pack: &Pack,
    cast: &Speakers<'_>,
    lang_file: &str,
    findings: &mut Vec<Finding>,
) {
    for (scene_id, translation) in scenes {
        let file = format!("lang/{tag}/scenes/{scene_id}.ron");
        let Some(scene) = pack.scenes.get(scene_id) else {
            findings.push(Finding::warning(
                file,
                Location::File,
                rules::LANG_STALE,
                format!("scene `{scene_id}` is not loaded in the pack"),
            ));
            continue;
        };
        for (speaker, source_text) in translation.say.keys() {
            let found = scene.lines.iter().any(|line| {
                matches!(line, Line::Say { speaker: s, text } if s == speaker && text == source_text)
            });
            if !found {
                findings.push(Finding::warning(
                    file.clone(),
                    Location::Field(format!("say[\"{speaker}\", \"{source_text}\"]")),
                    rules::LANG_STALE,
                    format!("no say-line `{speaker}: {source_text}` is in scene `{scene_id}`"),
                ));
            }
        }
        for source_text in translation.choices.keys() {
            let found = scene.lines.iter().any(|line| {
                matches!(line, Line::Choice(options) if options.iter().any(|(text, _)| text == source_text))
            });
            if !found {
                findings.push(Finding::warning(
                    file.clone(),
                    Location::Field(format!("choices[\"{source_text}\"]")),
                    rules::LANG_STALE,
                    format!("no choice option `{source_text}` is in scene `{scene_id}`"),
                ));
            }
        }
    }

    let spoken_by: Vec<&str> = pack
        .scenes
        .values()
        .flat_map(|scene| scene.lines.iter())
        .filter_map(|line| match line {
            Line::Say { speaker, .. } => Some(speaker.as_str()),
            _ => None,
        })
        .collect();
    for key in language.speakers.keys() {
        if !spoken_by.iter().any(|speaker| cast.applies(key, speaker)) {
            findings.push(Finding::warning(
                lang_file,
                Location::Field(format!("speakers.{key}")),
                rules::LANG_STALE,
                format!("no say-line is spoken by `{key}`"),
            ));
        }
    }

    if language.tagline.is_some() && pack.manifest.tagline.is_none() {
        findings.push(Finding::warning(
            lang_file,
            Location::Field("tagline".to_string()),
            rules::LANG_STALE,
            "pack.ron sets no tagline".to_string(),
        ));
    }

    for key in language.values.keys() {
        if !matches!(pack.state.get(key), Some(StateValue::Str(_))) {
            findings.push(Finding::warning(
                lang_file,
                Location::Field(format!("values.{key}")),
                rules::LANG_STALE,
                format!("`{key}` is not a declared String state key in state.ron"),
            ));
        }
    }
}

fn completeness(
    language: &LanguageFile,
    scenes: &std::collections::BTreeMap<String, SceneTranslation>,
    pack: &Pack,
    cast: &Speakers<'_>,
) -> Completeness {
    let mut total = 1usize;
    let mut translated = 0usize;
    if language
        .pack_name
        .as_deref()
        .is_some_and(|name| !name.is_empty())
    {
        translated += 1;
    }
    if pack.manifest.tagline.is_some() {
        total += 1;
        if language.tagline.is_some() {
            translated += 1;
        }
    }

    let mut say_entries = BTreeSet::new();
    let mut choice_entries = BTreeSet::new();
    let mut speakers = BTreeSet::new();
    for (scene_id, scene) in &pack.scenes {
        for line in &scene.lines {
            match line {
                Line::Say { speaker, text } => {
                    say_entries.insert((scene_id.clone(), speaker.clone(), text.clone()));
                    if !cast.applies("Narrator", speaker) {
                        let id = match cast.npc(speaker) {
                            Some(npc) => SpeakerId::Npc(npc.id.clone()),
                            None => SpeakerId::Raw(speaker.to_lowercase()),
                        };
                        speakers.insert(id);
                    }
                }
                Line::Choice(options) => {
                    for (text, _) in options {
                        choice_entries.insert((scene_id.clone(), text.clone()));
                    }
                }
                _ => {}
            }
        }
    }
    for (scene_id, speaker, text) in &say_entries {
        total += 1;
        let present = scenes
            .get(scene_id)
            .and_then(|translation| translation.say.get(&(speaker.clone(), text.clone())))
            .is_some_and(|value| !value.is_empty());
        if present {
            translated += 1;
        }
    }
    for (scene_id, source_text) in &choice_entries {
        total += 1;
        let present = scenes
            .get(scene_id)
            .and_then(|translation| translation.choices.get(source_text))
            .is_some_and(|value| !value.is_empty());
        if present {
            translated += 1;
        }
    }
    for id in &speakers {
        total += 1;
        let present = language
            .speakers
            .iter()
            .any(|(key, value)| !value.is_empty() && cast.applies(key, id.text()));
        if present {
            translated += 1;
        }
    }
    Completeness::new(translated, total)
}
