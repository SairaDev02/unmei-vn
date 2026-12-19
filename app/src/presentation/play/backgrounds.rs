//! The play surface's background draws and the transition a `bg` line asks for
//! (stage plugin spec §8, §10).
//!
//! A transition is a named pair of keyframed tracks: the old background quad
//! keeps drawing the `from` track while the new quad draws the `to` track over
//! the stage's clear colour. The sync starts both on the staging change the core
//! recorded as a [`BackgroundCue`], ages them on real time, and cuts them to
//! their end on a key press, under text skip and with Reduce motion on. A load,
//! the title and a rebuild show the new background at its end state and replay
//! nothing.

use bevy::prelude::*;
use unmei_engine::motion::{sample, Keyframe};
use unmei_engine::stage::{BackgroundFrame, BackgroundStyle, Stage, Track, Transition, Treatment};

use crate::failure::FailureRow;
use crate::presentation::assets::{background_asset_path, AssetWatch};
use crate::presentation::stage::{BackgroundVignette, StageMaterial, StageQuad};
use crate::Runtime;

use super::staging::{remove_material, spawn_background, StageDraw};
use super::state::{AppliedVisuals, BackgroundRequest, BackgroundSprite, NpcSprite};

/// One background quad's running transition track: the outgoing old background
/// draws `from` and leaves at its end, the incoming new one draws `to`.
#[derive(Component)]
pub(crate) struct BackgroundFade {
    pub(super) track: Track,
    pub(super) elapsed_ms: f32,
    pub(super) outgoing: bool,
    pub(super) base_alpha: f32,
}

#[allow(
    clippy::type_complexity,
    reason = "one background quad query carries its transform, both draw shapes, the material and the fade state"
)]
pub(super) type BackgroundQuads<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Transform,
        Option<&'static mut Sprite>,
        Option<&'static mut StageQuad>,
        Option<&'static MeshMaterial2d<StageMaterial>>,
        Option<&'static mut BackgroundFade>,
    ),
    (With<BackgroundSprite>, Without<NpcSprite>),
>;

#[allow(
    clippy::type_complexity,
    reason = "the vignette query pairs each vignette child's material with its parent background"
)]
pub(super) type Vignettes<'w, 's> = Query<
    'w,
    's,
    (
        &'static ChildOf,
        &'static MeshMaterial2d<StageMaterial>,
        &'static BackgroundVignette,
    ),
>;

#[allow(
    clippy::too_many_arguments,
    reason = "the background sync reads the staging snapshot, the stage description, draw assets, the cut conditions and the cue in one place"
)]
pub(super) fn sync_backgrounds(
    commands: &mut Commands,
    runtime: &Runtime,
    stage: &Stage,
    applied: &mut AppliedVisuals,
    watch: &mut AssetWatch,
    asset_server: &AssetServer,
    draw: &mut Option<StageDraw>,
    time: Option<&Time>,
    cut_all: bool,
    finish_running: bool,
    request: Option<BackgroundRequest>,
    backgrounds: &mut BackgroundQuads,
    vignettes: &Vignettes,
) {
    advance(
        commands,
        draw,
        stage.background,
        time,
        cut_all,
        finish_running,
        backgrounds,
        vignettes,
    );

    let want_bg = runtime.staging.background.clone();
    if !(applied.force || applied.bg != want_bg || applied.look != runtime.staging.look) {
        return;
    }
    let look_changed = applied.look != runtime.staging.look;
    let transition =
        if cut_all || applied.force || !applied.initialized || applied.bg.is_none() || look_changed
        {
            None
        } else {
            request.and_then(|request| stage.transition(request.transition.as_deref()).cloned())
        };
    match (transition, want_bg.as_deref()) {
        (Some(transition), Some(id)) => start_transition(
            commands,
            runtime,
            stage,
            applied,
            watch,
            asset_server,
            draw,
            transition,
            id,
            backgrounds,
            vignettes,
        ),
        _ => {
            despawn_all(commands, draw, backgrounds, vignettes);
            if let Some(id) = &want_bg {
                spawn_new(
                    commands,
                    runtime,
                    stage,
                    id,
                    watch,
                    asset_server,
                    draw,
                    None,
                );
            }
        }
    }
    applied.bg = want_bg;
}

/// One background's style with the active look applied on top of its own
/// treatment (stage plugin spec §6): the tint, brightness, saturation and
/// vignette the background quad draws with.
fn styled(stage: &Stage, id: &str, look: Treatment) -> BackgroundStyle {
    let mut style = stage.backgrounds.style(id);
    style.treatment = style.treatment.combine(look);
    style
}

