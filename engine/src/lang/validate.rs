use std::collections::HashMap;

use crate::content::Speakers;
use crate::finding::{rules, Finding, Location};

use super::caps::{MAX_COPY_CHARS, MAX_SPEAKER_ENTRIES, MAX_VALUE_ENTRIES, MAX_VALUE_KEYS};
use super::file::LanguageFile;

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
    let keys: Vec<&String> = keys
        .into_iter()
        .filter(|key| !key.eq_ignore_ascii_case("Narrator"))
        .collect();
    for (key, earlier) in keys.iter().zip(crate::content::collisions(&keys, cast)) {
        if let Some(earlier) = earlier {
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
    crate::copy::check_overrides(
        file,
        &language.copy,
        &crate::copy::OverrideRules {
            unknown: rules::LANG_COPY_UNKNOWN,
            cap: rules::LANG_CAP,
            placeholder: rules::LANG_PLACEHOLDER,
            max_chars: MAX_COPY_CHARS,
            strict: true,
        },
        findings,
    );
}

fn cap(file: &str, path: &str, message: String) -> Finding {
    Finding::new(
        file,
        Location::Field(path.to_string()),
        rules::LANG_CAP,
        message,
    )
}
