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
//! guide's text, then each voice's — and each pass ends the profile when it found
//! an error, so a folder that breaks a cap is never read on and a profile at a
//! version this build does not read is never judged further. §2's duplicate-key
//! rule is the one pass that also needs the pack: [`load_with_cast`] is the entry
//! point that has it, and [`load`] reads the folder alone.
//!
//! The rules stay authored until a pack is at hand, because a `scenes` filter
//! names the pack's scenes: [`findings`] validates them against the pack and
//! lints its say-lines, and [`Linter`] is the same judgement for the lines a
//! draft produces.

mod caps;
mod lint;
mod profile;
mod source;
mod voices;

use std::collections::BTreeMap;
use std::path::Path;

use crate::content::{Pack, Speakers};
use crate::finding::{rules, sort_findings, Finding, Severity};
use crate::plugin_folder::{FileCaps, Folder, Rules};

pub use self::caps::{
    MAX_FILES, MAX_FILE_BYTES, MAX_LIST_ENTRIES, MAX_RULES, MAX_SAMPLES, MAX_TOTAL_BYTES,
    MAX_VOICES,
};
pub use self::lint::{Break, Linter, MAX_MESSAGE_CHARS, MAX_REGEX_BYTES, MAX_REGEX_CHARS};
pub use self::profile::{Rule, FORMAT_VERSION};
pub use self::source::{MemorySource, Source};
pub use self::voices::{voice_findings, Voice};

/// The folder a profile lives in, relative to the pack root: its name, the rules
/// it reports and the file-level caps of §7.
pub(super) const FOLDER: Folder = Folder::new(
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

/// A profile that passed every file rule: the style guide's text, every voice's
/// resolved guidance, and the rules as the profile authored them. The rules that
/// judge a lint rule's own fields belong to the tickets that evaluate them, so
/// this outcome carries their authored shape unchanged.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthorProfile {
    /// The style guide's text, when the profile names one.
    pub style_guide: Option<StyleGuide>,
    /// Every voice's resolved guidance and samples, by the key the speaker
    /// match resolves.
    pub voices: BTreeMap<String, Voice>,
    /// Every lint rule, in the order the profile lists them.
    pub rules: Vec<Rule>,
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
/// This is the folder alone: §2's duplicate-key rule needs the pack's cast to
/// resolve two keys that name one speaker, so it is [`load_with_cast`]'s.
pub fn load(pack_root: &Path) -> ProfileOutcome {
    open_cast(pack_root, None)
}

/// Read the profile with the pack's cast, which completes §2's duplicate-key
/// rule. `unmei author draft` reads the profile this way before any provider
/// call, so a profile the check rejects never reaches a draft (spec §11 rule 14).
pub fn load_with_cast(pack_root: &Path, cast: &Speakers<'_>) -> ProfileOutcome {
    open_cast(pack_root, Some(cast))
}

fn open_cast(pack_root: &Path, cast: Option<&Speakers<'_>>) -> ProfileOutcome {
    match FOLDER.open(pack_root) {
        Ok(Some(source)) => load_from_cast(&source, cast),
        Ok(None) => ProfileOutcome::Absent,
        Err(findings) => ProfileOutcome::failed(findings),
    }
}

/// Run every file rule over one source (spec §7, §8).
pub fn load_from(source: &dyn Source) -> ProfileOutcome {
    load_from_cast(source, None)
}

/// [`load_from`] with the pack's cast, for a profile a caller holds in memory.
pub fn load_from_with_cast(source: &dyn Source, cast: &Speakers<'_>) -> ProfileOutcome {
    load_from_cast(source, Some(cast))
}

fn load_from_cast(source: &dyn Source, cast: Option<&Speakers<'_>>) -> ProfileOutcome {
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

    caps::check_profile(&profile, &source.display(profile::FILE), &mut findings);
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

    let Some(voices) = voices::resolve(&profile, source, cast, &mut findings) else {
        return ProfileOutcome::failed(findings);
    };
    ProfileOutcome::Loaded(AuthorProfile {
        style_guide,
        voices,
        rules: profile.rules,
    })
}

/// Every finding a loaded pack gives a loaded profile (spec §2, §3, §6): an
/// invalid rule or a voice two keys name twice, else the lint of every say-line
/// beside the voices no line matches. An `author.*` error reports alone, so no
/// lint warning and no unmatched voice sits beside it (§11 rule 10).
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