pub(super) fn despawn_all(
    commands: &mut Commands,
    draw: &mut Option<StageDraw>,
    backgrounds: &mut BackgroundQuads,
    vignettes: &Vignettes,
) {
    for (entity, _, _, _, material, _) in backgrounds.iter_mut() {
        remove_material(draw, material);
        commands.entity(entity).despawn();
    }
    for (_, material, _) in vignettes {
        remove_material(draw, Some(material));
    }
}

fn remove_background(
    commands: &mut Commands,
    draw: &mut Option<StageDraw>,
    entity: Entity,
    material: Option<&MeshMaterial2d<StageMaterial>>,
    vignettes: &Vignettes,
) {
    remove_material(draw, material);
    for (child, material, _) in vignettes {
        if child.parent() == entity {
            remove_material(draw, Some(material));
        }
    }
    commands.entity(entity).despawn();
}

#[allow(
    clippy::too_many_arguments,
    reason = "advancing every running background fade reads the clock, the cut conditions and both quad queries"
)]
fn advance(
    commands: &mut Commands,
    draw: &mut Option<StageDraw>,
    frame: BackgroundFrame,
    time: Option<&Time>,
    cut_all: bool,
    finish_running: bool,
    backgrounds: &mut BackgroundQuads,
    vignettes: &Vignettes,
) {
    let delta_ms = time.map_or(0.0, |time| time.delta_secs() * 1000.0);
    let mut leaving = Vec::new();
    for (entity, mut transform, mut sprite, mut quad, material, fade) in backgrounds.iter_mut() {
        let Some(mut fade) = fade else {
            continue;
        };
        if cut_all || finish_running {
            fade.elapsed_ms = fade.track.duration_ms as f32;
        } else {
            fade.elapsed_ms += delta_ms;
        }
        let keyframe = sample(
            &fade.track.keyframes,
            fade.track.duration_ms,
            fade.track.easing,
            fade.elapsed_ms,
        );
        apply_pose(
            frame,
            keyframe,
            fade.base_alpha,
            sprite.as_deref_mut(),
            quad.as_deref_mut(),
            material,
            &mut transform,
            draw,
        );
        apply_vignette(entity, keyframe.opacity, vignettes, draw);
        if fade.elapsed_ms >= fade.track.duration_ms as f32 {
            if fade.outgoing {
                leaving.push((entity, material.cloned()));
            } else {
                commands.entity(entity).remove::<BackgroundFade>();
            }
        }
    }
    for (entity, material) in leaving {
        remove_background(commands, draw, entity, material.as_ref(), vignettes);
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "starting the transition converts the old quad in place and spawns the new one with its assets"
)]
fn start_transition(
    commands: &mut Commands,
    runtime: &Runtime,
    stage: &Stage,
    applied: &AppliedVisuals,
    watch: &mut AssetWatch,
    asset_server: &AssetServer,
    draw: &mut Option<StageDraw>,
    transition: Transition,
    new_id: &str,
    backgrounds: &mut BackgroundQuads,
    vignettes: &Vignettes,
) {
    let old_id = applied.bg.clone().unwrap_or_default();
    let look = stage.looks.active(runtime.staging.look.as_deref());
    let old_base_alpha = styled(stage, &old_id, look).treatment.tint.a;
    let mut keep = None;
    let mut stale = Vec::new();
    for (entity, _, _, _, material, fade) in backgrounds.iter_mut() {
        let outgoing = fade.is_some_and(|fade| fade.outgoing);
        if !outgoing && keep.is_none() {
            keep = Some(entity);
        } else {
            stale.push((entity, material.cloned()));
        }
    }
    for (entity, material) in stale {
        remove_background(commands, draw, entity, material.as_ref(), vignettes);
    }
    if let Some(old) = keep {
        let keyframe = sample(
            &transition.from.keyframes,
            transition.from.duration_ms,
            transition.from.easing,
            0.0,
        );
        if let Ok((_, mut transform, mut sprite, mut quad, material, fade)) =
            backgrounds.get_mut(old)
        {
            apply_pose(
                stage.background,
                keyframe,
                old_base_alpha,
                sprite.as_deref_mut(),
                quad.as_deref_mut(),
                material,
                &mut transform,
                draw,
            );
            apply_vignette(old, keyframe.opacity, vignettes, draw);
            let running = BackgroundFade {
                track: transition.from,
                elapsed_ms: 0.0,
                outgoing: true,
                base_alpha: old_base_alpha,
            };
            match fade {
                Some(mut fade) => *fade = running,
                None => {
                    commands.entity(old).insert(running);
                }
            }
        }
    }
    let entering = BackgroundFade {
        track: transition.to,
        elapsed_ms: 0.0,
        outgoing: false,
        base_alpha: styled(stage, new_id, look).treatment.tint.a,
    };
    spawn_new(
        commands,
        runtime,
        stage,
        new_id,
        watch,
        asset_server,
        draw,
        Some(entering),
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "one background spawn resolves the texture, the style, the frame and the optional fade"
)]
fn spawn_new(
    commands: &mut Commands,
    runtime: &Runtime,
    stage: &Stage,
    id: &str,
    watch: &mut AssetWatch,
    asset_server: &AssetServer,
    draw: &mut Option<StageDraw>,
    fade: Option<BackgroundFade>,
) {
    let style = styled(
        stage,
        id,
        stage.looks.active(runtime.staging.look.as_deref()),
    );
    let frame = stage.background;
    // Row 3: a missing or undecodable background leaves nothing drawn and logs
    // once; the next `bg` replaces it.
    let texture = match (&style.image, draw.as_mut()) {
        (Some(path), Some(draw)) => draw.cache.stage_file(&runtime.pack_root, path, draw.images),
        _ => watch.watch_image(
            asset_server,
            FailureRow::BackgroundAsset,
            background_asset_path(id),
        ),
    };
    let Some(texture) = texture else {
        return;
    };
    match draw.as_mut() {
        Some(draw) => {
            spawn_background(commands, draw, frame, &style, texture, fade);
        }
        None => {
            let keyframe = fade.as_ref().map_or(Keyframe::REST, |fade| {
                sample(
                    &fade.track.keyframes,
                    fade.track.duration_ms,
                    fade.track.easing,
                    0.0,
                )
            });
            let mut entity = commands.spawn((
                BackgroundSprite,
                Sprite {
                    image: texture,
                    custom_size: Some(Vec2::new(frame.width, frame.height)),
                    color: Color::srgba(1.0, 1.0, 1.0, keyframe.opacity),
                    ..default()
                },
                Transform::from_xyz(frame.x + keyframe.x, frame.y + keyframe.y, frame.z())
                    .with_scale(Vec3::splat(keyframe.scale))
                    .with_rotation(Quat::from_rotation_z(keyframe.rotation_deg.to_radians())),
            ));
            if let Some(fade) = fade {
                entity.insert(fade);
            }
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "one pose application touches the transform and whichever draw shape the app carries"
)]
fn apply_pose(
    frame: BackgroundFrame,
    keyframe: Keyframe,
    base_alpha: f32,
    sprite: Option<&mut Sprite>,
    quad: Option<&mut StageQuad>,
    material: Option<&MeshMaterial2d<StageMaterial>>,
    transform: &mut Transform,
    draw: &mut Option<StageDraw>,
) {
    transform.translation = Vec3::new(frame.x + keyframe.x, frame.y + keyframe.y, frame.z());
    transform.rotation = Quat::from_rotation_z(keyframe.rotation_deg.to_radians());
    if let Some(sprite) = sprite {
        transform.scale = Vec3::splat(keyframe.scale);
        sprite.color = Color::srgba(1.0, 1.0, 1.0, keyframe.opacity);
        return;
    }
    let (Some(quad), Some(material)) = (quad, material) else {
        return;
    };
    let image_size = draw
        .as_ref()
        .and_then(|draw| draw.images.get(&quad.image).map(|image| image.size_f32()));
    let mut asset = draw
        .as_mut()
        .and_then(|draw| draw.materials.get_mut(&material.0));
    quad.apply(image_size, transform, asset.as_deref_mut());
    if let Some((size, _)) = quad.geometry(image_size) {
        transform.scale = Vec3::new(size.x * keyframe.scale, size.y * keyframe.scale, 1.0);
    }
    if let Some(mut asset) = asset {
        asset.tint = asset.tint.with_alpha(base_alpha * keyframe.opacity);
    }
}

fn apply_vignette(
    parent: Entity,
    opacity: f32,
    vignettes: &Vignettes,
    draw: &mut Option<StageDraw>,
) {
    let Some(draw) = draw.as_mut() else {
        return;
    };
    for (child, material, vignette) in vignettes {
        if child.parent() != parent {
            continue;
        }
        if let Some(mut asset) = draw.materials.get_mut(&material.0) {
            asset.tint = asset.tint.with_alpha(vignette.strength * opacity);
        }
    }
}
