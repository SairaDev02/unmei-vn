//! The play surface's sync systems: staging visuals, the mix, audio playback,
//! the silent-degradation report and the reveal clock. The frame's words are
//! [`super::frame`]'s.

use bevy::prelude::*;
use bevy_kira_audio::{AudioChannel, AudioControl as AudioPlaybackControl};

use super::super::assets::{
    audio_asset_path, background_asset_path, sprite_asset_path, AssetWatch,
};
use super::super::stage::{BackgroundVignette, StageImages, StageMaterial};
use super::blips::{self, BlipClock};
use super::reveal::{line_speed, TextReveal};
use super::staging::{
    apply_sprite_focus, despawn_backgrounds, despawn_sprites, spawn_background, spawn_sprite,
    StageDraw,
};
use super::state::{
    AppliedAudio, AppliedVisuals, AppliedVolume, BackgroundSprite, Bgm, NpcSprite, Sfx,
    StagePositionsPreview,
};
use crate::core::{SkipState, StageLook};
use crate::failure::{Failure, FailureRow, Failures};
use crate::menu::MenuState;
use crate::presentation::render::UiLook;
use crate::settings::{self, SettingsState};
use crate::{Runtime, VoiceBlip};
use unmei_engine::stage::{Placement, Position, Stage, Treatment};

