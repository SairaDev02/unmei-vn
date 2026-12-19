//! Stage sprite tracks: appear, hide and move playback for the play surface's
//! sprites (stage plugin spec §7, §10, §11).
//!
//! A track is one-shot and affects only the stage. The sync starts a track on
//! the staging transition that causes it, ages it on real time each frame, and
//! cuts it to its end on a key press, under text skip and with Reduce motion
//! on.

use std::collections::{BTreeMap, HashSet};

use bevy::prelude::*;
use unmei_engine::motion::{eased, Keyframe};
use unmei_engine::save::StagingState;
use unmei_engine::stage::{MoveTrack, Placement, Position, Stage, Track, Treatment};

use crate::failure::FailureRow;
use crate::presentation::assets::{sprite_asset_path, AssetWatch};
use crate::presentation::stage::{StageMaterial, StageQuad};
use crate::Runtime;

use super::staging::{remove_material, StageDraw};
use super::state::{AppliedVisuals, NpcSprite, StagePositionsPreview};

/// A key press's request to finish every running stage track at once.
#[derive(Resource, Default, Debug)]
pub(crate) struct StageTrackRequests {
    finish_running: bool,
}

impl StageTrackRequests {
    /// Finish every running stage track at the next sync, then let later tracks
    /// play from the start.
    pub(crate) fn finish_running(&mut self) {
        self.finish_running = true;
    }

    pub(super) fn take_finish_running(&mut self) -> bool {
        std::mem::take(&mut self.finish_running)
    }
}

type HidingSprites = BTreeMap<String, Vec<(Entity, Option<Handle<StageMaterial>>)>>;

/// One sprite's running track.
#[derive(Clone, Debug)]
pub(super) enum SpriteAnimation {
    Keyframed {
        track: Track,
        elapsed_ms: f32,
        remove_at_end: bool,
    },
    Move {
        from: Placement,
        to: Placement,
        track: MoveTrack,
        elapsed_ms: f32,
    },
}

impl SpriteAnimation {
    fn duration_ms(&self) -> u32 {
        match self {
            SpriteAnimation::Keyframed { track, .. } => track.duration_ms,
            SpriteAnimation::Move { track, .. } => track.duration_ms,
        }
    }

    fn elapsed_ms_mut(&mut self) -> &mut f32 {
        match self {
            SpriteAnimation::Keyframed { elapsed_ms, .. }
            | SpriteAnimation::Move { elapsed_ms, .. } => elapsed_ms,
        }
    }

    fn elapsed_ms(&self) -> f32 {
        match self {
            SpriteAnimation::Keyframed { elapsed_ms, .. }
            | SpriteAnimation::Move { elapsed_ms, .. } => *elapsed_ms,
        }
    }

    fn advance(&mut self, delta_ms: f32) {
        *self.elapsed_ms_mut() += delta_ms;
    }

    fn snap(&mut self) {
        let duration = self.duration_ms() as f32;
        *self.elapsed_ms_mut() = duration;
    }

    fn finished(&self) -> bool {
        self.elapsed_ms() >= self.duration_ms() as f32
    }

    fn remove_at_end(&self) -> bool {
        matches!(
            self,
            SpriteAnimation::Keyframed {
                remove_at_end: true,
                ..
            }
        )
    }
}

fn progress(elapsed_ms: f32, duration_ms: u32) -> f32 {
    if duration_ms == 0 {
        1.0
    } else {
        (elapsed_ms / duration_ms as f32).clamp(0.0, 1.0)
    }
}

fn keyframe_at(track: &Track, elapsed_ms: f32) -> Keyframe {
    let frames = &track.keyframes;
    match frames.as_slice() {
        [] => Keyframe::REST,
        [only] => *only,
        _ => {
            let count = frames.len();
            let scaled = progress(elapsed_ms, track.duration_ms) * (count - 1) as f32;
            let index = (scaled.floor() as usize).min(count - 2);
            let along = eased(scaled - index as f32, track.easing);
            frames[index].lerp(frames[index + 1], along)
        }
    }
}

