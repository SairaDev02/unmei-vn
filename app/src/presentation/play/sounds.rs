//! The interface sounds the plugin in force declares, resolved once at boot:
//! which file each event plays, and the decoded sound itself (sounds and speaker
//! style spec §2).
//!
//! The plugin's `ui/` folder is read as bytes through the engine's confined
//! source, the way its fonts and images are, and not through the asset server:
//! the server is rooted at the pack's `assets/` folder while a plugin's sounds
//! live beside its trees. A file that will not read or decode is one report and
//! one silent event, never a stopped frame (spec §9); the plugin's own check has
//! already read the same file's header, so that path is the defensive one.

use std::collections::BTreeMap;
use std::io::Cursor;

use bevy::prelude::*;
use bevy_kira_audio::prelude::StaticSoundData;
use bevy_kira_audio::AudioSource;
use unmei_engine::ui::{DirSource, Source};

use crate::failure::{Failure, FailureRow, Failures};
use crate::interface::InterfaceEvent;
use crate::presentation::render::UiLook;
use crate::Runtime;

/// The plugin in force's interface sounds: each event's file and the decoded
/// source it plays from.
#[derive(Resource, Default)]
pub(crate) struct InterfaceSounds(BTreeMap<InterfaceEvent, PluginSound>);

impl InterfaceSounds {
    /// The sound `event` plays, when the plugin in force declares one.
    pub(crate) fn get(&self, event: InterfaceEvent) -> Option<&PluginSound> {
        self.0.get(&event)
    }
}

/// One declared sound: the file inside the plugin's `ui/` folder, as the
/// manifest spells it, and its decoded source when this app holds audio assets.
pub(crate) struct PluginSound {
    /// The file the manifest names, which a sound request reports.
    pub(crate) file: String,
    /// The decoded sound. `None` in a take, which holds no audio assets, and for
    /// a file that would not decode — reported once as row 6.
    pub(crate) source: Option<Handle<AudioSource>>,
}

/// Resolve the sounds of the plugin in force, before an event can fire.
pub(crate) fn resolve_interface_sounds(
    mut commands: Commands,
    look: Option<Res<UiLook>>,
    runtime: Option<Res<Runtime>>,
    mut sources: Option<ResMut<Assets<AudioSource>>>,
    mut failures: Failures,
) {
    let (Some(look), Some(runtime)) = (look.as_deref(), runtime.as_deref()) else {
        return;
    };
    let folder = DirSource::open(&runtime.pack_root.join("ui")).ok();
    let mut sounds = BTreeMap::new();
    for event in InterfaceEvent::ALL {
        let Some(file) = look.sound(event.name()) else {
            continue;
        };
        let source = match (folder.as_ref(), sources.as_deref_mut()) {
            (Some(folder), Some(sources)) => decode(folder, file, sources, &mut failures),
            _ => None,
        };
        sounds.insert(
            event,
            PluginSound {
                file: file.to_string(),
                source,
            },
        );
    }
    commands.insert_resource(InterfaceSounds(sounds));
}

/// The sound `file` holds, or the one report a file that will not read or decode
/// earns.
fn decode(
    folder: &DirSource,
    file: &str,
    sources: &mut Assets<AudioSource>,
    failures: &mut Failures,
) -> Option<Handle<AudioSource>> {
    let reason = match folder.read(file) {
        Ok(bytes) => match StaticSoundData::from_cursor(Cursor::new(bytes)) {
            Ok(sound) => return Some(sources.add(AudioSource { sound })),
            Err(error) => error.to_string(),
        },
        Err(reason) => reason,
    };
    failures.report(Failure::new(
        FailureRow::SfxAsset,
        format!("`{}`: {reason}", folder.display(file)),
    ));
    None
}
