//! The preview's one-background frame (stage plugin spec §12 rule 23): once the
//! take is in play, the staging snapshot shows that background alone, so the
//! frame draws its fit, treatment, look-free ambient overlays and vignette
//! without the script's sprites, toggled ambients or active look.

use bevy::prelude::*;

use crate::menu::MenuState;
use crate::states::StageBackgroundSample;
use crate::Runtime;

pub(super) fn hold(app: &mut App, sample: &StageBackgroundSample) {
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
    if runtime.staging.background.as_deref() != Some(sample.id.as_str()) {
        runtime.staging.background = Some(sample.id.clone());
    }
    if !runtime.staging.sprites.is_empty() {
        runtime.staging.sprites.clear();
    }
    if !runtime.staging.ambients.is_empty() {
        runtime.staging.ambients.clear();
    }
    if runtime.staging.look.is_some() {
        runtime.staging.look = None;
    }
}
