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

use bevy::prelude::{Res, ResMut};
use unmei_engine::decision::client::API_KEY_ENV;
pub use unmei_engine::decision::is_openrouter_key;
use unmei_engine::DecisionResolver;

use crate::failure::{Failure, FailureOutlets, FailureRow, Failures};

mod clipboard;
mod row;

pub use clipboard::{
    clipboard_read, clipboard_write, substitute_paste_edits, trim_ascii_whitespace, ClipboardPort,
    CopyPathLabel, KeyField, COPIED_LABEL_SECONDS,
};
pub use row::{
    fingerprint, path_line, path_line_in, shape_ok, CredentialsState, KeyRow, StartupCredentials,
    ENV_NOTE, FINGERPRINT_ENDS, FINGERPRINT_SUFFIX, KEY_PLACEHOLDER, MIN_KEY_LENGTH,
    NANOGPT_KEY_PREFIX,
};

/// The environment override for the key. A non-empty value wins over the stored
/// file (ADR 0010); the `unmei` CLI keeps the env-only contract for 0.1.0.
pub const ENV_KEY: &str = API_KEY_ENV;

/// The file's name is the helper's, never a caller's.
const CREDENTIALS_FILE: &str = "credentials";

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
