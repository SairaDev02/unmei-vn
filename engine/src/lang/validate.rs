use std::collections::{BTreeSet, HashMap};

use crate::content::Speakers;
use crate::copy;
use crate::finding::{rules, Finding, Location};

use super::caps::{MAX_COPY_CHARS, MAX_SPEAKER_ENTRIES, MAX_VALUE_ENTRIES, MAX_VALUE_KEYS};
use super::file::LanguageFile;
use super::placeholders::placeholders;

pub(super) fn fields(
    language: &LanguageFile,
    file: &str,
    cast: Option<&Speakers<'_>>,
    findings: &mut Vec<Finding>,
) {
    check_speakers(language, file, cast, findings);
    caps(language, file, findings);
    copy(language, file, findings);
}

fn check_speakers(
    language: &LanguageFile,
    file: &str,
    cast: Option<&Speakers<'_>>,
    findings: &mut Vec<Finding>,
) {
    let keys: Vec<&String> = language.speakers.keys().collect();
    for key in &keys {
        if key.eq_ignore_ascii_case("Narrator") {
            findings.push(Finding::new(
                file,
                Location::Field(format!("speakers.{key}")),
                rules::LANG_PARSE,
                format!("`{key}` names the narrator, which has no name tab"),
            ));
        }
    }
    let empty = HashMap::new();
    let cast = match cast {
        Some(cast) => cast,
        None => &Speakers::new(&empty),
    };
    for (index, key) in keys.iter().enumerate() {
        if key.eq_ignore_ascii_case("Narrator") {
            continue;
        }
        if let Some(earlier) = keys[..index]
            .iter()
            .find(|earlier| !earlier.eq_ignore_ascii_case("Narrator") && cast.applies(key, earlier))
        {
            findings.push(Finding::new(
                file,
                Location::Field(format!("speakers.{key}")),
                rules::LANG_PARSE,
                format!("the speaker keys `{earlier}` and `{key}` name the same speaker"),
            ));
        }
    }
}

fn caps(language: &LanguageFile, file: &str, findings: &mut Vec<Finding>) {
    if language.speakers.len() > MAX_SPEAKER_ENTRIES {
        findings.push(cap(
            file,
            "speakers",
            format!(
                "speakers holds {} entries; the cap is {MAX_SPEAKER_ENTRIES}",
                language.speakers.len()
            ),
        ));
    }
    if language.values.len() > MAX_VALUE_KEYS {
        findings.push(cap(
            file,
            "values",
            format!(
                "values holds {} state keys; the cap is {MAX_VALUE_KEYS}",
                language.values.len()
            ),
        ));
    }
    for (key, entries) in &language.values {
        if entries.len() > MAX_VALUE_ENTRIES {
            findings.push(cap(
                file,
                &format!("values[\"{key}\"]"),
                format!(
                    "values for `{key}` holds {} entries; the cap is {MAX_VALUE_ENTRIES}",
                    entries.len()
                ),
            ));
        }
    }
}

fn copy(language: &LanguageFile, file: &str, findings: &mut Vec<Finding>) {
    for (id, text) in &language.copy {
        let path = format!("copy[\"{id}\"]");
        let Some(key) = copy::key(id) else {
            findings.push(Finding::new(
                file,
                Location::Field(path),
                rules::LANG_COPY_UNKNOWN,
                format!("the copy table has no key `{id}`"),
            ));
            continue;
        };
        let length = text.chars().count();
        if length > MAX_COPY_CHARS {
            findings.push(Finding::new(
                file,
                Location::Field(path.clone()),
                rules::LANG_CAP,
                format!(
                    "the override of `{id}` is {length} characters; the cap is {MAX_COPY_CHARS}"
                ),
            ));
        }
        let found = match placeholders(text) {
            Ok(found) => found,
            Err(reason) => {
                findings.push(Finding::new(
                    file,
                    Location::Field(path),
                    rules::LANG_PLACEHOLDER,
                    format!("the override of `{id}` has a malformed placeholder: {reason}"),
                ));
                continue;
            }
        };
        let declared: BTreeSet<&str> = key.placeholders.iter().copied().collect();
        let found_refs: BTreeSet<&str> = found.iter().map(String::as_str).collect();
        for missing in declared.difference(&found_refs) {
            findings.push(Finding::new(
                file,
                Location::Field(path.clone()),
                rules::LANG_PLACEHOLDER,
                format!("the override of `{id}` drops the placeholder `{{{missing}}}`"),
            ));
        }
        for extra in found_refs.difference(&declared) {
            findings.push(Finding::new(
                file,
                Location::Field(path.clone()),
                rules::LANG_PLACEHOLDER,
                format!(
                    "the override of `{id}` names the placeholder `{{{extra}}}`, which the key does not declare"
                ),
            ));
        }
    }
}

fn cap(file: &str, path: &str, message: String) -> Finding {
    Finding::new(
        file,
        Location::Field(path.to_string()),
        rules::LANG_CAP,
        message,
    )
}
