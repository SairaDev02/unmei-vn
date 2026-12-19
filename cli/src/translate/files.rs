use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serializer;
use serde::{Deserialize, Serialize};
use unmei_engine::lang::FORMAT_VERSION;
use unmei_engine::read_pack_text;

use crate::splice::{write_atomic, write_atomic_keeping_bom};

fn some<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

fn option_plain<S, T>(value: &Option<T>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    T: Serialize,
{
    match value {
        Some(inner) => inner.serialize(serializer),
        None => serializer.serialize_none(),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SceneFile {
    #[serde(default)]
    pub say: BTreeMap<(String, String), String>,
    #[serde(default)]
    pub choices: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MetaFile {
    pub format_version: u32,
    pub name: String,
    #[serde(
        default,
        deserialize_with = "some",
        serialize_with = "option_plain",
        skip_serializing_if = "Option::is_none"
    )]
    pub pack_name: Option<String>,
    #[serde(
        default,
        deserialize_with = "some",
        serialize_with = "option_plain",
        skip_serializing_if = "Option::is_none"
    )]
    pub tagline: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub speakers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub copy: BTreeMap<String, String>,
}

impl MetaFile {
    pub fn minimal(tag: &str) -> Self {
        MetaFile {
            format_version: FORMAT_VERSION,
            name: tag.to_string(),
            pack_name: None,
            tagline: None,
            speakers: BTreeMap::new(),
            values: BTreeMap::new(),
            copy: BTreeMap::new(),
        }
    }
}

pub fn lang_ron_path(root: &Path, tag: &str) -> PathBuf {
    root.join("lang").join(tag).join("lang.ron")
}

pub fn scene_translation_path(root: &Path, tag: &str, scene_id: &str) -> PathBuf {
    root.join("lang")
        .join(tag)
        .join("scenes")
        .join(format!("{scene_id}.ron"))
}

pub fn read_optional_text(path: &Path) -> Result<Option<String>, String> {
    match read_pack_text(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

pub fn read_scene_file(path: &Path, label: &str) -> Result<Option<(SceneFile, String)>, String> {
    let Some(text) = read_optional_text(path)? else {
        return Ok(None);
    };
    let file: SceneFile =
        ron::from_str(&text).map_err(|e| format!("invalid RON in {label}: {e}"))?;
    Ok(Some((file, text)))
}

pub fn read_meta_file(path: &Path, label: &str) -> Result<Option<(MetaFile, String)>, String> {
    let Some(text) = read_optional_text(path)? else {
        return Ok(None);
    };
    let file: MetaFile =
        ron::from_str(&text).map_err(|e| format!("invalid RON in {label}: {e}"))?;
    if file.format_version != FORMAT_VERSION {
        return Err(format!(
            "{label}: format_version is {}; this build reads version {FORMAT_VERSION}",
            file.format_version
        ));
    }
    Ok(Some((file, text)))
}

fn with_newline(mut text: String) -> String {
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

pub fn render_scene(file: &SceneFile, label: &str) -> Result<String, String> {
    let rendered = ron::ser::to_string_pretty(file, ron::ser::PrettyConfig::default())
        .map_err(|e| format!("cannot render {label}: {e}"))?;
    let text = with_newline(rendered);
    ron::from_str::<SceneFile>(&text)
        .map_err(|e| format!("rendered {label} is not valid RON: {e}"))?;
    Ok(text)
}

pub fn render_meta(file: &MetaFile, label: &str) -> Result<String, String> {
    let rendered = ron::ser::to_string_pretty(file, ron::ser::PrettyConfig::default())
        .map_err(|e| format!("cannot render {label}: {e}"))?;
    let text = with_newline(rendered);
    ron::from_str::<MetaFile>(&text)
        .map_err(|e| format!("rendered {label} is not valid RON: {e}"))?;
    Ok(text)
}

fn expect_unchanged(path: &Path, original: Option<&str>, label: &str) -> Result<(), String> {
    let current = read_optional_text(path)?;
    match (original, current.as_deref()) {
        (Some(original), Some(current)) if original == current => Ok(()),
        (None, None) => Ok(()),
        _ => Err(format!(
            "{label} changed while drafting — nothing was written"
        )),
    }
}

pub fn write_scene_file(
    root: &Path,
    tag: &str,
    scene_id: &str,
    contents: &SceneFile,
    original_text: Option<&str>,
    create_lang: bool,
) -> Result<String, String> {
    let relative = format!("lang/{tag}/scenes/{scene_id}.ron");
    let path = scene_translation_path(root, tag, scene_id);
    expect_unchanged(&path, original_text, &relative)?;
    let lang_path = lang_ron_path(root, tag);
    if create_lang && lang_path.exists() {
        return Err(format!(
            "lang/{tag}/lang.ron appeared while drafting — nothing was written"
        ));
    }
    let text = render_scene(contents, &relative)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    if create_lang {
        let minimal = MetaFile::minimal(tag);
        let lang_text = render_meta(&minimal, &format!("lang/{tag}/lang.ron"))?;
        write_atomic(&lang_path, &lang_text)
            .map_err(|e| format!("cannot write {}: {e}", lang_path.display()))?;
    }
    let written = if original_text.is_some() {
        write_atomic_keeping_bom(&path, &text)
    } else {
        write_atomic(&path, &text)
    };
    written.map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(relative)
}

pub fn write_meta_file(
    root: &Path,
    tag: &str,
    contents: &MetaFile,
    original_text: Option<&str>,
) -> Result<String, String> {
    let relative = format!("lang/{tag}/lang.ron");
    let path = lang_ron_path(root, tag);
    expect_unchanged(&path, original_text, &relative)?;
    let text = render_meta(contents, &relative)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let written = if original_text.is_some() {
        write_atomic_keeping_bom(&path, &text)
    } else {
        write_atomic(&path, &text)
    };
    written.map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(relative)
}
