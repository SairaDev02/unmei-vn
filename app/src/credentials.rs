//! The player's NanoGPT credential: a user-level plain-text file holding the
//! key and nothing else ([ADR 0010], [`docs/title-and-menu.md` § Decisions
//! settings]).
//!
//! Unlike every other sidecar the runtime writes — the save slots, the
//! pack-adjacent settings file, `<pack-dir>.log` — this file is **not** a pack
//! sibling: a pack directory can be zipped and shared without carrying a
//! working key. The path is one pure helper, the read is the whole file trimmed,
//! the write is one atomic and durable temp-sibling-plus-rename, and `NANOGPT_API_KEY`
//! (when non-empty) overrides the stored value rather than replacing it.
//!
//! Two rules shape the code here:
//!
//! - **No failure can quote the value.** There is no parse step (a plain-text
//!   file has no parse error) and every error, warning and fingerprint is built
//!   from the path and the IO error only. `KeyRow` deliberately carries a
//!   fingerprint and never the key; the raw bytes live only long enough to hand
//!   a shape-valid value to the resolver builder.
//! - **Tests never touch the real `%APPDATA%`/`~/.config`.** Path derivation is
//!   pure over given values ([`ConfigEnv`]) and every read/write takes an
//!   explicit config directory, so the real environment is read exactly once, in
//!   `main`, by [`default_config_dir`].
//!
//! Editing, clearing and the clipboard live here; the interactive row itself is
//! [`crate::menu`]'s, and the ping verdicts and the `KeyCheck` seam are
//! [`crate::core`]'s. The row states a commit can pass through — `Checking…`,
//! `Set`, `Set — … not checked`, `Invalid — rejected by NanoGPT`, `Invalid — an OpenRouter key; enter a NanoGPT key` — are
//! [`KeyRow`]'s.
//!
//! [ADR 0010]: ../../docs/adr/0010-credentials-live-in-a-user-level-file.md
//! [`docs/title-and-menu.md` § Decisions settings]: ../../docs/title-and-menu.md#decisions-settings

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::clipboard::Clipboard;
use bevy::prelude::*;
use bevy::text::TextEdit;
use unmei_engine::copy;
use unmei_engine::decision::client::API_KEY_ENV;
pub use unmei_engine::decision::is_openrouter_key;
use unmei_engine::DecisionResolver;

use crate::failure::{Failure, FailureOutlets, FailureRow, Failures};

/// The environment override for the key. A non-empty value wins over the stored
/// file (ADR 0010); the `unmei` CLI keeps the env-only contract for 0.1.0.
pub const ENV_KEY: &str = API_KEY_ENV;

/// The file's name is the helper's, never a caller's.
const CREDENTIALS_FILE: &str = "credentials";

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

/// How long `Copy path` reads `Copied` after an activation.
pub const COPIED_LABEL_SECONDS: f32 = 1.5;

/// Marks the built-in `EditableText` field the Decisions key row owns. There is
/// at most one, and only the Settings view builds it.
#[derive(Component)]
pub struct KeyField;

/// The key row's `Copy path` label countdown. `remaining > 0.0` renders
/// `Copied`; the presentation ticks it back to zero.
#[derive(Resource, Debug, Default)]
pub struct CopyPathLabel {
    pub remaining: f32,
}

/// The clipboard backend the key row uses. Production installs [`System`] so
/// `Copy path` and paste reach the real OS clipboard through the existing
/// `bevy_clipboard::Clipboard` resource; every test world keeps the default
/// [`Memory`] buffer, so no test ever reads or writes the developer's OS
/// clipboard.
///
/// [`System`]: ClipboardPort::System
/// [`Memory`]: ClipboardPort::Memory
#[derive(Resource, Debug, PartialEq, Eq)]
pub enum ClipboardPort {
    /// An in-process buffer. The default, so a world that never opts in cannot
    /// reach the OS clipboard.
    Memory(Option<String>),
    /// The real system clipboard, through the `Clipboard` resource.
    System,
}

