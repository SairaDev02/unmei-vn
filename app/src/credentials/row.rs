//! Key shape validation, redacted fingerprinting, and renderable Decisions key
//! row state.

use std::path::{Path, PathBuf};

use bevy::prelude::Resource;
use unmei_engine::copy;

/// The env note the key row shows while `NANOGPT_API_KEY` is set
/// (`docs/title-and-menu.md` § Decisions settings §4.1).
pub const ENV_NOTE: &str = copy::text("settings.key.env-note");

/// The shortest value the local shape check accepts; the ping, not this check,
/// decides whether a key works.
pub const MIN_KEY_LENGTH: usize = 16;

/// How many trailing characters a NanoGPT key's fingerprint shows.
pub const FINGERPRINT_SUFFIX: usize = 4;
/// How many characters any other key's fingerprint shows at each end.
pub const FINGERPRINT_ENDS: usize = 2;

/// The placeholder the empty Not-set field shows
/// (`docs/title-and-menu.md` § Decisions settings §4.1).
pub const KEY_PLACEHOLDER: &str = copy::text("settings.key.placeholder");

/// The prefix a NanoGPT key (`sk-nano-<uuid>`) shows in full: the provider's
/// fixed marker, never any of the random part.
pub const NANOGPT_KEY_PREFIX: &str = "sk-nano-";

/// The local, free shape check: after trimming, a key must be non-empty,
/// at least [`MIN_KEY_LENGTH`] characters, and every character ASCII graphic —
/// so no space, newline, control character or non-ASCII byte can hide in it.
/// This rejects obvious non-secrets without a network round-trip; it never
/// claims a key works.
pub fn shape_ok(key: &str) -> bool {
    key.len() >= MIN_KEY_LENGTH && key.bytes().all(|byte| byte.is_ascii_graphic())
}

/// The only rendering of a key anywhere: `sk-nano-`, `…` and the last 4 for a
/// NanoGPT key, else the first ≤2 characters, `…` and the last 2. The slices
/// are disjoint, so a short value is truncated rather than repeated and
/// nothing beyond those bounds is ever produced.
pub fn fingerprint(key: &str) -> String {
    let characters: Vec<char> = key.chars().collect();
    let (prefix_len, suffix_max) = if key.starts_with(NANOGPT_KEY_PREFIX) {
        (NANOGPT_KEY_PREFIX.len(), FINGERPRINT_SUFFIX)
    } else {
        (characters.len().min(FINGERPRINT_ENDS), FINGERPRINT_ENDS)
    };
    let suffix_len = (characters.len() - prefix_len).min(suffix_max);
    let prefix: String = characters[..prefix_len].iter().collect();
    let suffix: String = characters[characters.len() - suffix_len..].iter().collect();
    format!("{prefix}\u{2026}{suffix}")
}

/// What the key row shows. This is the whole surface: a fingerprint at most,
/// never the key. `Invalid` covers a stored value that fails the shape check and
/// a commit that fails it; `Rejected` is the live ping verdict for a stored key
/// NanoGPT refused (`docs/title-and-menu.md` § Decisions settings §4.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum KeyRow {
    /// No file, a whitespace-only one, or an unreadable one.
    #[default]
    NotSet,
    /// A shape-valid stored value.
    Set { fingerprint: String },
    /// A shape-valid key whose ping could not reach NanoGPT, so it is shown
    /// `not checked`; the verdict is live, not persisted.
    SetUnchecked { fingerprint: String },
    /// A shape-valid key whose ping is in flight (`Checking…`); the field is
    /// disabled until the verdict lands.
    Checking,
    /// Stored content that fails the shape check; the bytes stay on disk.
    Invalid,
    /// A stored, shape-valid key that NanoGPT rejected (`401`/`403`); the
    /// bytes stay on disk and the resolver is left alone.
    Rejected { fingerprint: String },
    /// A stored or typed key in OpenRouter's `sk-or-` format. Never sent: no
    /// resolver is built, the bytes stay on disk, and the row carries no
    /// fingerprint (not even part of the key is shown).
    OpenRouterKey,
    /// A non-empty `NANOGPT_API_KEY`, which wins over the stored value.
    FromEnvironment { fingerprint: String },
    /// `NANOGPT_API_KEY` holds an OpenRouter-format key: it wins over the
    /// stored value, is never sent and is read-only like any env state.
    FromEnvironmentOpenRouter,
}

