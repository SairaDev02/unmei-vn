use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use bevy::prelude::*;
use unmei_engine::copy::CopyResolver;
use unmei_engine::lang::{LanguagePack, LanguageTag};
use unmei_engine::runner::Wait;
use unmei_engine::{Pack, ScriptRunner, Speakers, StateValue};

#[derive(Debug, Clone)]
pub struct LanguageCatalog {
    pub source: String,
    pub languages: BTreeMap<LanguageTag, LanguagePack>,
    pub plugin_copy: BTreeMap<String, String>,
}

impl LanguageCatalog {
    pub fn source_only(source: String) -> Self {
        LanguageCatalog {
            source,
            languages: BTreeMap::new(),
            plugin_copy: BTreeMap::new(),
        }
    }

    pub fn active_for(&self, stored: Option<&str>) -> Option<String> {
        let tag = stored?;
        if tag == self.source || !self.languages.contains_key(tag) {
            None
        } else {
            Some(tag.to_string())
        }
    }

    pub fn is_unknown(&self, stored: Option<&str>) -> bool {
        stored.is_some_and(|tag| tag != self.source && !self.languages.contains_key(tag))
    }

    pub fn language(&self, active: Option<&str>) -> Option<&LanguagePack> {
        active.and_then(|tag| self.languages.get(tag))
    }

    pub fn active_tag<'a>(&'a self, active: Option<&'a str>) -> &'a str {
        active.unwrap_or(&self.source)
    }