impl Default for ClipboardPort {
    fn default() -> Self {
        ClipboardPort::Memory(None)
    }
}

/// Read text through the port: the memory buffer in tests, `fetch_text` on the
/// OS clipboard in production.
pub fn clipboard_read(port: &ClipboardPort, clipboard: Option<&mut Clipboard>) -> Option<String> {
    match port {
        ClipboardPort::Memory(buffer) => buffer.clone(),
        ClipboardPort::System => clipboard
            .and_then(|clipboard| clipboard.fetch_text().poll_result())
            .and_then(Result::ok),
    }
}

/// Write text through the port: the memory buffer in tests, `set_text` on the
/// OS clipboard in production. A failed write is silent — `Copy path` is a
/// convenience, and no key value is ever involved.
pub fn clipboard_write(port: &mut ClipboardPort, clipboard: Option<&mut Clipboard>, text: &str) {
    match port {
        ClipboardPort::Memory(buffer) => *buffer = Some(text.to_string()),
        ClipboardPort::System => {
            if let Some(clipboard) = clipboard {
                let _ = clipboard.set_text(text);
            }
        }
    }
}

/// Surrounding **ASCII** whitespace, and only that — a trailing newline a key
/// paste carries is removed before the widget's all-or-nothing filter sees it
/// (`docs/title-and-menu.md` § Decisions settings §4.2).
pub fn trim_ascii_whitespace(text: &str) -> &str {
    text.trim_matches(|character: char| character.is_ascii_whitespace())
}

/// Replace every queued [`TextEdit::Paste`] with an `Insert` of the clipboard
/// text trimmed of surrounding ASCII whitespace. The widget's filter would drop
/// a whole paste for one rejected newline; trimming first means a `…\n` paste
/// survives. An empty result inserts nothing.
pub fn substitute_paste_edits(edits: &mut Vec<TextEdit>, clipboard: Option<&str>) {
    if !edits.iter().any(|edit| matches!(edit, TextEdit::Paste)) {
        return;
    }
    let trimmed = clipboard.map(trim_ascii_whitespace).unwrap_or("");
    let mut replaced = Vec::with_capacity(edits.len());
    for edit in edits.drain(..) {
        match edit {
            TextEdit::Paste => {
                if !trimmed.is_empty() {
                    replaced.push(TextEdit::Insert(trimmed.to_string().into()));
                }
            }
            other => replaced.push(other),
        }
    }
    *edits = replaced;
}

/// The credential file inside an explicit config directory. The file name is
/// added here, so no caller ever spells it.
pub fn credentials_path_in(config_dir: &Path) -> PathBuf {
    config_dir.join(CREDENTIALS_FILE)
}

/// Which platform's derivation to apply. Parameterized so both branches are
/// testable on one host (the real entry point picks by `cfg!(windows)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigPlatform {
    Windows,
    Unix,
}

impl ConfigPlatform {
    /// The platform this build runs on.
    pub fn current() -> Self {
        if cfg!(windows) {
            ConfigPlatform::Windows
        } else {
            ConfigPlatform::Unix
        }
    }
}

/// The environment values the config-directory derivation reads, given rather
/// than fetched so no test mutates the process environment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigEnv {
    pub appdata: Option<OsString>,
    pub xdg_config_home: Option<OsString>,
    pub home: Option<OsString>,
}

impl ConfigEnv {
    /// Read the three values from the process environment. Called exactly once,
    /// by [`default_config_dir`] in `main`.
    pub fn from_process() -> Self {
        ConfigEnv {
            appdata: non_empty(std::env::var_os("APPDATA")),
            xdg_config_home: non_empty(std::env::var_os("XDG_CONFIG_HOME")),
            home: non_empty(std::env::var_os("HOME")),
        }
    }
}

