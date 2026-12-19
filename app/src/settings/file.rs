//! The settings file contract: the typed sections, the sibling path, the
//! permissive read and the one atomic write.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::controls::{normalise_amplitude, normalise_text_speed};
use super::AudioControl;

/// The whole file: one section per settings group. The `play` section is
/// declared now (its fields are fixed by the comfort ticket) but skipped while
/// it is all-default, so an audio-only file carries no `play` key.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub audio: AudioSettings,
    #[serde(skip_serializing_if = "PlaySettings::is_default")]
    pub play: PlaySettings,
}

impl Settings {
    /// Clamp every stored amplitude into `0.0..=1.0`, replacing a non-finite one
    /// with the field default, and clamp the stored reveal pace into the ladder's
    /// range, a non-finite one becoming Instant (`0.0`) and counting as set. A
    /// pace the player has never set stays unset. Applied on load only; the menu
    /// writes already-clamped values.
    fn normalise(&mut self) {
        let default = AudioSettings::default();
        self.audio.master = normalise_amplitude(self.audio.master, default.master);
        self.audio.music = normalise_amplitude(self.audio.music, default.music);
        self.audio.sfx = normalise_amplitude(self.audio.sfx, default.sfx);
        self.play.text_speed = self.play.text_speed.map(normalise_text_speed);
    }
}

/// The audio mix: linear amplitudes in `0.0..=1.0`, a mute flag and the Voice
/// blips switch. Defaults are today's kira identity, so a first launch sounds
/// exactly as the slice does; Voice blips is on, so a plugin whose speaker sets a
/// `blip` sounds without the player touching anything (sounds and speaker style
/// spec §7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
    pub muted: bool,
    /// Written only when `false`: an older file without the key loads with
    /// blips on, and a default mix stays the four values it always was.
    #[serde(skip_serializing_if = "is_true")]
    pub voice_blips: bool,
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Default for AudioSettings {
    fn default() -> Self {
        AudioSettings {
            master: 1.0,
            music: 1.0,
            sfx: 1.0,
            muted: false,
            voice_blips: true,
        }
    }
}

impl AudioSettings {
    /// The stored amplitude behind one control.
    pub fn amplitude(&self, control: AudioControl) -> f32 {
        match control {
            AudioControl::Master => self.master,
            AudioControl::Music => self.music,
            AudioControl::Sfx => self.sfx,
        }
    }

    pub(super) fn set_amplitude(&mut self, control: AudioControl, value: f32) {
        match control {
            AudioControl::Master => self.master = value,
            AudioControl::Music => self.music = value,
            AudioControl::Sfx => self.sfx = value,
        }
    }
}

/// The player-comfort section: the reveal pace, auto mode, fullscreen and
/// Reduce motion, stored as physical values (`text_speed` in seconds per
/// character, `0.0` = Instant). A missing `text_speed` key means the player has
/// never set a pace — the one state a plugin's suggestion may fill — so the
/// field is present exactly when they chose one, Instant included. Read at
/// startup; the `play` key is skipped while every field holds its default, so
/// the first non-default comfort value starts emitting it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaySettings {
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "some",
        serialize_with = "bare"
    )]
    pub text_speed: Option<f32>,
    pub auto: bool,
    pub fullscreen: bool,
    /// Stage plugin spec §10: off by default, and written only when on, so an
    /// older file without the key loads with Reduce motion off.
    #[serde(skip_serializing_if = "is_false")]
    pub reduce_motion: bool,
    /// Language-pack spec §6: `None` selects the pack's source language and is
    /// omitted from the file.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "some",
        serialize_with = "bare"
    )]
    pub language: Option<String>,
}

/// Read the pace the key holds directly, so the file authors `text_speed: 0.04`
/// rather than RON's own `Some(0.04)` wrapper.
fn some<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// Write the pace bare, matching [`some`]'s read. `skip_serializing_if` keeps a
/// never-set pace out of the file entirely.
fn bare<S, T>(value: &Option<T>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
    T: Serialize,
{
    match value {
        Some(value) => value.serialize(serializer),
        None => serializer.serialize_none(),
    }
}

impl PlaySettings {
    /// Whether every field still holds its default, so the whole section can be
    /// skipped on write.
    pub fn is_default(&self) -> bool {
        *self == PlaySettings::default()
    }
}

/// The kind of value a settings key takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    Number,
    Toggle,
    String,
}

