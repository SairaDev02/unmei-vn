use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::content::Pack;
use crate::finding::{rules, Finding, Location};
use crate::plugin_folder::{DirSource, Source};

use super::caps::MAX_LANGUAGE_FOLDERS;
use super::tag::{invalid_tag_message, is_valid_tag};
use super::{has_error, load_tag, present, tag_folder, LangOutcome, FOLDER};

pub(super) fn load(pack_root: &Path, pack: Option<&Pack>) -> LangOutcome {
    let lang_dir = pack_root.join(FOLDER.name());
    match fs::symlink_metadata(&lang_dir) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return LangOutcome::Absent;
        }
        Err(error) => {
            return present(
                BTreeMap::new(),
                vec![read_finding(
                    "lang/",
                    format!("cannot read the folder: {error}"),
                )],
            );
        }
        Ok(_) => {}
    }
    let root = match fs::canonicalize(&lang_dir) {
        Ok(root) => root,
        Err(error) => {
            return present(
                BTreeMap::new(),
                vec![read_finding(
                    "lang/",
                    format!("cannot read the folder: {error}"),
                )],
            );
        }
    };
    if !root.is_dir() {
        return present(
            BTreeMap::new(),
            vec![read_finding(
                "lang/",
                "the folder is not a folder".to_string(),
            )],
        );
    }
    let inside = fs::canonicalize(pack_root).is_ok_and(|pack| root.starts_with(pack));
    if !inside {
        return present(
            BTreeMap::new(),
            vec![escape_finding(
                "lang/".to_string(),
                "the folder resolves outside the pack".to_string(),
            )],
        );
    }

    let mut findings = Vec::new();
    let mut dirs: Vec<(String, PathBuf)> = Vec::new();
    let entries = match fs::read_dir(&lang_dir) {
        Ok(entries) => entries,
        Err(error) => {
            return present(
                BTreeMap::new(),
                vec![read_finding(
                    "lang/",
                    format!("cannot read the folder: {error}"),
                )],
            );
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                findings.push(read_finding(
                    "lang/",
                    format!("cannot read one entry: {error}"),
                ));
                continue;
            }
        };
        let name = match entry.file_name().into_string() {
            Ok(name) => name,
            Err(name) => {
                findings.push(read_finding(
                    "lang/",
                    format!("`{}` is not a UTF-8 name", name.to_string_lossy()),
                ));
                continue;
            }
        };
        let path = entry.path();
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(error) => {
                findings.push(read_finding(
                    format!("lang/{name}"),
                    format!("cannot read: {error}"),
                ));
                continue;
            }
        };
        if kind.is_symlink() {
            let target = match fs::canonicalize(&path) {
                Ok(target) => target,
                Err(error) => {
                    findings.push(read_finding(
                        format!("lang/{name}"),
                        format!("cannot read: {error}"),
                    ));
                    continue;
                }
            };
            if !target.starts_with(&root) {
                let shown = if target.is_dir() {
                    format!("lang/{name}/")
                } else {
                    format!("lang/{name}")
                };
                findings.push(escape_finding(
                    shown,
                    "a link that resolves outside `lang/`".to_string(),
                ));
                continue;
            }
            if target.is_dir() {
                dirs.push((name, path));
            } else {
                findings.push(read_finding(
                    format!("lang/{name}"),
                    "a non-directory entry directly in `lang/`".to_string(),
                ));
            }
        } else if kind.is_dir() {
            dirs.push((name, path));
        } else {
            findings.push(read_finding(
                format!("lang/{name}"),
                "a non-directory entry directly in `lang/`".to_string(),
            ));
        }
    }
    dirs.sort_by(|left, right| left.0.cmp(&right.0));
    if dirs.len() > MAX_LANGUAGE_FOLDERS {
        findings.push(Finding::new(
            "lang/",
            Location::File,
            rules::LANG_CAP,
            format!(
                "the folder `lang/` holds {} language folders; the cap is {MAX_LANGUAGE_FOLDERS}",
                dirs.len()
            ),
        ));
        return present(BTreeMap::new(), findings);
    }

    let mut languages = BTreeMap::new();
    for (tag, path) in dirs {
        if !is_valid_tag(&tag) {
            findings.push(Finding::new(
                format!("lang/{tag}/"),
                Location::File,
                rules::LANG_TAG_INVALID,
                invalid_tag_message(&tag),
            ));
            continue;
        }
        if pack.is_some_and(|pack| pack.manifest.language == tag) {
            findings.push(Finding::new(
                format!("lang/{tag}/"),
                Location::File,
                rules::LANG_TAG_DUPLICATE_SOURCE,
                format!("language folder `{tag}` equals pack.ron's source language"),
            ));
            continue;
        }
        let folder = tag_folder(&tag);
        let source = match DirSource::open(&folder, &path) {
            Ok(source) => source,
            Err(errors) => {
                findings.extend(errors);
                continue;
            }
        };
        match load_tag(&tag, &folder, &source, pack) {
            Ok((language, warnings)) => {
                languages.insert(tag, language);
                findings.extend(warnings);
            }
            Err(errors) => findings.extend(errors),
        }
    }
    present(languages, findings)
}