fn moved_placement(from: Placement, to: Placement, track: MoveTrack, elapsed_ms: f32) -> Placement {
    let along = eased(progress(elapsed_ms, track.duration_ms), track.easing);
    Placement {
        x: from.x + (to.x - from.x) * along,
        y: from.y + (to.y - from.y) * along,
        scale: from.scale + (to.scale - from.scale) * along,
        layer: to.layer,
        flip: to.flip,
    }
}

#[derive(Clone, Copy, Debug)]
struct Pose {
    x: f32,
    y: f32,
    scale: f32,
    rotation_deg: f32,
    opacity: f32,
    flip: bool,
    z: f32,
}

fn pose_of(placement: Placement, animation: Option<&SpriteAnimation>) -> Pose {
    match animation {
        None => Pose {
            x: placement.x,
            y: placement.y,
            scale: placement.scale,
            rotation_deg: 0.0,
            opacity: 1.0,
            flip: placement.flip,
            z: placement.z(),
        },
        Some(SpriteAnimation::Keyframed {
            track, elapsed_ms, ..
        }) => {
            let frame = keyframe_at(track, *elapsed_ms);
            Pose {
                x: placement.x + frame.x,
                y: placement.y + frame.y,
                scale: placement.scale * frame.scale,
                rotation_deg: frame.rotation_deg,
                opacity: frame.opacity,
                flip: placement.flip,
                z: placement.z(),
            }
        }
        Some(SpriteAnimation::Move {
            from,
            to,
            track,
            elapsed_ms,
        }) => {
            let pose = moved_placement(*from, *to, *track, *elapsed_ms);
            Pose {
                x: pose.x,
                y: pose.y,
                scale: pose.scale,
                rotation_deg: 0.0,
                opacity: 1.0,
                flip: pose.flip,
                z: pose.z(),
            }
        }
    }
}

fn apply_pose(
    placement: Placement,
    animation: Option<&SpriteAnimation>,
    sprite: Option<&mut Sprite>,
    quad: Option<&mut StageQuad>,
    transform: &mut Transform,
    material: Option<&MeshMaterial2d<StageMaterial>>,
    draw: &mut Option<StageDraw>,
) {
    let pose = pose_of(placement, animation);
    if let Some(sprite) = sprite {
        *transform = Transform::from_xyz(pose.x, pose.y, pose.z)
            .with_scale(Vec3::splat(pose.scale))
            .with_rotation(Quat::from_rotation_z(pose.rotation_deg.to_radians()));
        sprite.flip_x = pose.flip;
        sprite.color = Color::srgba(1.0, 1.0, 1.0, pose.opacity);
        return;
    }
    let (Some(quad), Some(material)) = (quad, material) else {
        return;
    };
    transform.translation = Vec3::new(pose.x, pose.y, pose.z);
    transform.rotation = Quat::from_rotation_z(pose.rotation_deg.to_radians());
    quad.set_sprite_pose(pose.scale, pose.flip);
    let image_size = draw
        .as_ref()
        .and_then(|draw| draw.images.get(&quad.image).map(|image| image.size_f32()));
    let mut asset = draw
        .as_mut()
        .and_then(|draw| draw.materials.get_mut(&material.0));
    quad.apply(image_size, transform, asset.as_deref_mut());
    if let Some(mut asset) = asset {
        asset.tint = asset.tint.with_alpha(pose.opacity);
    }
}

fn set_sprite_image(
    image: Handle<Image>,
    sprite: Option<&mut Sprite>,
    quad: Option<&mut StageQuad>,
    material: Option<&MeshMaterial2d<StageMaterial>>,
    draw: &mut Option<StageDraw>,
) {
    if let Some(sprite) = sprite {
        sprite.image = image;
        return;
    }
    if let Some(quad) = quad {
        quad.set_image(image.clone());
        if let Some(material) = material {
            if let Some(mut asset) = draw
                .as_mut()
                .and_then(|draw| draw.materials.get_mut(&material.0))
            {
                asset.texture = image;
            }
        }
    }
}

