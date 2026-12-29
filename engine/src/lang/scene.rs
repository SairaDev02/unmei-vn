use std::collections::{BTreeMap, HashSet};

use crate::content::{Line, Pack};
use crate::finding::{rules, Finding, Location};
use crate::plugin_folder::{Folder, Source};

use super::file;
use crate::placeholder::{compare, placeholders};

#[derive(Clone, Debug, PartialEq)]
pub struct SceneTranslation {
    pub say: BTreeMap<(String, String), String>,
    pub choices: BTreeMap<String, String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScene {
    #[serde(default)]
    say: BTreeMap<(String, String), String>,
    #[serde(default)]
    choices: BTreeMap<String, String>,
}

pub(super) fn scene_path_id(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("scenes/")?;
    let stem = rest.strip_suffix(".ron")?;
    if stem.is_empty() || stem.contains('/') {
        return None;
    }
    Some(stem)
}

pub(super) fn stray_paths(source: &dyn Source) -> Vec<&str> {
    source
        .paths()
        .iter()
        .map(String::as_str)
        .filter(|path| *path != file::FILE && scene_path_id(path).is_none())
        .collect()
}

pub(super) fn parse_all(
    folder: &Folder,
    source: &dyn Source,
    pack: Option<&Pack>,
    findings: &mut Vec<Finding>,
) -> BTreeMap<String, SceneTranslation> {
    let mut scenes = BTreeMap::new();
    for path in source.paths() {
        let path = path.as_str();
        let Some(scene_id) = scene_path_id(path) else {
            continue;
        };
        let Some(value) = folder.read_ron(source, path, "scene translation", findings) else {
            continue;
        };
        let raw: RawScene = match value.into_rust() {
            Ok(raw) => raw,
            Err(error) => {
                findings.push(Finding::new(
                    source.display(path),
                    Location::File,
                    rules::LANG_PARSE,
                    format!("invalid RON: {error}"),
                ));
                continue;
            }
        };
        let file = source.display(path);
        if let Some(pack) = pack {
            check_placeholders(scene_id, &raw, pack, &file, findings);
        }
        scenes.insert(
            scene_id.to_string(),
            SceneTranslation {
                say: raw.say,
                choices: raw.choices,
            },
        );
    }
    scenes
}

fn check_placeholders(
    scene_id: &str,
    raw: &RawScene,
    pack: &Pack,
    file: &str,
    findings: &mut Vec<Finding>,
) {
    let says: HashSet<(&str, &str)> = pack
        .scenes
        .get(scene_id)
        .map(|scene| {
            scene
                .lines
                .iter()
                .filter_map(|line| match line {
                    Line::Say { speaker, text } => Some((speaker.as_str(), text.as_str())),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    for ((speaker, source_text), translated) in &raw.say {
        let path = format!("say[\"{speaker}\", \"{source_text}\"]");
        let expected = placeholders(source_text).unwrap_or_default();
        let changes = match compare(translated, expected.iter().map(String::as_str)) {
            Ok(changes) => changes,
            Err(reason) => {
                findings.push(Finding::new(
                    file,
                    Location::Field(path),
                    rules::LANG_PLACEHOLDER,
                    format!("the translation has a malformed placeholder: {reason}"),
                ));
                continue;
            }
        };
        let matches_source = says.contains(&(speaker.as_str(), source_text.as_str()));
        if !matches_source {
            continue;
        }
        for missing in changes.missing {
            findings.push(Finding::new(
                file,
                Location::Field(path.clone()),
                rules::LANG_PLACEHOLDER,
                format!("the translation drops the placeholder `{{{missing}}}`"),
            ));
        }
        for extra in changes.extra {
            findings.push(Finding::new(
                file,
                Location::Field(path.clone()),
                rules::LANG_PLACEHOLDER,
                format!("the translation adds the placeholder `{{{extra}}}`"),
            ));
        }
    }
}