/// The pure derivation: Windows `%APPDATA%\unmei`, Unix
/// `$XDG_CONFIG_HOME/unmei` or `$HOME/.config/unmei`. `None` when the platform's
/// base variable is absent (or, for `$XDG_CONFIG_HOME`, not absolute — the XDG
/// spec says a relative value is invalid and must be ignored).
pub fn config_dir_from(platform: ConfigPlatform, env: &ConfigEnv) -> Option<PathBuf> {
    match platform {
        ConfigPlatform::Windows => env
            .appdata
            .as_deref()
            .map(|base| Path::new(base).join("unmei")),
        ConfigPlatform::Unix => {
            if let Some(xdg) = env.xdg_config_home.as_deref() {
                let xdg = Path::new(xdg);
                if xdg.is_absolute() {
                    return Some(xdg.join("unmei"));
                }
            }
            env.home
                .as_deref()
                .map(|home| Path::new(home).join(".config").join("unmei"))
        }
    }
}

/// The real derivation: the process environment's values, this platform's
/// rules. The one place the real `%APPDATA%`/`~/.config` is ever named.
pub fn default_config_dir() -> Option<PathBuf> {
    config_dir_from(ConfigPlatform::current(), &ConfigEnv::from_process())
}

fn non_empty(value: Option<OsString>) -> Option<OsString> {
    value.filter(|value| !value.is_empty())
}

/// The local, free shape check: after trimming, a key must be non-empty,
/// at least [`MIN_KEY_LENGTH`] characters, and every character ASCII graphic —
/// so no space, newline, control character or non-ASCII byte can hide in it.
/// This rejects obvious non-secrets without a network round-trip; it never
/// claims a key works.
pub fn shape_ok(key: &str) -> bool {
    key.len() >= MIN_KEY_LENGTH && key.bytes().all(|byte| byte.is_ascii_graphic())
}

/// The prefix a NanoGPT key (`sk-nano-<uuid>`) shows in full: the provider's
/// fixed marker, never any of the random part.
pub const NANOGPT_KEY_PREFIX: &str = "sk-nano-";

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

/// Read the credential file and apply the environment precedence. Never writes.
///
/// The file is read even when the variable wins (cheap, and it keeps the read
/// moments uniform), but the variable never lets the stored value build a
/// resolver and the row shows the environment state. A file problem is a
/// **silent degradation** — a warning and a state line, the bytes left exactly
/// as they were — and is moot while the variable wins, so no warning fires then.
pub fn read(config_dir: Option<&Path>, env_key: Option<&str>) -> CredentialRead {
    let path = config_dir.map(credentials_path_in);
    let env_key = trimmed_env_key(env_key);

    let file = match config_dir {
        None => FileRead::NoDirectory,
        Some(dir) => read_file(&credentials_path_in(dir)),
    };

    let (row, usable_stored, warning) = match env_key {
        // N10/N11: an OpenRouter key in the variable wins (the file is not used)
        // but is never sent. The warning names the source and states the rule,
        // never the key or any part of it.
        Some(env) if is_openrouter_key(env) => (
            KeyRow::FromEnvironmentOpenRouter,
            None,
            Some(format!(
                "{ENV_KEY} holds an OpenRouter key; Unmei sends only NanoGPT keys, so decisions take the authored fallback"
            )),
        ),
        Some(env) => (
            KeyRow::FromEnvironment {
                fingerprint: fingerprint(env),
            },
            None,
            None,
        ),
        None => match file {
            FileRead::Value(value) if shape_ok(&value) && is_openrouter_key(&value) => (
                KeyRow::OpenRouterKey,
                None,
                Some(
                    "the credential file holds an OpenRouter key; Unmei sends only NanoGPT keys, so decisions take the authored fallback; the file was left untouched"
                        .to_string(),
                ),
            ),
            FileRead::Value(value) if shape_ok(&value) => {
                let row = KeyRow::Set {
                    fingerprint: fingerprint(&value),
                };
                (row, Some(value), None)
            }
            FileRead::Value(_) => (
                KeyRow::Invalid,
                None,
                Some(
                    "the stored credential does not look like a key; the bytes were left untouched"
                        .to_string(),
                ),
            ),
            FileRead::Unreadable(detail) => (
                KeyRow::NotSet,
                None,
                Some(format!("could not read the credential file: {detail}")),
            ),
            FileRead::NoDirectory => (
                KeyRow::NotSet,
                None,
                Some(
                    "could not resolve the credential file's directory \u{2014} is APPDATA / XDG_CONFIG_HOME / HOME set?"
                        .to_string(),
                ),
            ),
            FileRead::Absent => (KeyRow::NotSet, None, None),
        },
    };

    CredentialRead {
        state: CredentialsState {
            config_dir: config_dir.map(Path::to_path_buf),
            path,
            row,
        },
        warning,
        usable_stored,
    }
}