pub(super) fn resolved_placements(
    stage: &Stage,
    staging: &StagingState,
) -> BTreeMap<String, Placement> {
    let positioned = |npc_id: &str| -> Option<Position> {
        staging
            .sprite_positions
            .get(npc_id)
            .and_then(|name| Position::parse(name))
    };
    let unplaced = staging
        .sprites
        .keys()
        .filter(|npc_id| positioned(npc_id).is_none())
        .count();
    let mut unplaced_index = 0;
    let mut placements = BTreeMap::new();
    for npc_id in staging.sprites.keys() {
        let placement = match positioned(npc_id) {
            Some(position) => stage.placed(npc_id, position),
            None => {
                let placement = stage.arranged(unplaced_index, unplaced);
                unplaced_index += 1;
                placement
            }
        };
        placements.insert(npc_id.clone(), placement);
    }
    placements
}

#[allow(
    clippy::too_many_arguments,
    reason = "the spawn carries the command, draw assets, identity, placement, image, animation and focus treatment in one place"
)]
fn spawn_sprite(
    commands: &mut Commands,
    draw: &mut Option<StageDraw>,
    npc_id: &str,
    pose: &str,
    placement: Placement,
    image: Handle<Image>,
    animation: Option<SpriteAnimation>,
    treatment: Treatment,
) {
    let npc = NpcSprite {
        npc_id: npc_id.to_string(),
        pose: pose.to_string(),
        placement,
        animation,
        hiding: false,
    };
    let drawn = pose_of(placement, npc.animation.as_ref());
    let rotation = Quat::from_rotation_z(drawn.rotation_deg.to_radians());
    if let Some(draw) = draw.as_mut() {
        let quad_mesh = draw.cache.quad(draw.meshes);
        let mut material = StageMaterial::new(image.clone(), treatment);
        material.tint = material.tint.with_alpha(drawn.opacity);
        let mut quad = StageQuad::sprite(image.clone(), drawn.scale, drawn.flip);
        let mut transform = Transform::from_xyz(drawn.x, drawn.y, drawn.z).with_rotation(rotation);
        let size = draw.images.get(&image).map(|image| image.size_f32());
        quad.apply(size, &mut transform, Some(&mut material));
        let material = draw.materials.add(material);
        commands.spawn((
            npc,
            Mesh2d(quad_mesh),
            MeshMaterial2d(material),
            transform,
            quad,
        ));
    } else {
        let mut sprite = Sprite {
            image,
            flip_x: drawn.flip,
            ..default()
        };
        sprite.color = Color::srgba(1.0, 1.0, 1.0, drawn.opacity);
        let transform = Transform::from_xyz(drawn.x, drawn.y, drawn.z)
            .with_scale(Vec3::splat(drawn.scale))
            .with_rotation(rotation);
        commands.spawn((npc, sprite, transform));
    }
}

#[allow(
    clippy::type_complexity,
    reason = "the query is the one sprite query shape shared by the track sync helpers"
)]
fn despawn_all(
    commands: &mut Commands,
    draw: &mut Option<StageDraw>,
    npcs: &mut Query<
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
) {
    for (entity, _, _, _, _, material) in npcs.iter_mut() {
        remove_material(draw, material);
        commands.entity(entity).despawn();
    }
}

