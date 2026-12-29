//! The play surface's sync systems: staging visuals, the mix, audio playback,
//! the silent-degradation report and the reveal clock. The frame's words are
//! [`super::frame`]'s.

use bevy::prelude::*;
use bevy_kira_audio::{AudioChannel, AudioControl as AudioPlaybackControl};

use super::super::assets::{audio_asset_path, AssetWatch};
use super::super::stage::{StageImages, StageMaterial, StageQuad};
use super::backgrounds;
use super::blips::{self, BlipClock};
use super::reveal::{displayed_say, line_speed, TextReveal};
use super::staging::{apply_sprite_focus, remove_material, StageDraw};
use super::state::{
    AppliedAudio, AppliedVisuals, AppliedVolume, BackgroundCue, Bgm, NpcSprite, Sfx,
    StagePositionsPreview,
};
use super::tracks::{self, StageTrackRequests};
use crate::core::{SkipState, StageLook};
use crate::failure::{Failure, FailureRow, Failures};
use crate::menu::MenuState;
use crate::presentation::render::UiLook;
use crate::settings::{self, SettingsState};
use crate::{Runtime, VoiceBlip};
use unmei_engine::stage::Stage;

/// The stage's draw assets, optional so renderer-free test apps still drive
/// the sync without a renderer.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct StageAssets<'w> {
    pub(super) meshes: Option<ResMut<'w, Assets<Mesh>>>,
    pub(super) materials: Option<ResMut<'w, Assets<StageMaterial>>>,
    pub(super) images: Option<ResMut<'w, Assets<Image>>>,
    pub(super) stage_images: Option<ResMut<'w, StageImages>>,
}

/// The play surface's frame inputs that gate or cut stage motion: the clock,
/// text skip, Reduce motion, the key-press track requests and the background
/// cue a `bg` line left.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct StageFrameInputs<'w> {
    time: Option<Res<'w, Time>>,
    skip: Option<Res<'w, SkipState>>,
    settings: Option<Res<'w, SettingsState>>,
    cue: Option<ResMut<'w, BackgroundCue>>,
    track_requests: Option<ResMut<'w, StageTrackRequests>>,
}

/// Rebuild background + NPC sprite entities whenever the staging snapshot changes.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "one staging sync reads every draw input and both sprite query shapes through one exclusive ParamSet"
)]
pub(crate) fn sync_staging_visuals(
    mut commands: Commands,
    runtime: Res<Runtime>,
    cast: Option<Res<crate::core::CastIndex>>,
    menu: Option<Res<MenuState>>,
    stage: Option<Res<StageLook>>,
    positions_preview: Option<Res<StagePositionsPreview>>,
    mut inputs: StageFrameInputs,
    mut applied: ResMut<AppliedVisuals>,
    mut watch: ResMut<AssetWatch>,
    asset_server: Res<AssetServer>,
    mut assets: StageAssets,
    mut backgrounds: backgrounds::BackgroundQuads,
    mut npc_queries: ParamSet<(
        Query<
            (
                Entity,
                &mut NpcSprite,
                &mut Transform,
                Option<&mut Sprite>,
                Option<&mut StageQuad>,
                Option<&MeshMaterial2d<StageMaterial>>,
            ),
            With<NpcSprite>,
        >,
        Query<(&NpcSprite, &MeshMaterial2d<StageMaterial>)>,
    )>,
    vignettes: backgrounds::Vignettes,
) {
    let mut draw = match (
        assets.meshes.as_deref_mut(),
        assets.materials.as_deref_mut(),
        assets.images.as_deref_mut(),
        assets.stage_images.as_deref_mut(),
    ) {
        (Some(meshes), Some(materials), Some(images), Some(cache)) => Some(StageDraw {
            meshes,
            materials,
            images,
            cache,
        }),
        _ => None,
    };

    // The title's surfaces draw a neutral backdrop and nothing of the play
    // frame: the world sprites are removed while one is up, and the applied
    // bookkeeping is reset so entering play rebuilds them.
    if menu.as_deref().is_some_and(MenuState::title_surface_up) {
        if inputs.cue.as_deref().is_some_and(BackgroundCue::is_pending) {
            if let Some(cue) = inputs.cue.as_deref_mut() {
                cue.clear();
            }
        }
        if applied.title_clean {
            return;
        }
        backgrounds::despawn_all(&mut commands, &mut draw, &mut backgrounds, &vignettes);
        {
            let mut npcs = npc_queries.p0();
            for (entity, _, _, _, _, material) in npcs.iter_mut() {
                remove_material(&mut draw, material);
                commands.entity(entity).despawn();
            }
        }
        applied.bg = None;
        applied.sprites.clear();
        applied.sprite_positions.clear();
        applied.preview = None;
        applied.speaking = None;
        applied.look = None;
        applied.force = false;
        applied.initialized = false;
        applied.title_clean = true;
        return;
    }
    if applied.title_clean {
        applied.title_clean = false;
    }

    let reference;
    let stage = match stage.as_deref() {
        Some(look) => &look.0,
        None => {
            reference = Stage::reference();
            &reference
        }
    };
    let look_treatment = stage.looks.active(runtime.staging.look.as_deref());
    let look_changed = applied.look != runtime.staging.look;
    let speaking = if positions_preview.is_none() && !menu.as_deref().is_some_and(|menu| menu.open)
    {
        let speakers = crate::core::speakers(cast.as_deref(), &runtime);
        stage
            .speaking_sprite(
                &speakers,
                runtime.runner.wait(),
                runtime.staging.sprites.keys().map(String::as_str),
            )
            .map(str::to_string)
    } else {
        None
    };
    let request = if inputs.cue.as_deref().is_some_and(BackgroundCue::is_pending) {
        inputs.cue.as_deref_mut().and_then(BackgroundCue::take)
    } else {
        None
    };
    let finish_running = if inputs
        .track_requests
        .as_deref()
        .is_some_and(StageTrackRequests::is_pending)
    {
        inputs
            .track_requests
            .as_deref_mut()
            .is_some_and(StageTrackRequests::take_finish_running)
    } else {
        false
    };
    let reduce_motion = inputs
        .settings
        .as_deref()
        .is_some_and(SettingsState::reduce_motion);
    let skip_on = inputs.skip.as_deref().is_some_and(SkipState::is_on);
    backgrounds::sync_backgrounds(
        &mut commands,
        &runtime,
        stage,
        &mut applied,
        &mut watch,
        &asset_server,
        &mut draw,
        inputs.time.as_deref(),
        skip_on || reduce_motion,
        finish_running,
        request,
        &mut backgrounds,
        &vignettes,
    );
    {
        let mut npcs = npc_queries.p0();
        tracks::sync_npc_visuals(
            &mut commands,
            &runtime,
            stage,
            look_treatment,
            positions_preview.as_deref(),
            speaking.as_deref(),
            &mut applied,
            &mut watch,
            &asset_server,
            &mut draw,
            inputs.time.as_deref(),
            skip_on,
            reduce_motion,
            finish_running,
            &mut npcs,
        );
    }
    if applied.speaking != speaking || look_changed {
        if let Some(draw) = draw.as_mut() {
            let sprites = npc_queries.p1();
            apply_sprite_focus(
                draw.materials,
                &sprites,
                stage,
                speaking.as_deref(),
                look_treatment,
            );
        }
        applied.speaking = speaking;
    }
    if look_changed {
        applied.look = runtime.staging.look.clone();
    }
    if applied.force {
        applied.force = false;
    }
}

