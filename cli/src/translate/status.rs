use std::fmt::Write as _;
use std::path::Path;

use unmei_engine::content::{Pack, Speakers};
use unmei_engine::finding::{rules, Finding, Severity};
use unmei_engine::lang::{
    invalid_tag_message, Completeness, LangOutcome, LanguagePack, LanguageTag,
};
use unmei_engine::LoadedPack;

use super::files::{MetaFile, SceneFile};
use super::plan::{
    is_meta_translated, is_scene_translated, meta_source_entries, scene_entries, DraftEntry,
};

fn meta_for(language: &LanguagePack) -> MetaFile {
    MetaFile {
        format_version: 1,
        name: language.name.clone(),
        pack_name: language.pack_name.clone(),
        tagline: language.tagline.clone(),
        speakers: language.speakers.clone(),
        values: language.values.clone(),
        copy: language.copy.clone(),
    }
}

fn missing_entries(pack: &Pack, meta: &MetaFile, language: Option<&LanguagePack>) -> Vec<String> {
    let speakers = Speakers::new(&pack.npcs);
    let mut missing = Vec::new();
    for entry in meta_source_entries(pack, Some(meta), false) {
        if matches!(
            entry,
            DraftEntry::PackName { .. } | DraftEntry::Tagline { .. } | DraftEntry::Speaker { .. }
        ) && !is_meta_translated(&entry, meta, &speakers)
        {
            missing.push(entry.label());
        }
    }
    let mut scene_ids: Vec<&String> = pack.scenes.keys().collect();
    scene_ids.sort();
    for scene_id in scene_ids {
        let entries = scene_entries(&pack.scenes[scene_id]);
        let existing = language
            .and_then(|language| language.scenes.get(scene_id))
            .map(|translation| SceneFile {
                say: translation.say.clone(),
                choices: translation.choices.clone(),
            })
            .unwrap_or_default();
        for entry in entries {
            if !is_scene_translated(&entry, &existing) {
                missing.push(format!("{scene_id}: {}", entry.label()));
            }
        }
    }
    missing
}

fn render_report(
    tag: &str,
    name: Option<&str>,
    completeness: Completeness,
    missing: &[String],
    stale: &[Finding],
) -> String {
    let mut out = String::new();
    match name {
        Some(name) => {
            let _ = writeln!(
                out,
                "{tag} ({name}): {}/{} entries translated ({}%)",
                completeness.translated, completeness.total, completeness.percent
            );
        }
        None => {
            let _ = writeln!(
                out,
                "{tag}: {}/{} entries translated ({}%)",
                completeness.translated, completeness.total, completeness.percent
            );
        }
    }
    if !missing.is_empty() {
        out.push_str("  missing:\n");
        for entry in missing {
            let _ = writeln!(out, "    - {entry}");
        }
    }
    if !stale.is_empty() {
        out.push_str("  stale:\n");
        for finding in stale {
            let _ = writeln!(out, "    - {finding}");
        }
    }
    out
}

fn stale_for<'a>(findings: &'a [Finding], tag: &str) -> Vec<&'a Finding> {
    let prefix = format!("lang/{tag}/");
    findings
        .iter()
        .filter(|finding| finding.rule == rules::LANG_STALE && finding.file.starts_with(&prefix))
        .collect()
}

fn error_findings(outcome: &LangOutcome, only: Option<&str>) -> Vec<Finding> {
    outcome
        .findings()
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .filter(|finding| match only {
            Some(tag) => finding.file.starts_with(&format!("lang/{tag}/")),
            None => true,
        })
        .cloned()
        .collect()
}

/// The `--status` report from an already-loaded pack.
pub fn status_report(loaded: &LoadedPack, only: Option<&str>) -> Result<String, String> {
    render_status(&loaded.pack, &loaded.pack.root, only)
}

pub fn render_status(pack: &Pack, root: &Path, only: Option<&str>) -> Result<String, String> {
    if let Some(tag) = only {
        if LanguageTag::parse(tag).is_none() {
            return Err(invalid_tag_message(tag));
        }
        if pack.manifest.language == tag {
            return Err(format!(
                "language folder `{tag}` equals pack.ron's source language"
            ));
        }
    }
    let outcome = crate::loads::languages(root, Some(pack));
    let mut out = String::new();
    let errors = error_findings(&outcome, only);
    if let Some(tag) = only {
        if let Some(language) = outcome.language(tag) {
            let meta = meta_for(language);
            let missing = missing_entries(pack, &meta, Some(language));
            let stale = stale_for(outcome.findings(), tag);
            let stale_owned: Vec<Finding> = stale.into_iter().cloned().collect();
            out.push_str(&render_report(
                tag,
                Some(&language.name),
                language.completeness,
                &missing,
                &stale_owned,
            ));
            return Ok(out);
        }
        if !errors.is_empty() {
            for finding in &errors {
                let _ = writeln!(out, "{}", finding.text_line());
            }
            return Ok(out);
        }
        let meta = MetaFile::minimal(tag);
        let missing = missing_entries(pack, &meta, None);
        let total = missing.len();
        let completeness = Completeness::new(0, total);
        out.push_str(&render_report(tag, None, completeness, &missing, &[]));
        return Ok(out);
    }

    let languages = outcome.languages();
    if let Some(languages) = languages {
        for (tag, language) in languages {
            let meta = meta_for(language);
            let missing = missing_entries(pack, &meta, Some(language));
            let stale: Vec<Finding> = stale_for(outcome.findings(), tag.as_str())
                .into_iter()
                .cloned()
                .collect();
            out.push_str(&render_report(
                tag.as_str(),
                Some(&language.name),
                language.completeness,
                &missing,
                &stale,
            ));
        }
    }
    if languages.is_none_or(|languages| languages.is_empty()) && errors.is_empty() {
        out.push_str("No language packs.\n");
    }
    for finding in &errors {
        let _ = writeln!(out, "{}", finding.text_line());
    }
    Ok(out)
}
