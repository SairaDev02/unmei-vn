//! The sample say-line the preview and the check draw in a speaker entry's
//! style (sounds and speaker style spec §10). It replaces the pack's parked line
//! once the take is in play, and does nothing on any later step.

use bevy::prelude::*;
use unmei_engine::runner::Wait;

use crate::menu::MenuState;
use crate::states::SpeakerSample;
use crate::Runtime;

pub(super) fn hold(app: &mut App, sample: &SpeakerSample) {
    let in_play = app
        .world()
        .get_resource::<MenuState>()
        .is_some_and(|menu| !menu.open);
    if !in_play {
        return;
    }
    let Some(mut runtime) = app.world_mut().get_resource_mut::<Runtime>() else {
        return;
    };
    let wanted = Wait::Say {
        speaker: sample.speaker.clone(),
        text: sample.line.clone(),
    };
    if runtime.runner.wait() == Some(&wanted) {
        return;
    }
    let scene = runtime.runner.scene_id().to_string();
    let pc = runtime.runner.pc();
    let state = runtime.runner.state().clone();
    let _ = runtime
        .runner
        .restore_position(scene, pc, state, Some(wanted));
}
