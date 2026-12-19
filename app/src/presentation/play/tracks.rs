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
use unmei_engine::stage::{MoveTrack, Placement, Position, Stage, Track};

use crate::failure::FailureRow;
use crate::presentation::assets::{sprite_asset_path, AssetWatch};
use crate::Runtime;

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

pub(super) fn apply_pose(
    placement: Placement,
    animation: Option<&SpriteAnimation>,
    sprite: &mut Sprite,
    transform: &mut Transform,
) {
    let (x, y, scale, rotation_deg, opacity, flip, z) = match animation {
        None => (
            placement.x,
            placement.y,
            placement.scale,
            0.0,
            1.0,
            placement.flip,
            placement.z(),
        ),
        Some(SpriteAnimation::Keyframed {
            track, elapsed_ms, ..
        }) => {
            let frame = keyframe_at(track, *elapsed_ms);
            (
                placement.x + frame.x,
                placement.y + frame.y,
                placement.scale * frame.scale,
                frame.rotation_deg,
                frame.opacity,
                placement.flip,
                placement.z(),
            )
        }
        Some(SpriteAnimation::Move {
            from,
            to,
            track,
            elapsed_ms,
        }) => {
            let pose = moved_placement(*from, *to, *track, *elapsed_ms);
            (pose.x, pose.y, pose.scale, 0.0, 1.0, pose.flip, pose.z())
        }
    };
    *transform = Transform::from_xyz(x, y, z)
        .with_scale(Vec3::splat(scale))
        .with_rotation(Quat::from_rotation_z(rotation_deg.to_radians()));
    sprite.flip_x = flip;
    sprite.color = Color::srgba(1.0, 1.0, 1.0, opacity);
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
            Some(position) => stage.placement(position),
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

fn spawn_sprite(
    commands: &mut Commands,
    npc_id: &str,
    pose: &str,
    placement: Placement,
    image: Handle<Image>,
    animation: Option<SpriteAnimation>,
) {
    let npc = NpcSprite {
        npc_id: npc_id.to_string(),
        pose: pose.to_string(),
        placement,
        animation,
        hiding: false,
    };
    let mut sprite = Sprite {
        image,
        flip_x: placement.flip,
        ..default()
    };
    let mut transform = Transform::default();
    apply_pose(
        placement,
        npc.animation.as_ref(),
        &mut sprite,
        &mut transform,
    );
    commands.spawn((npc, sprite, transform));
}

fn despawn_all(
    commands: &mut Commands,
    npcs: &mut Query<(Entity, &mut NpcSprite, &mut Sprite, &mut Transform)>,
) {
    for (entity, ..) in npcs.iter_mut() {
        commands.entity(entity).despawn();
    }
}

fn advance_animations(
    npcs: &mut Query<(Entity, &mut NpcSprite, &mut Sprite, &mut Transform)>,
    delta_ms: f32,
    cut_all: bool,
    finish_running: bool,
    despawn: &mut HashSet<Entity>,
) {
    for (entity, mut npc, mut sprite, mut transform) in npcs.iter_mut() {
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
                despawn.insert(entity);
            } else {
                apply_pose(npc.placement, None, &mut sprite, &mut transform);
            }
        } else {
            apply_pose(
                npc.placement,
                npc.animation.as_ref(),
                &mut sprite,
                &mut transform,
            );
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "each parameter is a distinct fact the sprite sync reads: the staging snapshot, the stage description, the presentation caches, asset loading and the cut conditions"
)]
pub(super) fn sync_npc_visuals(
    commands: &mut Commands,
    runtime: &Runtime,
    stage: &Stage,
    preview: Option<&StagePositionsPreview>,
    applied: &mut AppliedVisuals,
    watch: &mut AssetWatch,
    asset_server: &AssetServer,
    time: Option<&Time>,
    skip_on: bool,
    reduce_motion: bool,
    finish_running: bool,
    npcs: &mut Query<(Entity, &mut NpcSprite, &mut Sprite, &mut Transform)>,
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
            despawn_all(commands, npcs);
            if let Some(image) = watch.watch_image(
                asset_server,
                FailureRow::SpriteAsset,
                sprite_asset_path(&preview.npc_id, &preview.pose),
            ) {
                for position in Position::ALL {
                    spawn_sprite(
                        commands,
                        &preview.npc_id,
                        &preview.pose,
                        stage.placement(position),
                        image.clone(),
                        None,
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
        despawn_all(commands, npcs);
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
                spawn_sprite(commands, npc_id, pose, placement, image, None);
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
    advance_animations(npcs, delta_ms, cut_all, finish_running, &mut despawn);

    let placements = resolved_placements(stage, &runtime.staging);
    let mut active: BTreeMap<String, Entity> = BTreeMap::new();
    let mut hiding: BTreeMap<String, Vec<Entity>> = BTreeMap::new();
    for (entity, npc, _, _) in npcs.iter_mut() {
        if despawn.contains(&entity) {
            continue;
        }
        if npc.hiding {
            hiding.entry(npc.npc_id.clone()).or_default().push(entity);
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
            let Ok((_, mut npc, mut sprite, mut transform)) = npcs.get_mut(entity) else {
                continue;
            };
            if npc.pose != *new_pose {
                if let Some(image) = watch.watch_image(
                    asset_server,
                    FailureRow::SpriteAsset,
                    sprite_asset_path(npc_id, new_pose),
                ) {
                    sprite.image = image;
                    npc.pose = new_pose.clone();
                } else {
                    despawn.insert(entity);
                    continue;
                }
            }
            if npc.placement != placement {
                let from = if npc.animation.is_some() {
                    Placement {
                        x: transform.translation.x,
                        y: transform.translation.y,
                        scale: transform.scale.x,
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
                            &mut sprite,
                            &mut transform,
                        );
                    }
                    _ => {
                        npc.animation = None;
                        apply_pose(placement, None, &mut sprite, &mut transform);
                    }
                }
            }
        } else {
            for hidden in hiding.remove(npc_id).unwrap_or_default() {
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
            spawn_sprite(commands, npc_id, new_pose, placement, image, animation);
        }
    }

    for npc_id in old_sprites.keys() {
        if runtime.staging.sprites.contains_key(npc_id) {
            continue;
        }
        let Some(entity) = active.remove(npc_id) else {
            continue;
        };
        let Ok((_, mut npc, mut sprite, mut transform)) = npcs.get_mut(entity) else {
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
                    &mut sprite,
                    &mut transform,
                );
            }
            _ => {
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