pub(super) fn load_from(source: &dyn Source, pack: Option<&Pack>) -> LangOutcome {
    let escapes = FOLDER.check_paths(source);
    if has_error(&escapes) {
        return present(BTreeMap::new(), escapes);
    }
    let mut findings = Vec::new();
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in source.paths() {
        match path.split_once('/') {
            Some((tag, rest)) if !tag.is_empty() && !rest.is_empty() => {
                groups
                    .entry(tag.to_string())
                    .or_default()
                    .push(path.clone());
            }
            _ => findings.push(read_finding(
                source.display(path),
                "a non-directory entry directly in `lang/`".to_string(),
            )),
        }
    }
    if groups.len() > MAX_LANGUAGE_FOLDERS {
        findings.push(Finding::new(
            FOLDER.display(""),
            Location::File,
            rules::LANG_CAP,
            format!(
                "the folder `lang/` holds {} language folders; the cap is {MAX_LANGUAGE_FOLDERS}",
                groups.len()
            ),
        ));
        return present(BTreeMap::new(), findings);
    }
    let mut languages = BTreeMap::new();
    for (tag, paths) in groups {
        if !is_valid_tag(&tag) {
            findings.push(Finding::new(
                format!("lang/{tag}/"),
                Location::File,
                rules::LANG_TAG_INVALID,
                invalid_tag_message(&tag),
            ));
            continue;
        }
        if pack.is_some_and(|pack| pack.manifest.language == tag) {
            findings.push(Finding::new(
                format!("lang/{tag}/"),
                Location::File,
                rules::LANG_TAG_DUPLICATE_SOURCE,
                format!("language folder `{tag}` equals pack.ron's source language"),
            ));
            continue;
        }
        let folder = tag_folder(&tag);
        let tag_source = TagSource::new(source, &tag, &paths);
        match load_tag(&tag, &folder, &tag_source, pack) {
            Ok((language, warnings)) => {
                languages.insert(tag, language);
                findings.extend(warnings);
            }
            Err(errors) => findings.extend(errors),
        }
    }
    present(languages, findings)
}

struct TagSource<'a> {
    root: &'a dyn Source,
    paths: Vec<String>,
    full: BTreeMap<String, String>,
}

impl<'a> TagSource<'a> {
    fn new(root: &'a dyn Source, tag: &str, paths: &[String]) -> Self {
        let prefix = format!("{tag}/");
        let mut full = BTreeMap::new();
        for path in paths {
            let rel = path.strip_prefix(&prefix).unwrap_or(path).to_string();
            full.insert(rel, path.clone());
        }
        let paths = full.keys().cloned().collect();
        TagSource { root, paths, full }
    }
}

impl Source for TagSource<'_> {
    fn paths(&self) -> &[String] {
        &self.paths
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        let full = self
            .full
            .get(path)
            .ok_or_else(|| format!("`{path}` is not a file in the folder"))?;
        self.root.read(full)
    }

    fn size(&self, path: &str) -> u64 {
        self.full.get(path).map_or(0, |full| self.root.size(full))
    }

    fn display(&self, path: &str) -> String {
        match self.full.get(path) {
            Some(full) => self.root.display(full),
            None => format!("lang/{path}"),
        }
    }
}

fn read_finding(file: impl Into<String>, message: String) -> Finding {
    Finding::new(file, Location::File, rules::LANG_FILE_READ, message)
}

fn escape_finding(file: String, message: String) -> Finding {
    Finding::new(file, Location::File, rules::LANG_PATH_ESCAPE, message)
}
