//! The pack's authoring profile: the optional `author/` folder, the
//! `profile.ron` it holds, the style guide that file names and the file rules
//! that decide whether an author command or the check reads it
//! (authoring-profile spec §1, §4, §6, §7).
//!
//! The module is Bevy-free, and the profile has its own entry point: the
//! player's boot, a Keiko take and `--preview` never read `author/`, and
//! [`crate::load_pack`] does not either. `unmei-play --check` and
//! `unmei author draft` both call [`load`], so a rule means the same in both.
//!
//! The passes run in one order — §7's confinement over the source's paths, the
//! folder's file caps, the profile and its version, its own caps, the style
//! guide's text, then its rules and its voices together — and each pass ends the
//! profile when it found an error, so a folder that breaks a cap is never read on
//! and a profile at a version this build does not read is never judged further.
//! The rules and the voices are the profile file's own content, so each reports
//! beside the other and an author fixes every error in one pass. A profile whose
//! rule is invalid is a failed outcome rather than a loaded one, so no caller can
//! draft over a rule the check rejects.
//!
//! What the profile needs from the pack — §2's speaker match for a voice key,
//! its duplicate-key rule, and the scene ids §3's `scenes` filters name —
//! reaches the load as one optional pack. [`findings`] then judges a loaded
//! pack's say-lines with the rules that load accepted, and [`Linter`] is the same
//! judgement for the lines a draft produces.

mod caps;
mod lint;
mod profile;
mod translations;
mod voices;

use std::collections::BTreeMap;
use std::path::Path;

use crate::content::{Pack, Speakers};
use crate::finding::{rules, sort_findings, Finding, Severity};
use crate::plugin_folder::{FileCaps, Folder, Rules};

pub use self::caps::{
    MAX_FILES, MAX_FILE_BYTES, MAX_GLOSSARY_ENTRIES, MAX_LIST_ENTRIES, MAX_RULES, MAX_SAMPLES,
    MAX_TOTAL_BYTES, MAX_TRANSLATIONS, MAX_TRANSLATION_RULES, MAX_VOICES,
};
pub use self::lint::{Break, Linter, MAX_MESSAGE_CHARS, MAX_REGEX_BYTES, MAX_REGEX_CHARS};
pub use self::profile::{Rule, FORMAT_VERSION};
pub use self::voices::{voice_findings, Voice};
pub use crate::plugin_folder::{MemorySource, Source};

/// The folder a profile lives in, relative to the pack root: its name, the rules
/// it reports and the file-level caps of §7.
pub const FOLDER: Folder = Folder::new(
    "author",
    Rules {
        file_read: rules::AUTHOR_FILE_READ,
        parse: rules::AUTHOR_PARSE,
        version: rules::AUTHOR_VERSION,
        path_escape: rules::AUTHOR_PATH_ESCAPE,
        cap: rules::AUTHOR_CAP,
    },
    FileCaps {
        files: caps::MAX_FILES,
        file_bytes: caps::MAX_FILE_BYTES,
        total_bytes: caps::MAX_TOTAL_BYTES,
    },
);

/// The style guide the profile names (spec §2), read from the folder that holds
/// it.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleGuide {
    /// The pack-relative file, such as `author/style.md`.
    pub file: String,
    /// The Markdown an author command sends on every draft.
    pub text: String,
}

/// A profile that passed every file rule and every rule's own fields: the style
/// guide's text, every voice's resolved guidance, and both shapes of its rules.
/// `rules` is the source — the fields exactly as the profile authored them, which
/// the caps and the prompt read — and `validated` is the compiled result the lint
/// evaluates, built once when the profile loaded so no later caller can refuse a
/// rule or read a rule's fields twice.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthorProfile {
    /// The style guide's text, when the profile names one.
    pub style_guide: Option<StyleGuide>,
    /// Every voice's resolved guidance and samples, by the key the speaker
    /// match resolves.
    pub voices: BTreeMap<String, Voice>,
    /// Every lint rule, in the order the profile lists them.
    pub rules: Vec<Rule>,
    /// Per-language translation guidance, glossaries and lint rules, by tag.
    pub translations: BTreeMap<String, TranslationProfile>,
    /// The same rules compiled for the lint, validated when the profile loaded.
    validated: Vec<lint::ValidatedRule>,
}

/// One translation entry's resolved guidance, glossary and rules
/// (language-pack spec §11).
#[derive(Clone, Debug, PartialEq)]
pub struct TranslationProfile {
    /// The resolved guidance, when the entry gives `file` or `text`.
    pub guidance: Option<TranslationGuidance>,
    /// Source term to target term.
    pub glossary: BTreeMap<String, String>,
    /// The lint rules, in the order the profile lists them.
    pub rules: Vec<Rule>,
    /// The same rules compiled for the lint, validated when the profile loaded.
    validated: Vec<lint::ValidatedRule>,
}

/// A translation entry's resolved guidance text and the file it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct TranslationGuidance {
    /// The pack-relative file the profile named, or `None` for inline text.
    pub file: Option<String>,
    /// The guidance text a translation command sends.
    pub text: String,
}

/// What a pack's `author/` folder gives its author commands and the check
/// (spec §1, §6): no folder at all, a profile this build reads, or the findings
/// that stopped it.
#[derive(Clone, Debug, PartialEq)]
pub enum ProfileOutcome {
    /// The pack has no `author/` folder, which is not a failure.
    Absent,
    /// The profile passed every file rule.
    Loaded(AuthorProfile),
    /// The profile's findings, in the order the check reports them.
    Failed(Vec<Finding>),
}

