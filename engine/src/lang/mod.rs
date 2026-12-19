//! Language packs: the optional `lang/<tag>/` folders beside `pack.ron`,
//! their static rules and the per-language completeness the check reports
//! (language-pack spec §1, §2, §4, §8, §9).
//!
//! The module stays free of Bevy, and every source reaches the rules through
//! [`load_from`] or the pack-root [`load`]. Each `lang/<tag>/` is validated
//! alone: an error in one language drops that language and leaves valid
//! siblings, the source language and the other plugin kinds untouched.

mod caps;
mod completeness;
mod file;
mod placeholders;
mod scene;
mod tag;
mod validate;
mod walk;

use std::collections::BTreeMap;
use std::path::Path;

use crate::content::Pack;
use crate::finding::{rules, sort_findings, Finding, Severity};
use crate::plugin_folder::{FileCaps, Folder, Rules};

pub use self::caps::{
    MAX_COPY_CHARS, MAX_FILES, MAX_FILE_BYTES, MAX_LANGUAGE_FOLDERS, MAX_SPEAKER_ENTRIES,
    MAX_TOTAL_BYTES, MAX_VALUE_ENTRIES, MAX_VALUE_KEYS,
};
pub use self::completeness::{percentage, Completeness};
pub use self::file::FORMAT_VERSION;
pub use self::placeholders::placeholders;
pub use self::scene::SceneTranslation;
pub use self::tag::{invalid_tag_message, is_valid_tag, LanguageTag};
pub use crate::plugin_folder::{MemorySource, Source};

pub const DEFAULT_LANGUAGE: &str = "en-US";

pub const TAG_RULES: Rules = Rules {
    file_read: rules::LANG_FILE_READ,
    parse: rules::LANG_PARSE,
    version: rules::LANG_VERSION,
    path_escape: rules::LANG_PATH_ESCAPE,
    cap: rules::LANG_CAP,
};

pub const FOLDER: Folder = Folder::new(
    "lang",
    TAG_RULES,
    FileCaps {
        files: MAX_LANGUAGE_FOLDERS,
        file_bytes: MAX_FILE_BYTES,
        total_bytes: MAX_TOTAL_BYTES,
    },
);

pub(super) fn tag_folder(tag: &str) -> Folder {
    Folder::named(
        format!("lang/{tag}"),
        TAG_RULES,
        FileCaps {
            files: MAX_FILES,
            file_bytes: MAX_FILE_BYTES,
            total_bytes: MAX_TOTAL_BYTES,
        },
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct LanguagePack {
    pub tag: String,
    pub name: String,
    pub pack_name: Option<String>,
    pub tagline: Option<String>,
    pub speakers: BTreeMap<String, String>,
    pub values: BTreeMap<String, BTreeMap<String, String>>,
    pub copy: BTreeMap<String, String>,
    pub scenes: BTreeMap<String, SceneTranslation>,
    pub completeness: Completeness,
}

impl LanguagePack {
    pub fn say(&self, scene_id: &str, speaker: &str, source_text: &str) -> Option<&str> {
        self.scenes
            .get(scene_id)?
            .say
            .get(&(speaker.to_string(), source_text.to_string()))
            .map(String::as_str)
            .filter(|text| !text.is_empty())
    }

    pub fn choice(&self, scene_id: &str, source_text: &str) -> Option<&str> {
        self.scenes
            .get(scene_id)?
            .choices
            .get(source_text)
            .map(String::as_str)
            .filter(|text| !text.is_empty())
    }

    pub fn value(&self, state_key: &str, value: &str) -> Option<&str> {
        self.values.get(state_key)?.get(value).map(String::as_str)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Languages {
    pub languages: BTreeMap<String, LanguagePack>,
    findings: Vec<Finding>,
}

impl Languages {
    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    pub fn language(&self, tag: &str) -> Option<&LanguagePack> {
        self.languages.get(tag)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LangOutcome {
    Absent,
    Present(Languages),
}

impl LangOutcome {
    pub fn findings(&self) -> &[Finding] {
        match self {
            LangOutcome::Absent => &[],
            LangOutcome::Present(languages) => languages.findings(),
        }
    }

    pub fn present(&self) -> Option<&Languages> {
        match self {
            LangOutcome::Absent => None,
            LangOutcome::Present(languages) => Some(languages),
        }
    }

    pub fn languages(&self) -> Option<&BTreeMap<String, LanguagePack>> {
        self.present().map(|present| &present.languages)
    }

    pub fn language(&self, tag: &str) -> Option<&LanguagePack> {
        self.present().and_then(|present| present.language(tag))
    }

    pub fn is_absent(&self) -> bool {
        matches!(self, LangOutcome::Absent)
    }
}

pub(super) fn present(
    languages: BTreeMap<String, LanguagePack>,
    mut findings: Vec<Finding>,
) -> LangOutcome {
    sort_findings(&mut findings);
    LangOutcome::Present(Languages {
        languages,
        findings,
    })
}

pub(super) fn has_error(findings: &[Finding]) -> bool {
    findings
        .iter()
        .any(|finding| finding.severity == Severity::Error)
}

pub(super) fn load_tag(
    tag: &str,
    folder: &Folder,
    source: &dyn Source,
    pack: Option<&Pack>,
) -> Result<(LanguagePack, Vec<Finding>), Vec<Finding>> {
    let mut findings = Vec::new();
    let escapes = folder.check_paths(source);
    if has_error(&escapes) {
        return Err(escapes);
    }
    folder.check_caps(source, &mut findings, |_, _, _| {});
    if has_error(&findings) {
        return Err(findings);
    }
    let mut stray_findings = Vec::new();
    for path in scene::stray_paths(source) {
        stray_findings.push(Finding::new(
            source.display(path),
            crate::finding::Location::File,
            rules::LANG_PARSE,
            format!(
                "stray file `{path}`; a language folder holds only `lang.ron` and `scenes/<scene_id>.ron`"
            ),
        ));
    }
    if !stray_findings.is_empty() {
        return Err(stray_findings);
    }
    let Some(language_file) = file::parse(folder, source, &mut findings) else {
        return Err(findings);
    };
    if has_error(&findings) {
        return Err(findings);
    }
    let cast = pack.map(|pack| crate::content::Speakers::new(&pack.npcs));
    validate::fields(
        &language_file,
        &source.display(file::FILE),
        cast.as_ref(),
        &mut findings,
    );
    if has_error(&findings) {
        return Err(findings);
    }
    let scenes = scene::parse_all(folder, source, pack, &mut findings);
    if has_error(&findings) {
        return Err(findings);
    }
    let completeness = match pack {
        Some(pack) => {
            let (completeness, mut warnings) =
                completeness::evaluate(tag, &language_file, &scenes, pack);
            findings.append(&mut warnings);
            completeness
        }
        None => Completeness::new(0, 0),
    };
    let language = LanguagePack {
        tag: tag.to_string(),
        name: language_file.name,
        pack_name: language_file.pack_name,
        tagline: language_file.tagline,
        speakers: language_file.speakers,
        values: language_file.values,
        copy: language_file.copy,
        scenes,
        completeness,
    };
    Ok((language, findings))
}

pub fn load(pack_root: &Path, pack: Option<&Pack>) -> LangOutcome {
    walk::load(pack_root, pack)
}

pub fn load_from(source: &dyn Source, pack: Option<&Pack>) -> LangOutcome {
    walk::load_from(source, pack)
}
