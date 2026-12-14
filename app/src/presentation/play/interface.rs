//! The one system that turns interface events into sounds: no site plays the
//! SFX channel itself (`docs/ui-sounds-speaker-style-spec.md` §1–§2).
//!
//! Today only [`InterfaceEvent::ChoicePick`] has a sound, the pack-optional
//! `audio/sfx_select.ogg`; the other ten are sent but play nothing until the
//! plugin's `sounds` map lands. The file's absence stays silent and is reported
//! once as [`FailureRow::SfxAsset`], through the same [`AssetWatch`] path as
//! before.

use bevy::prelude::*;
use bevy_kira_audio::{AudioChannel, AudioControl};

use super::super::assets::AssetWatch;
use super::state::Sfx;
use crate::failure::FailureRow;
use crate::{InterfaceEvent, Runtime};

/// The pack's reference select sound, loaded only for a pick.
const CHOICE_PICK_SOUND: &str = "audio/sfx_select.ogg";

/// Play one sound per interface event, if that event has one.
pub(crate) fn play_interface_sound(
    mut events: MessageReader<InterfaceEvent>,
    asset_server: Option<Res<AssetServer>>,
    mut watch: Option<ResMut<AssetWatch>>,
    sfx: Option<Res<AudioChannel<Sfx>>>,
    runtime: Res<Runtime>,
) {
    for event in events.read().copied() {
        if event != InterfaceEvent::ChoicePick {
            continue;
        }
        // Loading through the watch reports a missing or undecodable file as
        // row 6, once; `play` is skipped when the file is absent so a failed
        // load is not retried every frame by kira's command queue.
        let (Some(asset_server), Some(watch)) = (asset_server.as_deref(), watch.as_deref_mut())
        else {
            continue;
        };
        let Some(source) = watch.watch_audio(asset_server, FailureRow::SfxAsset, CHOICE_PICK_SOUND)
        else {
            continue;
        };
        if runtime.asset_root.join(CHOICE_PICK_SOUND).exists() {
            if let Some(sfx) = sfx.as_deref() {
                sfx.play(source);
            }
        }
    }
}
