use std::collections::BTreeMap;

use crate::finding::{rules, Finding, Location};
use crate::plugin_folder::{Folder, Source};

pub const FILE: &str = "lang.ron";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct LanguageFile {
    pub name: String,
    pub pack_name: Option<String>,
    pub tagline: Option<String>,
    pub speakers: BTreeMap<String, String>,
    pub values: BTreeMap<String, BTreeMap<String, String>>,
    pub copy: BTreeMap<String, String>,
}

#[derive(serde::Deserialize)]
struct VersionOnly {
    format_version: u32,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLanguage {
    #[allow(dead_code)]
    format_version: u32,
    name: String,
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

pub(super) fn parse(
    folder: &Folder,
    source: &dyn Source,
    findings: &mut Vec<Finding>,
) -> Option<LanguageFile> {
    if !folder.require(source, FILE, findings) {
        return None;
    }
    let value = folder.read_ron(source, FILE, "language file", findings)?;
    let file = source.display(FILE);
    let version: VersionOnly = match value.clone().into_rust() {
        Ok(version) => version,
        Err(error) => {
            findings.push(Finding::new(
                file,
                Location::File,
                rules::LANG_PARSE,
                format!("invalid RON: {error}"),
            ));
            return None;
        }
    };
    if version.format_version != FORMAT_VERSION {
        findings.push(Finding::new(
            file,
            Location::Field("format_version".to_string()),
            rules::LANG_VERSION,
            format!(
                "format_version is {}; this build reads version {FORMAT_VERSION}",
                version.format_version
            ),
        ));
        return None;
    }
    let raw: RawLanguage = match value.into_rust() {
        Ok(raw) => raw,
        Err(error) => {
            findings.push(Finding::new(
                file,
                Location::File,
                rules::LANG_PARSE,
                format!("invalid RON: {error}"),
            ));
            return None;
        }
    };
    let mut ok = true;
    if raw.name.trim().is_empty() {
        findings.push(Finding::new(
            file.clone(),
            Location::Field("name".to_string()),
            rules::LANG_PARSE,
            "the language name is blank",
        ));
        ok = false;
    }
    if raw
        .pack_name
        .as_deref()
        .is_some_and(|name| name.trim().is_empty())
    {
        findings.push(Finding::new(
            file.clone(),
            Location::Field("pack_name".to_string()),
            rules::LANG_PARSE,
            "pack_name is blank when set",
        ));
        ok = false;
    }
    let mut tagline = None;
    if let Some(raw_tagline) = raw.tagline.as_deref() {
        match crate::pack::normalise_tagline(raw_tagline) {
            Ok(normalised) => tagline = normalised,
            Err(message) => {
                findings.push(Finding::new(
                    file,
                    Location::Field("tagline".to_string()),
                    rules::LANG_PARSE,
                    message,
                ));
                ok = false;
            }
        }
    }
    if !ok {
        return None;
    }
    Some(LanguageFile {
        name: raw.name,
        pack_name: raw.pack_name,
        tagline,
        speakers: raw.speakers,
        values: raw.values,
        copy: raw.copy,
    })
}