impl KeyRow {
    /// Whether the environment variable wins over the stored file, so the row is
    /// read-only and `Clear key` is disabled (`docs/title-and-menu.md`
    /// § Decisions settings §4.1).
    pub fn is_from_environment(&self) -> bool {
        matches!(
            self,
            KeyRow::FromEnvironment { .. } | KeyRow::FromEnvironmentOpenRouter
        )
    }

    /// Whether a ping is in flight, so the field must not enter edit mode
    /// (`docs/title-and-menu.md` § Decisions settings §4.1).
    pub fn is_checking(&self) -> bool {
        matches!(self, KeyRow::Checking)
    }

    /// The fingerprint a Set-like row carries, if any. Used to keep a live
    /// verdict across a Settings re-open when the stored value has not changed.
    pub fn fingerprint(&self) -> Option<&str> {
        match self {
            KeyRow::Set { fingerprint }
            | KeyRow::SetUnchecked { fingerprint }
            | KeyRow::Rejected { fingerprint }
            | KeyRow::FromEnvironment { fingerprint } => Some(fingerprint),
            KeyRow::NotSet
            | KeyRow::Checking
            | KeyRow::Invalid
            | KeyRow::OpenRouterKey
            | KeyRow::FromEnvironmentOpenRouter => None,
        }
    }

    /// The state line `docs/title-and-menu.md` § Decisions settings §4.1 fixes.
    pub fn state_line(&self) -> String {
        self.state_line_in(&|id| copy::text(id).to_string())
    }

    pub fn state_line_in(&self, copy: &dyn Fn(&str) -> String) -> String {
        match self {
            KeyRow::NotSet => copy("settings.key.not-set"),
            KeyRow::Set { fingerprint } => {
                render_fingerprint_in(copy, "settings.key.set", fingerprint)
            }
            KeyRow::SetUnchecked { fingerprint } => {
                render_fingerprint_in(copy, "settings.key.set-unchecked", fingerprint)
            }
            KeyRow::Checking => copy("settings.key.checking"),
            KeyRow::Invalid => copy("settings.key.invalid-shape"),
            KeyRow::Rejected { .. } => copy("settings.key.invalid-rejected"),
            KeyRow::OpenRouterKey => copy("settings.key.invalid-openrouter"),
            KeyRow::FromEnvironmentOpenRouter => copy("settings.key.from-environment-openrouter"),
            KeyRow::FromEnvironment { fingerprint } => {
                render_fingerprint_in(copy, "settings.key.from-environment", fingerprint)
            }
        }
    }

    /// The row's full text: the state line, plus the env note on a second line
    /// while the variable wins (`docs/title-and-menu.md` § Decisions settings
    /// §4.1).
    pub fn row_text(&self) -> String {
        self.row_text_in(&|id| copy::text(id).to_string())
    }

    pub fn row_text_in(&self, copy: &dyn Fn(&str) -> String) -> String {
        match self {
            KeyRow::FromEnvironment { .. } | KeyRow::FromEnvironmentOpenRouter => {
                format!(
                    "{}\n{}",
                    self.state_line_in(copy),
                    copy("settings.key.env-note")
                )
            }
            _ => self.state_line_in(copy),
        }
    }
}

/// The read credential state the presentation renders. It never holds the raw
/// key: `path` and `row` are everything a row or a path line needs.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct CredentialsState {
    /// The config directory the path was derived from, kept so a later write or
    /// re-read needs no second derivation.
    pub config_dir: Option<PathBuf>,
    /// `config_dir/credentials`, or `None` when the directory could not be
    /// derived.
    pub path: Option<PathBuf>,
    pub row: KeyRow,
}

/// The `Stored in <path>` line, or `Stored in —` when no directory could be
/// derived.
pub fn path_line(path: Option<&Path>) -> String {
    path_line_in(path, &|id| copy::text(id).to_string())
}

pub fn path_line_in(path: Option<&Path>, copy: &dyn Fn(&str) -> String) -> String {
    let text = copy("settings.key.path");
    match path {
        Some(path) => copy::fill(&text, &[("path", &path.display().to_string())]),
        None => copy::fill(&text, &[("path", "\u{2014}")]),
    }
}

fn render_fingerprint_in(copy: &dyn Fn(&str) -> String, id: &str, fingerprint: &str) -> String {
    copy::fill(&copy(id), &[("fingerprint", fingerprint)])
}

/// The launch read, preloaded by `main` before the app exists so the warning can
/// be emitted by a startup system (after `LogPlugin` installs) rather than
/// before the sinks exist.
#[derive(Resource, Debug, Clone)]
pub struct StartupCredentials {
    pub state: CredentialsState,
    pub warning: Option<String>,
}
