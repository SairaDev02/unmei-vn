//! `author/profile.ron`: the profile's types and the rules its own file obeys
//! (authoring-profile spec §1, §3, §7).
//!
//! The profile is the folder's entry point — the file that says which format
//! version the `author/` folder is written in — so its rules decide whether the
//! rest of the folder is read at all. Every field is typed here, including the
//! parts later tickets judge: a field the format does not accept at all is a
//! parse failure, while a field its kind does not take reads fine and is the
//! rule check's to report. The one path the profile names is confinement-checked
//! here, before anything opens it.

use std::collections::BTreeMap;

use crate::finding::{rules, Finding, Location};
use crate::plugin_folder::{check_relative, Source};

use super::FOLDER;

/// The profile's file, relative to the author folder.
pub(super) const FILE: &str = "profile.ron";

/// The format version this build reads, matched exactly (spec §1).
pub const FORMAT_VERSION: u32 = 1;

/// `author/profile.ron`.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// The profile format's version. Any other value fails the profile, and the
    /// message names this one.
    pub format_version: u32,
    /// The Markdown file inside `author/` sent on every draft.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub style_guide: Option<String>,
    /// How each speaker talks, by the key the speaker match resolves.
    #[serde(default)]
    pub voices: BTreeMap<String, Voice>,
    /// The lint rules, in the order the profile lists them.
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Per-language translation guidance, glossaries and lint rules.
    #[serde(default)]
    pub translations: BTreeMap<String, Translation>,
}

/// One translation entry in `author/profile.ron` (language-pack spec §11).
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Translation {
    /// A Markdown file inside `author/` with the translation guidance.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub file: Option<String>,
    /// The translation guidance written in the profile.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub text: Option<String>,
    /// Source term to target term.
    #[serde(default)]
    pub glossary: BTreeMap<String, String>,
    /// The translation's lint rules, in the order the profile lists them.
    #[serde(default)]
    pub rules: Vec<Rule>,
}

/// How one speaker talks (spec §2): exactly one of a Markdown file inside
/// `author/` and an inline string, plus optional example say-lines.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Voice {
    /// A Markdown file inside `author/`.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub file: Option<String>,
    /// The guidance itself, written in the profile.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub text: Option<String>,
    /// Example say-line texts.
    #[serde(default)]
    pub samples: Vec<String>,
}

/// One lint rule (spec §3): its `kind`, that kind's fields, its two filters and
/// its scope.
///
/// Every kind's fields share one type, so a field its kind does not take reads
/// into the profile and is reported as an invalid rule rather than as invalid
/// RON, and a kind this build does not know reads as its authored name. The
/// values are the spellings the profile authored: a `punctuation` setting and a
/// `kind` are judged where they are used, so a name this build does not know is
/// an invalid rule and never a parse failure. A field is `Some` exactly when the
/// profile sets it, its booleans included, so a rule that carries another
/// kind's field is caught however that field is set; the evaluation supplies
/// each field's default.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// One of spec §3's kinds.
    pub kind: String,
    /// `max_length`: the most Unicode scalar values a line may hold.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub max: Option<u32>,
    /// `banned`: the entries to reject.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub words: Option<Vec<String>>,
    /// `banned`: whether an entry matches only the spelling it is written in.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub case_sensitive: Option<bool>,
    /// `banned`: whether an entry matches at word boundaries only.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub whole_words: Option<bool>,
    /// `speakers`: the speaker keys a line may use.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub allowed: Option<Vec<String>>,
    /// `punctuation`: the one allowed ellipsis form.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub ellipsis: Option<String>,
    /// `punctuation`: the one allowed dash form.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub dash: Option<String>,
    /// `punctuation`: the one allowed double quotation mark form.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub quotes: Option<String>,
    /// `punctuation`: the one allowed apostrophe form.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub apostrophe: Option<String>,
    /// `pattern`: the expression a line may not match.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub regex: Option<String>,
    /// `pattern`: the finding's message, at most 200 characters.
    #[serde(default, deserialize_with = "crate::pack_ron::some")]
    pub message: Option<String>,
    /// The speaker keys this rule applies to.
    #[serde(default)]
    pub speakers: Vec<String>,
    /// The scene ids this rule applies to.
    #[serde(default)]
    pub scenes: Vec<String>,
    /// Whether the check lints with this rule; `false` shapes drafts only.
    #[serde(default = "yes")]
    pub in_check: bool,
}