/// Apply the stored mix to the two app channels. Master scales each channel
/// arithmetically, mute forces silence, and the amplitude maps to decibels with
/// `0.0`/non-finite special-cased to [`settings::SILENCE_DECIBELS`]. A
/// `set_volume` re-applies to sounds already playing *and* is remembered for the
/// next `play`, so a change is audible immediately without a stop/play.
pub(crate) fn sync_audio_volume(
    settings: Option<Res<SettingsState>>,
    bgm: Option<Res<AudioChannel<Bgm>>>,
    sfx: Option<Res<AudioChannel<Sfx>>>,
    mut applied: ResMut<AppliedVolume>,
) {
    let Some(settings) = settings else {
        return;
    };
    let audio = &settings.settings.audio;
    let bgm_db = settings::amplitude_to_decibels(settings::effective_amplitude(
        audio.master,
        audio.music,
        audio.muted,
    ));
    let sfx_db = settings::amplitude_to_decibels(settings::effective_amplitude(
        audio.master,
        audio.sfx,
        audio.muted,
    ));
    if applied.bgm == bgm_db && applied.sfx == sfx_db {
        return;
    }
    // Only advance the bookkeeping for a channel that was actually set, so a
    // channel created after this system first ran still receives the mix.
    if applied.bgm != bgm_db {
        if let Some(bgm) = bgm {
            bgm.set_volume(bgm_db);
            applied.bgm = bgm_db;
        }
    }
    if applied.sfx != sfx_db {
        if let Some(sfx) = sfx {
            sfx.set_volume(sfx_db);
            applied.sfx = sfx_db;
        }
    }
}

/// Keep the BGM channel in step with `staging.bgm`: every `play` loops, `stop`
/// silences, and a load forces a fresh (re)start from the top.
pub(crate) fn sync_audio(
    runtime: Res<Runtime>,
    menu: Option<Res<MenuState>>,
    mut applied: ResMut<AppliedAudio>,
    mut watch: ResMut<AssetWatch>,
    asset_server: Res<AssetServer>,
    bgm: Res<AudioChannel<Bgm>>,
) {
    // The title's surfaces are silent: the entry scene's `play` is staged but
    // does not sound. Stopping here and dropping the applied id makes entering
    // play start the track from the top, exactly as a load does.
    if menu.as_deref().is_some_and(MenuState::title_surface_up) {
        bgm.stop();
        applied.bgm = None;
        applied.force = false;
        return;
    }
    if !applied.force && applied.bgm == runtime.staging.bgm {
        return;
    }
    bgm.stop();
    if let Some(id) = &runtime.staging.bgm {
        // Row 5: a missing or undecodable track is silence — the channel is
        // stopped and nothing plays until the next `play`.
        if let Some(source) =
            watch.watch_audio(&asset_server, FailureRow::BgmAsset, audio_asset_path(id))
        {
            bgm.play(source).looped();
        }
    }
    applied.bgm = runtime.staging.bgm.clone();
    applied.force = false;
}