#[allow(
    clippy::type_complexity,
    reason = "the query is the one sprite query shape shared by the track sync helpers"
)]
fn advance_animations(
    npcs: &mut Query<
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
    draw: &mut Option<StageDraw>,
    delta_ms: f32,
    cut_all: bool,
    finish_running: bool,
    despawn: &mut HashSet<Entity>,
) {
    for (entity, mut npc, mut transform, mut sprite, mut quad, material) in npcs.iter_mut() {
        if npc.animation.is_none() {
            continue;
        }
        let finished = {
            let animation = npc.animation.as_mut().expect("animation checked");
            if cut_all || finish_running {
                animation.snap();
            } else {
                animation.advance(delta_ms);
            }
            animation.finished()
        };
        if finished {
            let remove = npc
                .animation
                .as_ref()
                .is_some_and(SpriteAnimation::remove_at_end);
            npc.animation = None;
            if remove {
                npc.hiding = true;
                remove_material(draw, material);
                despawn.insert(entity);
            } else {
                apply_pose(
                    npc.placement,
                    None,
                    sprite.as_deref_mut(),
                    quad.as_deref_mut(),
                    &mut transform,
                    material,
                    draw,
                );
            }
        } else {
            apply_pose(
                npc.placement,
                npc.animation.as_ref(),
                sprite.as_deref_mut(),
                quad.as_deref_mut(),
                &mut transform,
                material,
                draw,
            );
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "each parameter is a distinct fact the sprite sync reads: the staging snapshot, the stage description, the presentation caches, asset loading and the cut conditions"
)]
pub(super) fn sync_npc_visuals(
    commands: &mut Commands,
    runtime: &Runtime,
    stage: &Stage,
    look: Treatment,
    preview: Option<&StagePositionsPreview>,
    speaking: Option<&str>,
    applied: &mut AppliedVisuals,
    watch: &mut AssetWatch,
    asset_server: &AssetServer,
    draw: &mut Option<StageDraw>,
    time: Option<&Time>,
    skip_on: bool,
    reduce_motion: bool,
    finish_running: bool,
    npcs: &mut Query<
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
) {
    if let Some(preview) = preview {
        let same_preview = applied
            .preview
            .as_ref()
            .is_some_and(|(npc_id, pose)| npc_id == &preview.npc_id && pose == &preview.pose);
        let changed = applied.force
            || !applied.initialized
            || !same_preview
            || applied.sprites != runtime.staging.sprites
            || applied.sprite_positions != runtime.staging.sprite_positions;
        if changed {
            despawn_all(commands, draw, npcs);
            if let Some(image) = watch.watch_image(
                asset_server,
                FailureRow::SpriteAsset,
                sprite_asset_path(&preview.npc_id, &preview.pose),
            ) {
                for position in Position::ALL {
                    spawn_sprite(
                        commands,
                        draw,
                        &preview.npc_id,
                        &preview.pose,
                        stage.placed(&preview.npc_id, position),
                        image.clone(),
                        None,
                        stage
                            .sprite_treatment(&preview.npc_id, speaking)
                            .combine(look),
                    );
                }
            }
            applied.sprites = runtime.staging.sprites.clone();
            applied.sprite_positions = runtime.staging.sprite_positions.clone();
            applied.preview = Some((preview.npc_id.clone(), preview.pose.clone()));
            applied.force = false;
            applied.initialized = true;
        }
        return;
    }

    let rebuild = applied.force || !applied.initialized || applied.preview.is_some();
    if rebuild {
        despawn_all(commands, draw, npcs);
        let placements = resolved_placements(stage, &runtime.staging);
        for (npc_id, pose) in &runtime.staging.sprites {
            let Some(placement) = placements.get(npc_id).copied() else {
                continue;
            };
            if let Some(image) = watch.watch_image(
                asset_server,
                FailureRow::SpriteAsset,
                sprite_asset_path(npc_id, pose),
            ) {
                spawn_sprite(
                    commands,
                    draw,
                    npc_id,
                    pose,
                    placement,
                    image,
                    None,
                    stage.sprite_treatment(npc_id, speaking).combine(look),
                );
            }
        }
        applied.sprites = runtime.staging.sprites.clone();
        applied.sprite_positions = runtime.staging.sprite_positions.clone();
        applied.preview = None;
        applied.force = false;
        applied.initialized = true;
        return;
    }

    let cut_all = skip_on || reduce_motion;
    let delta_ms = time.map_or(0.0, |time| time.delta_secs() * 1000.0);
    let mut despawn = HashSet::new();
    advance_animations(npcs, draw, delta_ms, cut_all, finish_running, &mut despawn);

    let placements = resolved_placements(stage, &runtime.staging);
    let mut active: BTreeMap<String, Entity> = BTreeMap::new();
    let mut hiding = HidingSprites::new();
    for (entity, npc, _, _, _, material) in npcs.iter_mut() {
        if despawn.contains(&entity) {
            continue;
        }
        if npc.hiding {
            hiding
                .entry(npc.npc_id.clone())
                .or_default()
                .push((entity, material.map(|material| material.0.clone())));
        } else {
            active.insert(npc.npc_id.clone(), entity);
        }
    }

    let old_sprites = applied.sprites.clone();
    for (npc_id, new_pose) in &runtime.staging.sprites {
        let Some(placement) = placements.get(npc_id).copied() else {
            continue;
        };
        if let Some(entity) = active.get(npc_id).copied() {
            let Ok((_, mut npc, mut transform, mut sprite, mut quad, material)) =
                npcs.get_mut(entity)
            else {
                continue;
            };
            let mut image_changed = false;
            if npc.pose != *new_pose {
                if let Some(image) = watch.watch_image(
                    asset_server,
                    FailureRow::SpriteAsset,
                    sprite_asset_path(npc_id, new_pose),
                ) {
                    set_sprite_image(
                        image,
                        sprite.as_deref_mut(),
                        quad.as_deref_mut(),
                        material,
                        draw,
                    );
                    npc.pose = new_pose.clone();
                    image_changed = true;
                } else {
                    remove_material(draw, material);
                    despawn.insert(entity);
                    continue;
                }
            }
            if npc.placement != placement {
                let from = if npc.animation.is_some() {
                    let current = pose_of(npc.placement, npc.animation.as_ref());
                    Placement {
                        x: current.x,
                        y: current.y,
                        scale: current.scale,
                        layer: npc.placement.layer,
                        flip: npc.placement.flip,
                    }
                } else {
                    npc.placement
                };
                npc.placement = placement;
                match stage.tracks.move_track {
                    Some(track) if !cut_all && track.duration_ms > 0 => {
                        npc.animation = Some(SpriteAnimation::Move {
                            from,
                            to: placement,
                            track,
                            elapsed_ms: 0.0,
                        });
                        apply_pose(
                            placement,
                            npc.animation.as_ref(),
                            sprite.as_deref_mut(),
                            quad.as_deref_mut(),
                            &mut transform,
                            material,
                            draw,
                        );
                    }
                    _ => {
                        npc.animation = None;
                        apply_pose(
                            placement,
                            None,
                            sprite.as_deref_mut(),
                            quad.as_deref_mut(),
                            &mut transform,
                            material,
                            draw,
                        );
                    }
                }
            } else if image_changed {
                apply_pose(
                    npc.placement,
                    npc.animation.as_ref(),
                    sprite.as_deref_mut(),
                    quad.as_deref_mut(),
                    &mut transform,
                    material,
                    draw,
                );
            }
        } else {
            for (hidden, material) in hiding.remove(npc_id).unwrap_or_default() {
                if let (Some(draw), Some(material)) = (draw.as_mut(), material) {
                    draw.materials.remove(material.id());
                }
                despawn.insert(hidden);
            }
            let Some(image) = watch.watch_image(
                asset_server,
                FailureRow::SpriteAsset,
                sprite_asset_path(npc_id, new_pose),
            ) else {
                continue;
            };
            let entering = !old_sprites.contains_key(npc_id);
            let animation = if entering && !cut_all {
                stage
                    .tracks
                    .appear
                    .as_ref()
                    .filter(|track| track.duration_ms > 0)
                    .map(|track| SpriteAnimation::Keyframed {
                        track: track.clone(),
                        elapsed_ms: 0.0,
                        remove_at_end: false,
                    })
            } else {
                None
            };
            spawn_sprite(
                commands,
                draw,
                npc_id,
                new_pose,
                placement,
                image,
                animation,
                stage.sprite_treatment(npc_id, speaking).combine(look),
            );
        }
    }

    for npc_id in old_sprites.keys() {
        if runtime.staging.sprites.contains_key(npc_id) {
            continue;
        }
        let Some(entity) = active.remove(npc_id) else {
            continue;
        };
        let Ok((_, mut npc, mut transform, mut sprite, mut quad, material)) = npcs.get_mut(entity)
        else {
            continue;
        };
        match stage.tracks.hide.as_ref() {
            Some(track) if !cut_all && track.duration_ms > 0 => {
                npc.hiding = true;
                npc.animation = Some(SpriteAnimation::Keyframed {
                    track: track.clone(),
                    elapsed_ms: 0.0,
                    remove_at_end: true,
                });
                apply_pose(
                    npc.placement,
                    npc.animation.as_ref(),
                    sprite.as_deref_mut(),
                    quad.as_deref_mut(),
                    &mut transform,
                    material,
                    draw,
                );
            }
            _ => {
                remove_material(draw, material);
                despawn.insert(entity);
            }
        }
    }

    applied.sprites = runtime.staging.sprites.clone();
    applied.sprite_positions = runtime.staging.sprite_positions.clone();
    applied.preview = None;
    applied.force = false;
    applied.initialized = true;
    for entity in despawn {
        commands.entity(entity).despawn();
    }
}