fn yes() -> bool {
    true
}

/// Where one entry's guidance comes from, judged before anything is opened.
pub(super) enum Guidance<'a> {
    File(&'a str),
    Text(&'a str),
    None,
}

/// Judge one entry's `file`/`text` pair: at most one, and a named file confined
/// to `author/`. `kind` and `key` name the entry in a finding (`voice \`ace`\`)
/// and its field path (`voices.ace`); `exactly_one` is a voice's rule, while a
/// translation may give neither.
pub(super) fn guidance<'a>(
    file: Option<&'a str>,
    text: Option<&'a str>,
    shown: &str,
    kind: &str,
    key: &str,
    exactly_one: bool,
    findings: &mut Vec<Finding>,
) -> Option<Guidance<'a>> {
    let path = format!("{kind}s.{key}");
    match (file, text) {
        (Some(named), None) => match check_relative(named) {
            Ok(()) => Some(Guidance::File(named)),
            Err(reason) => {
                findings.push(Finding::new(
                    shown,
                    Location::Field(format!("{path}.file")),
                    rules::AUTHOR_PATH_ESCAPE,
                    reason,
                ));
                None
            }
        },
        (None, Some(text)) => Some(Guidance::Text(text)),
        (None, None) if !exactly_one => Some(Guidance::None),
        (None, None) => {
            findings.push(Finding::new(
                shown,
                Location::Field(path),
                rules::AUTHOR_PARSE,
                format!("{kind} `{key}` gives neither a file nor a text; it takes exactly one"),
            ));
            None
        }
        (Some(_), Some(_)) => {
            let takes = if exactly_one {
                "exactly one"
            } else {
                "at most one"
            };
            findings.push(Finding::new(
                shown,
                Location::Field(path),
                rules::AUTHOR_PARSE,
                format!("{kind} `{key}` gives both a file and a text; it takes {takes}"),
            ));
            None
        }
    }
}

/// Read and judge `author/profile.ron`, returning the profile the later passes
/// read. `None` means the profile failed, so the folder is never read on.
pub(super) fn check(source: &dyn Source, findings: &mut Vec<Finding>) -> Option<Profile> {
    let file = source.display(FILE);
    if !FOLDER.require(source, FILE, findings) {
        return None;
    }
    // A missing file is the folder's own message above; every other read or
    // parse failure is the reader's, exactly as it is for the folder's other
    // files.
    let value = FOLDER.read_ron(source, FILE, "profile", findings)?;

    let profile: Profile = match value.into_rust() {
        Ok(profile) => profile,
        Err(error) => {
            findings.push(Finding::new(
                file,
                Location::File,
                rules::AUTHOR_PARSE,
                format!("invalid RON: {error}"),
            ));
            return None;
        }
    };

    // A version this build does not read says nothing about the rest of the
    // file's shape, so no later rule runs on it.
    if profile.format_version != FORMAT_VERSION {
        findings.push(Finding::new(
            file,
            Location::Field("format_version".to_string()),
            rules::AUTHOR_VERSION,
            format!(
                "format_version is {}; this build reads version {FORMAT_VERSION}",
                profile.format_version
            ),
        ));
        return None;
    }

    if let Some(named) = profile.style_guide.as_deref() {
        if let Err(reason) = check_relative(named) {
            findings.push(Finding::new(
                file.clone(),
                Location::Field("style_guide".to_string()),
                rules::AUTHOR_PATH_ESCAPE,
                reason,
            ));
        }
    }
    let mut tags_ok = true;
    for tag in profile.translations.keys() {
        if !crate::lang::is_valid_tag(tag) {
            findings.push(Finding::new(
                file.clone(),
                Location::Field(format!("translations.{tag}")),
                rules::AUTHOR_PARSE,
                crate::lang::invalid_tag_message(tag),
            ));
            tags_ok = false;
        }
    }
    if !tags_ok {
        return None;
    }
    Some(profile)
}