    pub fn copy<'a>(&'a self, active: Option<&str>, id: &str) -> &'a str {
        let resolver =
            CopyResolver::new(&self.source, Some(&self.plugin_copy), Some(&self.languages));
        resolver.text(active, id)
    }

    pub fn render(&self, active: Option<&str>, id: &str, values: &[(&str, &str)]) -> String {
        let resolver =
            CopyResolver::new(&self.source, Some(&self.plugin_copy), Some(&self.languages));
        resolver.render(active, id, values)
    }

    pub fn interpolate(
        &self,
        active: Option<&str>,
        template: &str,
        state: &HashMap<String, StateValue>,
    ) -> String {
        let language = self.language(active);
        let mut out = String::with_capacity(template.len());
        for segment in unmei_engine::placeholder::segments(template) {
            match segment {
                unmei_engine::placeholder::Segment::Literal(text)
                | unmei_engine::placeholder::Segment::Unterminated(text) => out.push_str(text),
                unmei_engine::placeholder::Segment::Reference(name) => match state.get(name) {
                    Some(StateValue::Str(value)) => out.push_str(
                        language
                            .and_then(|language| language.value(name, value))
                            .unwrap_or(value.as_str()),
                    ),
                    Some(value) => out.push_str(&value.display()),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                },
            }
        }
        out
    }

    pub fn say_text(
        &self,
        active: Option<&str>,
        scene_id: &str,
        speaker: &str,
        source_template: &str,
        state: &HashMap<String, StateValue>,
        fallback: &str,
    ) -> String {
        if let Some(language) = self.language(active) {
            if let Some(translated) = language.say(scene_id, speaker, source_template) {
                return self.interpolate(active, translated, state);
            }
        }
        fallback.to_string()
    }

    pub fn choice_text(&self, active: Option<&str>, scene_id: &str, source_text: &str) -> String {
        self.language(active)
            .and_then(|language| language.choice(scene_id, source_text))
            .unwrap_or(source_text)
            .to_string()
    }

    fn translated_speaker(
        &self,
        active: Option<&str>,
        pack: &Pack,
        speaker: &str,
    ) -> Option<String> {
        let language = self.language(active)?;
        let cast = Speakers::new(&pack.npcs);
        language
            .speakers
            .iter()
            .find(|(key, value)| !value.is_empty() && cast.applies(key, speaker))
            .map(|(_, value)| value.clone())
    }

    pub fn speaker_name(&self, active: Option<&str>, pack: &Pack, speaker: &str) -> String {
        self.translated_speaker(active, pack, speaker)
            .unwrap_or_else(|| speaker.to_string())
    }

    pub fn pack_name<'a>(&'a self, active: Option<&str>, source_name: &'a str) -> &'a str {
        self.language(active)
            .and_then(|language| language.pack_name.as_deref())
            .filter(|name| !name.is_empty())
            .unwrap_or(source_name)
    }

    pub fn tagline(&self, active: Option<&str>, source: Option<&str>) -> Option<String> {
        let source = source?;
        Some(
            self.language(active)
                .and_then(|language| language.tagline.clone())
                .unwrap_or_else(|| source.to_string()),
        )
    }

    pub fn label(&self, stored: Option<&str>) -> String {
        let active = self.active_for(stored);
        let Some(tag) = active.as_deref() else {
            return self.source.clone();
        };
        let Some(language) = self.languages.get(tag) else {
            return self.source.clone();
        };
        if language.completeness.is_complete() {
            language.name.clone()
        } else {
            let percent = language.completeness.percent.to_string();
            self.render(
                Some(tag),
                "settings.language.partial",
                &[("name", &language.name), ("percent", &percent)],
            )
        }
    }

    pub fn cycled(&self, stored: Option<&str>, steps: i32) -> Option<String> {
        if self.languages.is_empty() {
            return None;
        }
        let mut options: Vec<Option<String>> = vec![None];
        options.extend(
            self.languages
                .keys()
                .map(|tag| Some(tag.as_str().to_string())),
        );
        let current = stored
            .and_then(|tag| self.languages.keys().position(|key| key.as_str() == tag))
            .map_or(0, |index| index + 1);
        let next = (current as i32 + steps).rem_euclid(options.len() as i32) as usize;
        options[next].clone()
    }

    pub fn runner_say(
        &self,
        active: Option<&str>,
        pack: &Pack,
        runner: &ScriptRunner,
    ) -> Option<RenderedSay> {
        let Wait::Say { speaker, text } = runner.wait()? else {
            return None;
        };
        let raw_speaker = speaker.clone();
        let prose = match runner.source_say_line() {
            Some((scene_id, source_speaker, source_template)) => self.say_text(
                active,
                scene_id,
                source_speaker,
                source_template,
                runner.state(),
                text,
            ),
            None => text.clone(),
        };
        let speaker_tab =
            (raw_speaker != "Narrator").then(|| self.speaker_name(active, pack, &raw_speaker));
        Some(RenderedSay {
            raw_speaker,
            speaker_tab,
            prose,
        })
    }

    pub fn runner_choice_texts(
        &self,
        active: Option<&str>,
        runner: &ScriptRunner,
    ) -> Option<Vec<String>> {
        let Wait::Choice { options } = runner.wait()? else {
            return None;
        };
        let scene_id = runner.scene_id();
        Some(
            options
                .iter()
                .map(|(text, _)| self.choice_text(active, scene_id, text))
                .collect(),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedSay {
    pub raw_speaker: String,
    pub speaker_tab: Option<String>,
    pub prose: String,
}

#[derive(Resource, Clone, Debug)]
pub struct PackLanguages {
    pub catalog: Arc<LanguageCatalog>,
    pub active: Option<String>,
    warned: BTreeSet<String>,
}

impl PackLanguages {
    pub fn new(
        source: String,
        languages: BTreeMap<LanguageTag, LanguagePack>,
        plugin_copy: BTreeMap<String, String>,
    ) -> Self {
        PackLanguages {
            catalog: Arc::new(LanguageCatalog {
                source,
                languages,
                plugin_copy,
            }),
            active: None,
            warned: BTreeSet::new(),
        }
    }

    pub fn source_only(source: String) -> Self {
        PackLanguages {
            catalog: Arc::new(LanguageCatalog::source_only(source)),
            active: None,
            warned: BTreeSet::new(),
        }
    }

    pub fn active_tag(&self) -> &str {
        self.catalog.active_tag(self.active.as_deref())
    }

    pub fn update_active(&mut self, stored: Option<&str>) -> bool {
        if self.catalog.is_unknown(stored) {
            if let Some(tag) = stored {
                if self.warned.insert(tag.to_string()) {
                    log::warn!(
                        "language `{tag}` is not available; using source language `{}`",
                        self.catalog.source
                    );
                }
            }
        }
        let next = self.catalog.active_for(stored);
        if next == self.active {
            false
        } else {
            self.active = next;
            true
        }
    }
}

pub(crate) fn sync_language(
    settings: Option<Res<crate::settings::SettingsState>>,
    runtime: Option<Res<crate::Runtime>>,
    mut menu: Option<ResMut<crate::menu::MenuState>>,
    mut languages: Option<ResMut<PackLanguages>>,
    mut look: Option<ResMut<crate::presentation::render::UiLook>>,
) {
    let stored = settings
        .as_deref()
        .and_then(|settings| settings.settings.play.language.as_deref());
    let needs_update = match languages.as_deref() {
        Some(languages) => {
            let next = languages.catalog.active_for(stored);
            let warn = languages.catalog.is_unknown(stored)
                && stored.is_some_and(|tag| !languages.warned.contains(tag));
            next != languages.active || warn
        }
        None => return,
    };
    let changed = if needs_update {
        languages
            .as_deref_mut()
            .is_some_and(|languages| languages.update_active(stored))
    } else {
        false
    };
    let needs_look = match (look.as_deref(), languages.as_deref()) {
        (Some(look), Some(languages)) => {
            changed
                || look.active_language() != languages.active.as_deref()
                || look.catalog().map(|catalog| catalog as *const _)
                    != Some(Arc::as_ptr(&languages.catalog))
        }
        _ => false,
    };
    if needs_look {
        if let (Some(look), Some(languages)) = (look.as_deref_mut(), languages.as_deref()) {
            look.set_language(Some(languages.catalog.clone()), languages.active.clone());
        }
    }
    if changed {
        if let (Some(menu), Some(runtime)) = (menu.as_deref_mut(), runtime.as_deref()) {
            let Some(languages) = languages.as_deref() else {
                return;
            };
            let active = languages.active.as_deref();
            let copy = |id: &str| languages.catalog.copy(active, id).to_string();
            menu.refresh_continue_in(runtime.runner.scene_id(), &copy);
        }
    }
}