/// One read's outcome: the renderable state, the warning to emit once the log
/// exists, and the shape-valid stored value kept only for the resolver builder.
/// Its `Debug` redacts that value, so a debug log can never quote a key.
pub struct CredentialRead {
    pub state: CredentialsState,
    pub warning: Option<String>,
    usable_stored: Option<String>,
}

impl CredentialRead {
    /// The stored value when it is shape-valid **and** no environment key won;
    /// `None` otherwise. The only reader is [`resolve_launch`].
    pub fn usable_stored(&self) -> Option<&str> {
        self.usable_stored.as_deref()
    }
}

impl std::fmt::Debug for CredentialRead {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CredentialRead")
            .field("state", &self.state)
            .field("warning", &self.warning)
            .field(
                "usable_stored",
                &self.usable_stored.as_ref().map(|_| "[redacted]"),
            )
            .finish()
    }
}

/// The raw file read: absent, a trimmed value, or an IO failure.
enum FileRead {
    Absent,
    Value(String),
    Unreadable(String),
    /// No config directory could be derived, so there was no path to read.
    NoDirectory,
}

fn read_file(path: &Path) -> FileRead {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            // Surrounding **ASCII** whitespace is trimmed; an internal space or
            // newline survives to fail the shape check.
            let trimmed = text.trim_matches(|character: char| character.is_ascii_whitespace());
            if trimmed.is_empty() {
                FileRead::Absent
            } else {
                FileRead::Value(trimmed.to_string())
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileRead::Absent,
        Err(error) => FileRead::Unreadable(format!("`{}`: {error}", path.display())),
    }
}

/// The environment key when it is non-empty after trimming; `None` when it is
/// absent, empty or whitespace-only — an empty variable counts as unset.
fn trimmed_env_key(env_key: Option<&str>) -> Option<&str> {
    env_key.map(str::trim).filter(|key| !key.is_empty())
}

/// The launch read and the resolver it built. `main` installs `state`/`warning`
/// as [`StartupCredentials`] and `resolver` into the runtime config, so the two
/// cannot diverge.
pub struct LaunchCredentials {
    pub state: CredentialsState,
    pub warning: Option<String>,
    /// The resolver built from the winning key — the environment variable first,
    /// then a shape-valid stored value, then `None` (the offline posture).
    pub resolver: Option<Arc<dyn DecisionResolver>>,
}

/// The launch resolution order: a non-empty variable → a shape-valid stored
/// value → `None`. A stored value that fails the shape check logs once and
/// builds nothing, so a known-bad key cannot produce a 401 per decision.
pub fn resolve_launch<F>(
    config_dir: Option<&Path>,
    env_key: Option<&str>,
    build: F,
) -> LaunchCredentials
where
    F: FnOnce(&str) -> Arc<dyn DecisionResolver>,
{
    let read = read(config_dir, env_key);
    let env_key = trimmed_env_key(env_key);
    // An OpenRouter key in the variable still wins over the file: it builds no
    // resolver, and the stored value is not used behind it.
    let resolver = match env_key {
        Some(env) if is_openrouter_key(env) => None,
        Some(env) => Some(build(env)),
        None => read.usable_stored().map(build),
    };
    LaunchCredentials {
        state: read.state,
        warning: read.warning,
        resolver,
    }
}