/// Report the silent asset degradations the load sites are watching (rows 3–6):
/// one `warn!` under `unmei::failure` per path, and never a Notice.
///
/// Each row is chosen at its load site; this system only turns each settled
/// failure into a [`Failure`] and hands it to the funnel. A failed path is
/// remembered, so a repeated `bg`/`sprite`/`play` command or a re-`load` of a
/// failed path logs exactly once; a loaded asset is dropped without a line.
pub(crate) fn report_silent_degradations(
    asset_server: Res<AssetServer>,
    mut watch: ResMut<AssetWatch>,
    mut failures: Failures,
) {
    for (row, path, error) in watch.settle(&asset_server) {
        failures.report(Failure::new(row, format!("`{path}`: {error}")));
    }
}

/// Age the reveal by the frame's unpaused time, and sound the voice blip of each
/// character it reveals (sounds and speaker style spec §6). Frozen while the
/// overlay is open: the clock resumes where it stopped on resume.
///
/// The blip gate is the wall clock: a revealed character that is not whitespace
/// and not Unicode punctuation asks for one blip, and [`BlipClock`] lets at most
/// one through every 50 ms whatever the player's speed and the speaker's pace.
/// No blip plays at Instant, while text skip runs, for a line already completed
/// by a press, for a speaker whose entry names no `blip`, or with Voice blips
/// off.
#[allow(
    clippy::too_many_arguments,
    reason = "each parameter is a distinct fact the blip decision reads: the clock, the overlay, text skip, the parked line, the look, the stored blip switch, the reveal and the blip sink"
)]
pub(crate) fn advance_reveal(
    time: Res<Time>,
    menu: Res<MenuState>,
    skip: Option<Res<SkipState>>,
    runtime: Res<Runtime>,
    cast: Option<Res<crate::core::CastIndex>>,
    look: Option<Res<UiLook>>,
    settings: Option<Res<SettingsState>>,
    mut reveal: ResMut<TextReveal>,
    mut blip_clock: ResMut<BlipClock>,
    mut blips: MessageWriter<VoiceBlip>,
) {
    let delta = time.delta_secs();
    blip_clock.tick(delta);
    if menu.open {
        return;
    }
    let Some(wait) = runtime.runner.wait() else {
        return;
    };
    let speakers = crate::core::speakers(cast.as_deref(), &runtime);
    let speed = line_speed(settings.as_deref(), look.as_deref(), Some(wait), &speakers);
    if !reveal.is_revealing(wait, speed) {
        return;
    }
    let rendered = displayed_say(look.as_deref(), &runtime);
    let display_text = rendered
        .as_ref()
        .map(|rendered| rendered.prose.as_str())
        .unwrap_or_else(|| match wait {
            unmei_engine::runner::Wait::Say { text, .. } => text.as_str(),
            _ => "",
        });
    let total = display_text.chars().count();
    let before = reveal.chars_shown_for(speed, total);
    reveal.advance(delta, wait, speed);
    let blip = reveal_blip(
        wait,
        display_text,
        before..reveal.chars_shown_for(speed, total),
        skip.as_deref(),
        settings.as_deref(),
        look.as_deref(),
        &speakers,
    );
    if let Some(file) = blip {
        if blip_clock.take() {
            blips.write(VoiceBlip { file });
        }
    }
}

/// The blip file the characters `before..after` of the parked line ask for, when
/// the keepable conditions hold: the line is a say-line whose speaker's entry
/// names a `blip`, text skip is not running, Voice blips is on, and at least one
/// of the newly revealed characters is not whitespace or Unicode punctuation.
fn reveal_blip(
    wait: &unmei_engine::runner::Wait,
    display_text: &str,
    revealed: std::ops::Range<usize>,
    skip: Option<&SkipState>,
    settings: Option<&SettingsState>,
    look: Option<&UiLook>,
    cast: &unmei_engine::Speakers<'_>,
) -> Option<String> {
    if revealed.is_empty()
        || skip.is_some_and(SkipState::is_on)
        || settings.is_some_and(|settings| !settings.voice_blips())
    {
        return None;
    }
    let unmei_engine::runner::Wait::Say { speaker, .. } = wait else {
        return None;
    };
    let look = look?;
    let file = look
        .speaker_style(cast, speaker)
        .and_then(|style| style.blip.clone())?;
    let sounds = display_text
        .chars()
        .skip(revealed.start)
        .take(revealed.len())
        .any(blips::sounds);
    sounds.then_some(file)
}
