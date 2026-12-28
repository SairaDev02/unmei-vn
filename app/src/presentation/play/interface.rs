//! The one system that turns interface events into sounds: no site plays the
//! SFX channel itself (`docs/ui-sounds-speaker-style-spec.md` §1–§2).
//!
//! An event's sound is the plugin's own when it declares one, otherwise the
//! reference default — the pack's `audio/sfx_select.ogg` for a pick, and silence
//! for the other ten. Each event has at most one sound: a repeat stops the
//! instance the event already had before starting the new one, while different
//! events overlap. Everything plays on the SFX channel, so the player's master,
//! SFX and mute reach every interface sound through
//! [`sync_audio_volume`](super::sync_audio_volume), and the title's surfaces
//! sound without a track starting before play.
//!
//! [`play_interface_sound`] records each request in [`InterfaceSoundRequests`]
//! before it touches the channel. That is the seam the tests read: an event's
//! contract is which sound it asks for, not what a device emits (spec §14 rules
//! 4–5).

use std::collections::BTreeMap;
use std::path::Path;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_kira_audio::{
    AudioChannel, AudioControl as AudioPlaybackControl, AudioInstance, AudioSource, AudioTween,
};

use super::super::assets::AssetWatch;
use super::sounds::InterfaceSounds;
use super::state::Sfx;
use crate::failure::FailureRow;
use crate::{InterfaceEvent, Runtime, VoiceBlip};

/// The pack's reference select sound: a pick's default when the plugin gives it
/// none (spec §2).
const CHOICE_PICK_SOUND: &str = "audio/sfx_select.ogg";

/// One interface sound the frame asked for: the event, the file it plays, and
/// whether it silenced the sound that event was already playing.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "the requests are the seam the tests read (spec §14 rules 4-5); a build that plays them reads none"
    )
)]
pub(crate) struct SoundRequest {
    pub(crate) event: InterfaceEvent,
    pub(crate) file: String,
    pub(crate) replaced: bool,
}

/// Every sound request issued since the last take, in order: the seam a test
/// asserts on instead of real playback (spec §14 rules 4–5).
#[derive(Resource, Default)]
pub(crate) struct InterfaceSoundRequests(pub(crate) Vec<SoundRequest>);

/// The sound each interface event has playing (spec §2).
///
/// The event's entry is kept whether or not this app can play audio, and the
/// instance handle only when it can: replacing a sound is the interface's rule,
/// so a take that hears nothing still replaces what it would have played.
#[derive(Resource, Default)]
pub(crate) struct InterfaceVoices(BTreeMap<InterfaceEvent, Option<Handle<AudioInstance>>>);

/// Playback's audio side, optional throughout: a take has no device, no channel
/// and no `Assets<AudioSource>`, and runs the same frame.
#[derive(SystemParam)]
pub(crate) struct SoundOutput<'w> {
    asset_server: Option<Res<'w, AssetServer>>,
    watch: Option<ResMut<'w, AssetWatch>>,
    sfx: Option<Res<'w, AudioChannel<Sfx>>>,
    instances: Option<ResMut<'w, Assets<AudioInstance>>>,
}

impl SoundOutput<'_> {
    /// The pack's sound at `path`, watched so a missing or undecodable file is
    /// row 6 once. Only a file that exists is handed back, because a failed
    /// handle reaches kira's queue and is retried every frame.
    fn pack_sound(
        &mut self,
        row: FailureRow,
        path: &str,
        asset_root: &Path,
    ) -> Option<Handle<AudioSource>> {
        let (server, watch) = (self.asset_server.as_deref()?, self.watch.as_deref_mut()?);
        let source = watch.watch_audio(server, row, path)?;
        asset_root.join(path).exists().then_some(source)
    }

    /// Silence the instance `previous`, if this app can reach it: a stopped one
    /// is already gone from the store.
    fn silence(&mut self, previous: Handle<AudioInstance>) {
        let Some(instances) = self.instances.as_deref_mut() else {
            return;
        };
        let Some(mut instance) = instances.get_mut(&previous) else {
            return;
        };
        instance.stop(AudioTween::default());
    }

    /// Start `source` over whatever `previous` was playing, and hand back the
    /// instance the event now holds.
    fn start(
        &mut self,
        previous: Option<Handle<AudioInstance>>,
        source: Option<Handle<AudioSource>>,
    ) -> Option<Handle<AudioInstance>> {
        if let Some(previous) = previous {
            self.silence(previous);
        }
        let sfx = self.sfx.as_deref()?;
        Some(sfx.play(source?).handle())
    }
}

/// Play one sound per interface event that has one, and the voice blip each
/// `VoiceBlip` asks for. The blip is one event of its own on the same channel:
/// a new blip replaces the last, while `line.advance` and the next line's first
/// blip overlap (sounds and speaker style spec §6).
#[allow(
    clippy::too_many_arguments,
    reason = "the two message streams, the resolved sounds, the voices, the request log, the runtime and the audio output are seven distinct facts, as the event system already holds"
)]
pub(crate) fn play_interface_sound(
    mut events: MessageReader<InterfaceEvent>,
    mut blips: MessageReader<VoiceBlip>,
    runtime: Res<Runtime>,
    sounds: Option<Res<InterfaceSounds>>,
    mut voices: ResMut<InterfaceVoices>,
    mut requests: Option<ResMut<InterfaceSoundRequests>>,
    mut output: SoundOutput,
) {
    for event in events.read().copied() {
        let (file, source) = match sounds.as_deref().and_then(|sounds| sounds.get(event)) {
            Some(plugin) => (plugin.file.clone(), plugin.source.clone()),
            None if event == InterfaceEvent::ChoicePick => {
                let source =
                    output.pack_sound(FailureRow::SfxAsset, CHOICE_PICK_SOUND, &runtime.asset_root);
                (CHOICE_PICK_SOUND.to_string(), source)
            }
            None => continue,
        };
        request(
            &mut voices,
            requests.as_deref_mut(),
            &mut output,
            event,
            file,
            source,
        );
    }
    for blip in blips.read() {
        let Some(plugin) = sounds.as_deref().and_then(|sounds| sounds.blip(&blip.file)) else {
            continue;
        };
        request(
            &mut voices,
            requests.as_deref_mut(),
            &mut output,
            InterfaceEvent::VoiceBlip,
            plugin.file.clone(),
            plugin.source.clone(),
        );
    }
}

/// Start one event's sound over the instance that event already had, and log
/// the request when a test installed [`InterfaceSoundRequests`].
fn request(
    voices: &mut InterfaceVoices,
    requests: Option<&mut InterfaceSoundRequests>,
    output: &mut SoundOutput,
    event: InterfaceEvent,
    file: String,
    source: Option<Handle<AudioSource>>,
) {
    let previous = voices.0.remove(&event);
    let replaced = previous.is_some();
    let instance = output.start(previous.flatten(), source);
    voices.0.insert(event, instance);
    if let Some(requests) = requests {
        requests.0.push(SoundRequest {
            event,
            file,
            replaced,
        });
    }
}