/// Every settings key a Keiko `setting` header may name, and its kind. This is
/// the one table: [`setting_keys`] reports it to the case validator and
/// `keiko::take::apply_setting` applies through it, with a test that every key
/// here applies.
pub const SETTING_SCHEMA: &[(&str, SettingKind)] = &[
    ("audio.master", SettingKind::Number),
    ("audio.music", SettingKind::Number),
    ("audio.sfx", SettingKind::Number),
    ("audio.muted", SettingKind::Toggle),
    ("audio.voice_blips", SettingKind::Toggle),
    ("play.text_speed", SettingKind::Number),
    ("play.auto", SettingKind::Toggle),
    ("play.fullscreen", SettingKind::Toggle),
    ("play.reduce_motion", SettingKind::Toggle),
    ("language", SettingKind::String),
];

/// Every settings key a Keiko `setting` header may name.
pub fn setting_keys() -> Vec<&'static str> {
    SETTING_SCHEMA.iter().map(|(key, _)| *key).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schema_names_every_key_once() {
        let keys = setting_keys();
        assert_eq!(keys.len(), SETTING_SCHEMA.len());
        let unique: std::collections::HashSet<_> = keys.iter().collect();
        assert_eq!(unique.len(), keys.len(), "a key is listed twice");
    }
}

pub fn settings_path_for(pack_root: &Path) -> PathBuf {
    unmei_engine::sidecar::sibling_path(pack_root, "settings.ron")
}

/// What a load yields: the settings to use in memory, plus the warning detail
/// (row 19) when the file existed but did not parse. `load` never writes.
#[derive(Debug, Clone)]
pub struct LoadedSettings {
    pub settings: Settings,
    pub warning: Option<String>,
}

/// The settings `main` loaded **before** the app was built, handed to the plugin
/// so the file is read exactly once. The window is constructed from
/// [`LoadedSettings::settings`] first, and [`super::setup_settings`] installs the
/// same values (and emits the carried warning, which happens on the plugin's
/// startup system because it runs after `LogPlugin` installs). A host that did
/// not preload — the headless tests, a future embedder — falls back to reading
/// the file in `setup_settings`.
#[derive(Resource, Debug, Clone)]
pub struct StartupSettings(pub LoadedSettings);

/// Read the settings file. A **missing** file is defaults with no warning; a
/// file that exists but cannot be read or does not parse is *all* defaults with
/// a warning carrying the path and the error. In every case the bytes on disk
/// are left exactly as they were.
pub fn load(pack_root: &Path) -> LoadedSettings {
    let path = settings_path_for(pack_root);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return LoadedSettings {
                settings: Settings::default(),
                warning: None,
            }
        }
        Err(error) => {
            return LoadedSettings {
                settings: Settings::default(),
                warning: Some(format!("`{}`: {error}", path.display())),
            }
        }
    };
    match ron::from_str::<Settings>(&text) {
        Ok(mut settings) => {
            settings.normalise();
            LoadedSettings {
                settings,
                warning: None,
            }
        }
        Err(error) => LoadedSettings {
            settings: Settings::default(),
            warning: Some(format!("`{}`: {error}", path.display())),
        },
    }
}

/// One atomic write through the shared sidecar idiom
/// ([`unmei_engine::sidecar::write_atomic`]). The temp name derives from the
/// settings path, so it can never collide with a slot's.
pub fn save(pack_root: &Path, settings: &Settings) -> Result<(), SettingsError> {
    let path = settings_path_for(pack_root);
    let text = ron::ser::to_string_pretty(settings, ron::ser::PrettyConfig::default())
        .map_err(|error| SettingsError(format!("could not encode settings: {error}")))?;
    unmei_engine::sidecar::write_atomic(&path, &text)
        .map_err(|error| SettingsError(format!("`{}`: {error}", path.display())))
}

/// A settings write failure, rendered with the path the IO reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsError(String);

impl std::fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for SettingsError {}
