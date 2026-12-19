use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use unmei_engine::content::{Line, Literal, Pack, Scene, Speakers, StateValue};
use unmei_engine::copy;
use unmei_engine::ui;

use super::files::{self, lang_ron_path, scene_translation_path, MetaFile, SceneFile};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DraftEntry {
    Say { speaker: String, source: String },
    Choice { source: String },
    PackName { source: String },
    Tagline { source: String },
    Speaker { key: String, source: String },
    Value { key: String, value: String },
    Copy { id: String, source: String },
}

impl DraftEntry {
    pub fn label(&self) -> String {
        match self {
            DraftEntry::Say { speaker, source } => format!("say ({speaker:?}, {source:?})"),
            DraftEntry::Choice { source } => format!("choice {source:?}"),
            DraftEntry::PackName { .. } => "pack_name".to_string(),
            DraftEntry::Tagline { .. } => "tagline".to_string(),
            DraftEntry::Speaker { key, .. } => format!("speaker {key:?}"),
            DraftEntry::Value { key, value } => format!("value {key:?}[{value:?}]"),
            DraftEntry::Copy { id, .. } => format!("copy {id:?}"),
        }
    }

    pub fn source_text(&self) -> &str {
        match self {
            DraftEntry::Say { source, .. }
            | DraftEntry::Choice { source }
            | DraftEntry::PackName { source }
            | DraftEntry::Tagline { source }
            | DraftEntry::Speaker { source, .. }
            | DraftEntry::Copy { source, .. } => source,
            DraftEntry::Value { value, .. } => value,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ScenePlan {
    pub tag: String,
    pub scene_id: String,
    pub targets: Vec<DraftEntry>,
    pub source_say: BTreeSet<(String, String)>,
    pub source_choices: BTreeSet<String>,
    pub existing: SceneFile,
    pub existing_text: Option<String>,
    pub lang_ron_exists: bool,
    pub stale: usize,
}

#[derive(Clone, Debug)]
pub struct MetaPlan {
    pub tag: String,
    pub targets: Vec<DraftEntry>,
    pub existing: MetaFile,
    pub existing_text: Option<String>,
    pub is_new: bool,
    pub stale: usize,
    pub source_has_tagline: bool,
    pub declared_string_keys: BTreeSet<String>,
    pub used_speaker_keys: BTreeSet<String>,
}

#[derive(Clone, Debug)]
pub enum TranslatePlan {
    Scene(ScenePlan),
    Meta(MetaPlan),
}

impl TranslatePlan {
    pub fn targets(&self) -> &[DraftEntry] {
        match self {
            TranslatePlan::Scene(plan) => &plan.targets,
            TranslatePlan::Meta(plan) => &plan.targets,
        }
    }

    pub fn stale(&self) -> usize {
        match self {
            TranslatePlan::Scene(plan) => plan.stale,
            TranslatePlan::Meta(plan) => plan.stale,
        }
    }
}

pub fn scene_entries(scene: &Scene) -> Vec<DraftEntry> {
    let mut say_seen = BTreeSet::new();
    let mut choice_seen = BTreeSet::new();
    let mut entries = Vec::new();
    for line in &scene.lines {
        match line {
            Line::Say { speaker, text } => {
                if say_seen.insert((speaker.clone(), text.clone())) {
                    entries.push(DraftEntry::Say {
                        speaker: speaker.clone(),
                        source: text.clone(),
                    });
                }
            }
            Line::Choice(options) => {
                for (text, _) in options {
                    if choice_seen.insert(text.clone()) {
                        entries.push(DraftEntry::Choice {
                            source: text.clone(),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    entries
}

pub fn is_scene_translated(entry: &DraftEntry, existing: &SceneFile) -> bool {
    match entry {
        DraftEntry::Say { speaker, source } => existing
            .say
            .get(&(speaker.clone(), source.clone()))
            .is_some_and(|text| !text.trim().is_empty()),
        DraftEntry::Choice { source } => existing
            .choices
            .get(source)
            .is_some_and(|text| !text.trim().is_empty()),
        _ => true,
    }
}

pub fn is_meta_translated(
    entry: &DraftEntry,
    existing: &MetaFile,
    speakers: &Speakers<'_>,
) -> bool {
    match entry {
        DraftEntry::PackName { .. } => existing
            .pack_name
            .as_deref()
            .is_some_and(|text| !text.trim().is_empty()),
        DraftEntry::Tagline { .. } => existing
            .tagline
            .as_deref()
            .is_some_and(|text| !text.trim().is_empty()),
        DraftEntry::Speaker { key, .. } => existing.speakers.iter().any(|(existing_key, value)| {
            !value.trim().is_empty() && speakers.applies(existing_key, key)
        }),
        DraftEntry::Value { key, value } => existing
            .values
            .get(key)
            .and_then(|values| values.get(value))
            .is_some_and(|text| !text.trim().is_empty()),
        DraftEntry::Copy { id, .. } => existing
            .copy
            .get(id)
            .is_some_and(|text| !text.trim().is_empty()),
        _ => false,
    }
}

fn scene_source_sets(scene: &Scene) -> (BTreeSet<(String, String)>, BTreeSet<String>) {
    let mut say = BTreeSet::new();
    let mut choices = BTreeSet::new();
    for line in &scene.lines {
        match line {
            Line::Say { speaker, text } => {
                say.insert((speaker.clone(), text.clone()));
            }
            Line::Choice(options) => {
                for (text, _) in options {
                    choices.insert(text.clone());
                }
            }
            _ => {}
        }
    }
    (say, choices)
}

pub fn plan_scene(
    pack: &Pack,
    scene_id: &str,
    tag: &str,
    root: &Path,
    all: bool,
) -> Result<ScenePlan, String> {
    let scene = pack
        .scenes
        .get(scene_id)
        .ok_or_else(|| format!("scene `{scene_id}` is not loaded in the pack"))?;
    let entries = scene_entries(scene);
    let (source_say, source_choices) = scene_source_sets(scene);
    let label = format!("lang/{tag}/scenes/{scene_id}.ron");
    let path = scene_translation_path(root, tag, scene_id);
    let existing_opt = files::read_scene_file(&path, &label)?;
    let existing_text = existing_opt.as_ref().map(|(_, text)| text.clone());
    let existing = existing_opt.map(|(file, _)| file).unwrap_or_default();
    let lang_ron_exists = lang_ron_path(root, tag).exists();
    let stale = existing
        .say
        .keys()
        .filter(|key| !source_say.contains(*key))
        .count()
        + existing
            .choices
            .keys()
            .filter(|key| !source_choices.contains(*key))
            .count();
    let targets = if all {
        entries
    } else {
        entries
            .into_iter()
            .filter(|entry| !is_scene_translated(entry, &existing))
            .collect()
    };
    Ok(ScenePlan {
        tag: tag.to_string(),
        scene_id: scene_id.to_string(),
        targets,
        source_say,
        source_choices,
        existing,
        existing_text,
        lang_ron_exists,
        stale,
    })
}

pub fn speaker_entries(pack: &Pack) -> Vec<(String, String)> {
    let speakers = Speakers::new(&pack.npcs);
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    let mut scene_ids: Vec<&String> = pack.scenes.keys().collect();
    scene_ids.sort();
    for scene_id in scene_ids {
        for line in &pack.scenes[scene_id].lines {
            let Line::Say { speaker, .. } = line else {
                continue;
            };
            if speakers.applies("Narrator", speaker) {
                continue;
            }
            if let Some(npc) = speakers.npc(speaker) {
                found
                    .entry(npc.id.clone())
                    .or_insert_with(|| npc.name.clone());
            } else if !found.keys().any(|key| speakers.applies(key, speaker)) {
                found.insert(speaker.clone(), speaker.clone());
            }
        }
    }
    found.into_iter().collect()
}

fn declared_string_keys(pack: &Pack) -> BTreeSet<String> {
    pack.state
        .iter()
        .filter(|(_, value)| matches!(value, StateValue::Str(_)))
        .map(|(key, _)| key.clone())
        .collect()
}

fn state_values(pack: &Pack, declared: &BTreeSet<String>) -> Vec<(String, String)> {
    let mut values: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for key in declared {
        if let Some(StateValue::Str(value)) = pack.state.get(key) {
            values.entry(key.clone()).or_default().insert(value.clone());
        }
    }
    let mut scene_ids: Vec<&String> = pack.scenes.keys().collect();
    scene_ids.sort();
    for scene_id in scene_ids {
        for line in &pack.scenes[scene_id].lines {
            if let Line::Set {
                name,
                value: Literal::Str(value),
            } = line
            {
                if declared.contains(name) {
                    values
                        .entry(name.clone())
                        .or_default()
                        .insert(value.clone());
                }
            }
        }
    }
    values
        .into_iter()
        .flat_map(|(key, values)| values.into_iter().map(move |value| (key.clone(), value)))
        .collect()
}

fn copy_entries(pack: &Pack, existing: Option<&MetaFile>, all: bool) -> Vec<(String, String)> {
    let mut copy = ui::load(&pack.root)
        .plugin()
        .map(|plugin| plugin.manifest.copy.clone())
        .unwrap_or_default();
    if all {
        if let Some(existing) = existing {
            for id in existing.copy.keys() {
                if !copy.contains_key(id) {
                    if let Some(key) = copy::key(id) {
                        copy.insert(id.clone(), key.text.to_string());
                    }
                }
            }
        }
    }
    copy.into_iter().collect()
}

pub fn meta_source_entries(pack: &Pack, existing: Option<&MetaFile>, all: bool) -> Vec<DraftEntry> {
    let mut entries = vec![DraftEntry::PackName {
        source: pack.manifest.name.clone(),
    }];
    if let Some(tagline) = &pack.manifest.tagline {
        entries.push(DraftEntry::Tagline {
            source: tagline.clone(),
        });
    }
    for (key, source) in speaker_entries(pack) {
        entries.push(DraftEntry::Speaker { key, source });
    }
    let declared = declared_string_keys(pack);
    for (key, value) in state_values(pack, &declared) {
        entries.push(DraftEntry::Value { key, value });
    }
    for (id, source) in copy_entries(pack, existing, all) {
        entries.push(DraftEntry::Copy { id, source });
    }
    entries
}

pub fn plan_meta(pack: &Pack, tag: &str, root: &Path, all: bool) -> Result<MetaPlan, String> {
    let label = format!("lang/{tag}/lang.ron");
    let path = lang_ron_path(root, tag);
    let existing_opt = files::read_meta_file(&path, &label)?;
    let existing_text = existing_opt.as_ref().map(|(_, text)| text.clone());
    let is_new = existing_opt.is_none();
    let existing = existing_opt
        .map(|(file, _)| file)
        .unwrap_or_else(|| MetaFile::minimal(tag));
    let entries: Vec<DraftEntry> = meta_source_entries(pack, Some(&existing), all)
        .into_iter()
        .filter(|entry| !matches!(entry, DraftEntry::Value { .. }))
        .collect();
    let speakers = Speakers::new(&pack.npcs);
    let targets = if all {
        entries
    } else {
        entries
            .into_iter()
            .filter(|entry| !is_meta_translated(entry, &existing, &speakers))
            .collect()
    };
    let declared_string_keys = declared_string_keys(pack);
    let used_speaker_keys: BTreeSet<String> = speaker_entries(pack)
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    let mut stale = 0usize;
    if existing.tagline.is_some() && pack.manifest.tagline.is_none() {
        stale += 1;
    }
    stale += existing
        .speakers
        .keys()
        .filter(|key| {
            !used_speaker_keys
                .iter()
                .any(|used| speakers.applies(key, used))
        })
        .count();
    stale += existing
        .values
        .keys()
        .filter(|key| !declared_string_keys.contains(*key))
        .count();
    Ok(MetaPlan {
        tag: tag.to_string(),
        targets,
        existing,
        existing_text,
        is_new,
        stale,
        source_has_tagline: pack.manifest.tagline.is_some(),
        declared_string_keys,
        used_speaker_keys,
    })
}

pub fn merge_scene(plan: &ScenePlan, accepted: &BTreeMap<DraftEntry, String>) -> SceneFile {
    let mut merged = plan.existing.clone();
    merged.say.retain(|key, _| plan.source_say.contains(key));
    merged
        .choices
        .retain(|key, _| plan.source_choices.contains(key));
    for (entry, text) in accepted {
        match entry {
            DraftEntry::Say { speaker, source } => {
                merged
                    .say
                    .insert((speaker.clone(), source.clone()), text.clone());
            }
            DraftEntry::Choice { source } => {
                merged.choices.insert(source.clone(), text.clone());
            }
            _ => {}
        }
    }
    merged
}

pub fn merge_meta(
    plan: &MetaPlan,
    accepted: &BTreeMap<DraftEntry, String>,
    name: Option<&str>,
    pack: &Pack,
) -> MetaFile {
    let mut merged = plan.existing.clone();
    if plan.is_new {
        merged.format_version = unmei_engine::lang::FORMAT_VERSION;
        merged.name = plan.tag.clone();
    }
    if !plan.source_has_tagline {
        merged.tagline = None;
    }
    let speakers = Speakers::new(&pack.npcs);
    merged.speakers.retain(|key, _| {
        plan.used_speaker_keys
            .iter()
            .any(|used| speakers.applies(key, used))
    });
    merged
        .values
        .retain(|key, _| plan.declared_string_keys.contains(key));
    for (entry, text) in accepted {
        match entry {
            DraftEntry::PackName { .. } => merged.pack_name = Some(text.clone()),
            DraftEntry::Tagline { .. } => merged.tagline = Some(text.clone()),
            DraftEntry::Speaker { key, .. } => {
                let duplicate: Vec<String> = merged
                    .speakers
                    .keys()
                    .filter(|existing| *existing != key && speakers.applies(existing, key))
                    .cloned()
                    .collect();
                for existing in duplicate {
                    merged.speakers.remove(&existing);
                }
                merged.speakers.insert(key.clone(), text.clone());
            }
            DraftEntry::Value { key, value } => {
                merged
                    .values
                    .entry(key.clone())
                    .or_default()
                    .insert(value.clone(), text.clone());
            }
            DraftEntry::Copy { id, .. } => {
                merged.copy.insert(id.clone(), text.clone());
            }
            DraftEntry::Say { .. } | DraftEntry::Choice { .. } => {}
        }
    }
    if let Some(proposed) = name.map(str::trim).filter(|name| !name.is_empty()) {
        if plan.is_new || merged.name.trim().is_empty() {
            merged.name = proposed.to_string();
        }
    }
    if merged.name.trim().is_empty() {
        merged.name = plan.tag.clone();
    }
    merged
}
