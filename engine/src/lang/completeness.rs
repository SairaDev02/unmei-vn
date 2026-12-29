use std::collections::{BTreeMap, HashMap, HashSet};

use crate::content::{Line, Pack, Scene, Speakers, StateValue};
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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum SpeakerId {
    Npc(String),
    Raw(String),
}

/// The speaker `text` names, as the set of translated speakers holds it: the
/// NPC's id, or the raw speaker text folded when it names no NPC.
fn speaker_id(cast: &Speakers<'_>, text: &str) -> SpeakerId {
    match cast.npc(text) {
        Some(npc) => SpeakerId::Npc(npc.id.clone()),
        None => SpeakerId::Raw(text.to_lowercase()),
    }
}

/// A scene's say-lines and choice options, indexed so a translation is judged
/// against them in one lookup rather than one pass over the scene.
struct Lines<'a> {
    say: HashSet<(&'a str, &'a str)>,
    choices: HashSet<&'a str>,
}

impl<'a> Lines<'a> {
    fn of(scene: &'a Scene) -> Lines<'a> {
        let mut say = HashSet::new();
        let mut choices = HashSet::new();
        for line in &scene.lines {
            match line {
                Line::Say { speaker, text } => {
                    say.insert((speaker.as_str(), text.as_str()));
                }
                Line::Choice(options) => {
                    for (text, _) in options {
                        choices.insert(text.as_str());
                    }
                }
                _ => {}
            }
        }
        Lines { say, choices }
    }

    fn contains_say(&self, speaker: &str, text: &str) -> bool {
        self.say.contains(&(speaker, text))
    }
}

pub(super) fn evaluate(
    tag: &str,
    language: &LanguageFile,
    scenes: &BTreeMap<String, SceneTranslation>,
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
    scenes: &BTreeMap<String, SceneTranslation>,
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
        let lines = Lines::of(scene);
        for (speaker, source_text) in translation.say.keys() {
            if !lines.contains_say(speaker, source_text) {
                findings.push(Finding::warning(
                    file.clone(),
                    Location::Field(format!("say[\"{speaker}\", \"{source_text}\"]")),
                    rules::LANG_STALE,
                    format!("no say-line `{speaker}: {source_text}` is in scene `{scene_id}`"),
                ));
            }
        }
        for source_text in translation.choices.keys() {
            if !lines.choices.contains(source_text.as_str()) {
                findings.push(Finding::warning(
                    file.clone(),
                    Location::Field(format!("choices[\"{source_text}\"]")),
                    rules::LANG_STALE,
                    format!("no choice option `{source_text}` is in scene `{scene_id}`"),
                ));
            }
        }
    }

    let spoken: HashSet<SpeakerId> = pack
        .scenes
        .values()
        .flat_map(|scene| scene.lines.iter())
        .filter_map(|line| match line {
            Line::Say { speaker, .. } => Some(speaker_id(cast, speaker)),
            _ => None,
        })
        .collect();
    for key in language.speakers.keys() {
        if !spoken.contains(&speaker_id(cast, key)) {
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
    scenes: &BTreeMap<String, SceneTranslation>,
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

    let mut say_entries: HashSet<(&str, &str, &str)> = HashSet::new();
    let mut choice_entries: HashSet<(&str, &str)> = HashSet::new();
    let mut speakers: HashSet<SpeakerId> = HashSet::new();
    for (scene_id, scene) in &pack.scenes {
        for line in &scene.lines {
            match line {
                Line::Say { speaker, text } => {
                    say_entries.insert((scene_id.as_str(), speaker.as_str(), text.as_str()));
                    if !cast.applies("Narrator", speaker) {
                        speakers.insert(speaker_id(cast, speaker));
                    }
                }
                Line::Choice(options) => {
                    for (text, _) in options {
                        choice_entries.insert((scene_id.as_str(), text.as_str()));
                    }
                }
                _ => {}
            }
        }
    }

    let translated_lines: HashMap<&str, Lines<'_>> = scenes
        .iter()
        .map(|(scene_id, translation)| {
            let say = translation
                .say
                .iter()
                .filter(|(_, value)| !value.is_empty())
                .map(|((speaker, text), _)| (speaker.as_str(), text.as_str()))
                .collect();
            let choices = translation
                .choices
                .iter()
                .filter(|(_, value)| !value.is_empty())
                .map(|(text, _)| text.as_str())
                .collect();
            (scene_id.as_str(), Lines { say, choices })
        })
        .collect();
    let translated_speakers: HashSet<SpeakerId> = language
        .speakers
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(key, _)| speaker_id(cast, key))
        .collect();

    for (scene_id, speaker, text) in &say_entries {
        total += 1;
        let present = translated_lines
            .get(scene_id)
            .is_some_and(|lines| lines.contains_say(speaker, text));
        if present {
            translated += 1;
        }
    }
    for (scene_id, source_text) in &choice_entries {
        total += 1;
        let present = translated_lines
            .get(scene_id)
            .is_some_and(|lines| lines.choices.contains(source_text));
        if present {
            translated += 1;
        }
    }
    for id in &speakers {
        total += 1;
        if translated_speakers.contains(id) {
            translated += 1;
        }
    }
    Completeness::new(translated, total)
}