/// Rebuild background + NPC sprite entities whenever the staging snapshot changes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_staging_visuals(
    mut commands: Commands,
    runtime: Res<Runtime>,
    menu: Option<Res<MenuState>>,
    stage: Option<Res<StageLook>>,
    positions_preview: Option<Res<StagePositionsPreview>>,
    mut applied: ResMut<AppliedVisuals>,
    mut watch: ResMut<AssetWatch>,
    asset_server: Res<AssetServer>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut materials: Option<ResMut<Assets<StageMaterial>>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut stage_images: Option<ResMut<StageImages>>,
    backgrounds: Query<(Entity, Option<&MeshMaterial2d<StageMaterial>>), With<BackgroundSprite>>,
    npcs: Query<(Entity, Option<&MeshMaterial2d<StageMaterial>>), With<NpcSprite>>,
    sprite_materials: Query<(&NpcSprite, &MeshMaterial2d<StageMaterial>)>,
    vignettes: Query<&MeshMaterial2d<StageMaterial>, With<BackgroundVignette>>,
) {
    let mut draw = match (
        meshes.as_deref_mut(),
        materials.as_deref_mut(),
        images.as_deref_mut(),
        stage_images.as_deref_mut(),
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
        despawn_backgrounds(&mut commands, &mut draw, &backgrounds, &vignettes);
        despawn_sprites(&mut commands, &mut draw, &npcs);
        applied.bg = None;
        applied.sprites.clear();
        applied.sprite_positions.clear();
        applied.preview = None;
        applied.speaking = None;
        applied.force = false;
        return;
    }

    let reference;
    let stage = match stage.as_deref() {
        Some(look) => &look.0,
        None => {
            reference = Stage::reference();
            &reference
        }
    };
    let speaking = if positions_preview.is_none() && !menu.as_deref().is_some_and(|menu| menu.open)
    {
        let speakers = unmei_engine::Speakers::new(&runtime.runner.pack().npcs);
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
    let want_bg = runtime.staging.background.clone();
    if applied.force || applied.bg != want_bg {
        despawn_backgrounds(&mut commands, &mut draw, &backgrounds, &vignettes);
        if let Some(id) = &want_bg {
            let style = stage.backgrounds.style(id);
            let frame = stage.background;
            // Row 3: a missing or undecodable background leaves nothing drawn
            // and logs once; the next `bg` replaces it.
            let texture = match (&style.image, draw.as_mut()) {
                (Some(path), Some(draw)) => {
                    draw.cache.stage_file(&runtime.pack_root, path, draw.images)
                }
                _ => watch.watch_image(
                    &asset_server,
                    FailureRow::BackgroundAsset,
                    background_asset_path(id),
                ),
            };
            if let Some(texture) = texture {
                match draw.as_mut() {
                    Some(draw) => {
                        spawn_background(&mut commands, draw, frame, &style, texture);
                    }
                    None => {
                        commands.spawn((
                            BackgroundSprite,
                            Sprite {
                                image: texture,
                                custom_size: Some(Vec2::new(frame.width, frame.height)),
                                ..default()
                            },
                            Transform::from_xyz(frame.x, frame.y, frame.z()),
                        ));
                    }
                }
            }
        }
        applied.bg = want_bg;
    }

    let preview_key = positions_preview
        .as_deref()
        .map(|preview| (preview.npc_id.clone(), preview.pose.clone()));
    if applied.force
        || applied.sprites != runtime.staging.sprites
        || applied.sprite_positions != runtime.staging.sprite_positions
        || applied.preview != preview_key
    {
        despawn_sprites(&mut commands, &mut draw, &npcs);
        if let Some(preview) = positions_preview.as_deref() {
            if let Some(image) = watch.watch_image(
                &asset_server,
                FailureRow::SpriteAsset,
                sprite_asset_path(&preview.npc_id, &preview.pose),
            ) {
                for position in Position::ALL {
                    let placement = stage.placed(&preview.npc_id, position);
                    match draw.as_mut() {
                        Some(draw) => spawn_sprite(
                            &mut commands,
                            draw,
                            &preview.npc_id,
                            placement,
                            image.clone(),
                            Treatment::NEUTRAL,
                        ),
                        None => {
                            commands.spawn((
                                NpcSprite {
                                    npc_id: preview.npc_id.clone(),
                                },
                                Sprite {
                                    image: image.clone(),
                                    flip_x: placement.flip,
                                    ..default()
                                },
                                Transform::from_xyz(placement.x, placement.y, placement.z())
                                    .with_scale(Vec3::splat(placement.scale)),
                            ));
                        }
                    }
                }
            }
        } else {
            let positioned = |npc_id: &str| -> Option<Position> {
                runtime
                    .staging
                    .sprite_positions
                    .get(npc_id)
                    .and_then(|name| Position::parse(name))
            };
            let unplaced = runtime
                .staging
                .sprites
                .keys()
                .filter(|npc_id| positioned(npc_id).is_none())
                .count();
            let mut unplaced_index = 0;
            let mut draws: Vec<(&String, &String, Placement)> = runtime
                .staging
                .sprites
                .iter()
                .map(|(npc_id, pose)| {
                    let placement = match positioned(npc_id) {
                        Some(position) => stage.placed(npc_id, position),
                        None => {
                            let placement = stage.arranged(unplaced_index, unplaced);
                            unplaced_index += 1;
                            placement
                        }
                    };
                    (npc_id, pose, placement)
                })
                .collect();
            draws.sort_by(|left, right| {
                left.2
                    .layer
                    .cmp(&right.2.layer)
                    .then_with(|| left.0.cmp(right.0))
            });
            for (npc_id, pose, placement) in draws {
                // Row 4: only the failed pose is absent; the other sprites stay.
                if let Some(image) = watch.watch_image(
                    &asset_server,
                    FailureRow::SpriteAsset,
                    sprite_asset_path(npc_id, pose),
                ) {
                    match draw.as_mut() {
                        Some(draw) => spawn_sprite(
                            &mut commands,
                            draw,
                            npc_id,
                            placement,
                            image,
                            stage.sprite_treatment(npc_id, speaking.as_deref()),
                        ),
                        None => {
                            commands.spawn((
                                NpcSprite {
                                    npc_id: npc_id.clone(),
                                },
                                Sprite {
                                    image,
                                    flip_x: placement.flip,
                                    ..default()
                                },
                                Transform::from_xyz(placement.x, placement.y, placement.z())
                                    .with_scale(Vec3::splat(placement.scale)),
                            ));
                        }
                    }
                }
            }
        }
        applied.sprites = runtime.staging.sprites.clone();
        applied.sprite_positions = runtime.staging.sprite_positions.clone();
        applied.preview = preview_key;
        applied.speaking = speaking.clone();
    }

    if applied.speaking != speaking {
        if let Some(draw) = draw.as_mut() {
            apply_sprite_focus(
                draw.materials,
                &sprite_materials,
                stage,
                speaking.as_deref(),
            );
        }
        applied.speaking = speaking;
    }

    applied.force = false;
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
    let Some(wait) = runtime.runner.wait().cloned() else {
        return;
    };
    let speed = line_speed(settings.as_deref(), look.as_deref(), &runtime, Some(&wait));
    let revealing = reveal.is_revealing(&wait, speed);
    let before = reveal.chars_shown(speed);
    reveal.advance(delta, &wait, speed);
    if !revealing {
        return;
    }
    let blip = reveal_blip(
        &wait,
        before,
        reveal.chars_shown(speed),
        skip.as_deref(),
        settings.as_deref(),
        look.as_deref(),
        &runtime,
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
    before: usize,
    after: usize,
    skip: Option<&SkipState>,
    settings: Option<&SettingsState>,
    look: Option<&UiLook>,
    runtime: &Runtime,
) -> Option<String> {
    if after <= before
        || skip.is_some_and(SkipState::is_on)
        || settings.is_some_and(|settings| !settings.voice_blips())
    {
        return None;
    }
    let unmei_engine::runner::Wait::Say { speaker, text } = wait else {
        return None;
    };
    let look = look?;
    let cast = unmei_engine::Speakers::new(&runtime.runner.pack().npcs);
    let file = look
        .speaker_style(&cast, speaker)
        .and_then(|style| style.blip.clone())?;
    let sounds = text
        .chars()
        .skip(before)
        .take(after - before)
        .any(blips::sounds);
    sounds.then_some(file)
}