impl ProfileOutcome {
    /// The profile's findings: none when it is absent or loaded. Every file rule
    /// is an error (spec §8), so a loaded profile keeps none.
    pub fn findings(&self) -> &[Finding] {
        match self {
            ProfileOutcome::Absent | ProfileOutcome::Loaded(_) => &[],
            ProfileOutcome::Failed(findings) => findings,
        }
    }

    /// The profile an author command reads, when it loaded.
    pub fn profile(&self) -> Option<&AuthorProfile> {
        match self {
            ProfileOutcome::Loaded(profile) => Some(profile),
            ProfileOutcome::Absent | ProfileOutcome::Failed(_) => None,
        }
    }

    fn failed(mut findings: Vec<Finding>) -> Self {
        sort_findings(&mut findings);
        ProfileOutcome::Failed(findings)
    }
}

/// Read the profile in `pack_root`'s `author/` folder (spec §1, §4).
///
/// `pack` is what the profile needs from the pack: §2's speaker match for a
/// voice key, that match's duplicate-key rule, and the scene ids §3's `scenes`
/// filters name. A caller that could not load the pack passes `None`; the
/// folder's own rules still run, and the checks that need a pack are not judged.
pub fn load(pack_root: &Path, pack: Option<&Pack>) -> ProfileOutcome {
    match FOLDER.open(pack_root) {
        Ok(Some(source)) => load_from(&source, pack),
        Ok(None) => ProfileOutcome::Absent,
        Err(findings) => ProfileOutcome::failed(findings),
    }
}

/// Run every file rule and every rule's own fields over one source (spec §7,
/// §8), for a profile a caller holds in memory or has just walked. The rules and
/// the voices are the profile file's own content, so each reports beside the
/// other and an author fixes every error in one pass.
pub fn load_from(source: &dyn Source, pack: Option<&Pack>) -> ProfileOutcome {
    // §7's confinement comes first: a path is checked before any file it names
    // is opened, and a source still holding one that leaves the folder stops
    // here.
    let findings = FOLDER.check_paths(source);
    if !findings.is_empty() {
        return ProfileOutcome::failed(findings);
    }

    let mut findings = Vec::new();
    caps::check_files(source, &mut findings);
    // The passes after this one open files, and a folder over a cap is exactly
    // what the caps say not to open.
    if !findings.is_empty() {
        return ProfileOutcome::failed(findings);
    }

    let Some(profile) = profile::check(source, &mut findings) else {
        return ProfileOutcome::failed(findings);
    };
    if !findings.is_empty() {
        return ProfileOutcome::failed(findings);
    }

    let file = source.display(profile::FILE);
    caps::check_profile(&profile, &file, &mut findings);
    if !findings.is_empty() {
        return ProfileOutcome::failed(findings);
    }

    let style_guide = match profile.style_guide.as_deref() {
        None => None,
        Some(path) => {
            let text = FOLDER.read_text(source, path, "style guide", &mut findings);
            text.map(|text| StyleGuide {
                file: source.display(path),
                text,
            })
        }
    };
    if !findings.is_empty() {
        return ProfileOutcome::failed(findings);
    }

    let validated = lint::validate(&profile, pack, &file, &mut findings);
    let cast = pack.map(|pack| Speakers::new(&pack.npcs));
    let mut voice_findings = Vec::new();
    let voices = voices::resolve(&profile, source, cast.as_ref(), &mut voice_findings);
    findings.append(&mut voice_findings);
    let translations = translations::resolve(&profile, source, &mut findings);
    let (Some(validated), Some(voices), Some(translations)) = (validated, voices, translations)
    else {
        return ProfileOutcome::failed(findings);
    };
    let lint::ValidatedRules {
        source: validated,
        translations: mut translation_rules,
    } = validated;
    let translations = translations
        .into_iter()
        .map(|(tag, resolved)| {
            let validated = translation_rules.remove(&tag).unwrap_or_default();
            (
                tag,
                TranslationProfile {
                    guidance: resolved.guidance,
                    glossary: resolved.glossary,
                    rules: resolved.rules,
                    validated,
                },
            )
        })
        .collect();
    ProfileOutcome::Loaded(AuthorProfile {
        style_guide,
        voices,
        rules: profile.rules,
        translations,
        validated,
    })
}

/// The lint findings a loaded set of languages gives a loaded profile: every
/// say-line of every valid `lang/<tag>/scenes/*.ron` is linted by the rules of
/// its `translations.<tag>` entry in check (language-pack spec §11, §14 rule
/// 13). A break is a warning on the translation scene file and key, and never
/// fails the pack.
pub fn translation_findings(
    profile: &AuthorProfile,
    pack: &Pack,
    languages: &crate::lang::LangOutcome,
) -> Vec<Finding> {
    lint::translation_findings(profile, pack, languages)
}

/// Every finding a loaded pack gives a loaded profile (spec §2, §3, §6): a voice
/// two keys name twice, else the lint of every say-line beside the voices no
/// line matches. An `author.*` error reports alone, so no lint warning and no
/// unmatched voice sits beside it (§11 rule 10).
pub fn findings(profile: &AuthorProfile, pack: &Pack) -> Vec<Finding> {
    let mut findings = voice_findings(profile, pack);
    findings.extend(lint::findings(profile, pack));
    if findings
        .iter()
        .any(|finding| finding.severity == Severity::Error)
    {
        findings.retain(|finding| finding.severity == Severity::Error);
    }
    sort_findings(&mut findings);
    findings
}