/// Install the preloaded launch read and funnel its warning (row 24).
///
/// **A host must preload [`StartupCredentials`]** to read the real file; a host
/// that does not (the headless tests, and any future embedder) keeps the default
/// [`CredentialsState`] — `Not set`, no path, **no filesystem or environment
/// access** — so a test can never read the developer's real `%APPDATA%` or
/// `~/.config`, and an un-preloaded embed simply runs key-less.
pub(crate) fn setup_credentials(
    preloaded: Option<Res<StartupCredentials>>,
    mut state: ResMut<CredentialsState>,
    mut failures: Failures,
) {
    let Some(preloaded) = preloaded else {
        return;
    };
    if let Some(detail) = &preloaded.warning {
        failures.report(Failure::new(FailureRow::CredentialRead, detail.clone()));
    }
    *state = preloaded.state.clone();
}

/// One atomic, durable write: a stale `credentials.tmp` is removed best-effort, a fresh
/// temp is created `0600` (Unix) with `create_new`, and the rename replaces the
/// target. The temp is synced before the rename, and on Unix the directory is
/// synced after it. The `unmei/` directory is created `0700` (Unix) when it is missing.
/// On any failure the temp is removed best-effort, so no partial credential file
/// is ever left behind.
pub fn write(config_dir: &Path, key: &str) -> Result<(), CredentialError> {
    let path = credentials_path_in(config_dir);
    let temp = temp_path(&path);

    create_dir_private(config_dir)
        .map_err(|error| CredentialError::new(&config_dir.display().to_string(), error))?;

    // A leftover from a crashed write must never block this one (or smuggle in
    // its pre-created mode).
    let _ = std::fs::remove_file(&temp);

    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temp)
        .map_err(|error| CredentialError::new(&temp.display().to_string(), error))?;

    if let Err(error) = file
        .write_all(key.as_bytes())
        .and_then(|()| file.flush())
        .and_then(|()| file.sync_all())
    {
        drop(file);
        let _ = std::fs::remove_file(&temp);
        return Err(CredentialError::new(&temp.display().to_string(), error));
    }
    drop(file);

    if let Err(error) = std::fs::rename(&temp, &path) {
        let _ = std::fs::remove_file(&temp);
        return Err(CredentialError::new(&path.display().to_string(), error));
    }
    unmei_engine::sidecar::sync_parent_dir(&path)
        .map_err(|error| CredentialError::new(&path.display().to_string(), error))?;
    Ok(())
}

/// Store a key and funnel the failure, returning whether the file landed. A
/// successful write touches only the file; the row's transition (Set /
/// Checking… / Invalid) belongs to the commit flow, which reads this result. A
/// failed write reports row 23 — `error!` and the Notice `Could not save the
/// key` — and leaves the state exactly as it was. No ping runs here.
pub fn store(state: &CredentialsState, key: &str, failures: &mut FailureOutlets) -> bool {
    let Some(config_dir) = state.config_dir.as_deref() else {
        failures.report(Failure::new(
            FailureRow::CredentialsWrite,
            "the credential file's directory could not be resolved",
        ));
        return false;
    };
    if let Err(error) = write(config_dir, key) {
        failures.report(Failure::new(
            FailureRow::CredentialsWrite,
            error.to_string(),
        ));
        return false;
    }
    true
}

/// Delete the credential file. A missing file is a no-op; any other IO error is
/// returned for the caller to decide on. The directory is left in place.
pub fn clear(config_dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(credentials_path_in(config_dir)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// The temp sibling the atomic write uses: `credentials.tmp` beside the target.
fn temp_path(path: &Path) -> PathBuf {
    path.with_extension("tmp")
}

fn create_dir_private(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)
    }
}

/// A credential write failure, rendered with the path the IO reached — never the
/// value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialError(String);

impl CredentialError {
    fn new(path: &str, error: std::io::Error) -> Self {
        CredentialError(format!("`{path}`: {error}"))
    }
}

impl std::fmt::Display for CredentialError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for CredentialError {}

#[cfg(test)]
mod tests;
