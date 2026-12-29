//! Stage sprite tracks: appear, hide and move playback for the play surface's
//! sprites (stage plugin spec §7, §10, §11).
//!
//! A track is one-shot and affects only the stage. The sync starts a track on
//! the staging transition that causes it, ages it on real time each frame, and
//! cuts it to its end on a key press, under text skip and with Reduce motion
//! on.

use std::collections::{BTreeMap, HashSet};

use bevy::prelude::*;
use unmei_engine::stage::{sprite_z, Placement, Position, Stage, Treatment};

use crate::failure::FailureRow;
use crate::presentation::assets::{sprite_asset_path, AssetWatch};
use crate::presentation::stage::{StageMaterial, StageQuad};
use crate::Runtime;

use super::placement::{
    apply_sprite_pose, pose_of, resolved_placements, set_sprite_image, spawn_sprite,
    SpriteAnimation,
};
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

    pub(super) fn is_pending(&self) -> bool {
        self.finish_running
    }
}

type HidingSprites = BTreeMap<String, Vec<(Entity, Option<Handle<StageMaterial>>)>>;

#[allow(
    clippy::type_complexity,
    reason = "the one sprite query shape shared by the track sync helpers"
)]
pub(super) type NpcQuads<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut NpcSprite,
        &'static mut Transform,
        Option<&'static mut Sprite>,
        Option<&'static mut StageQuad>,
        Option<&'static MeshMaterial2d<StageMaterial>>,
    ),
    With<NpcSprite>,
>;

fn despawn_all(commands: &mut Commands, draw: &mut Option<StageDraw>, npcs: &mut NpcQuads) {
    for (entity, _, _, _, _, material) in npcs.iter_mut() {
        remove_material(draw, material);
        commands.entity(entity).despawn();
    }
}

fn advance_animations(
    npcs: &mut NpcQuads,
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
        let z = npc.z;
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
                apply_sprite_pose(
                    npc.placement,
                    z,
                    None,
                    sprite.as_deref_mut(),
                    quad.as_deref_mut(),
                    &mut transform,
                    material,
                    draw,
                );
            }
        } else {
            apply_sprite_pose(
                npc.placement,
                z,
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
    npcs: &mut NpcQuads,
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
                    let placement = stage.placed(&preview.npc_id, position);
                    spawn_sprite(
                        commands,
                        draw,
                        &preview.npc_id,
                        &preview.pose,
                        placement,
                        placement.z(),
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
        let zs = sprite_z(&placements);
        for (npc_id, pose) in &runtime.staging.sprites {
            let Some(placement) = placements.get(npc_id).copied() else {
                continue;
            };
            let z = zs.get(npc_id).copied().unwrap_or_else(|| placement.z());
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
                    z,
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

    let staging_same = applied.sprites == runtime.staging.sprites
        && applied.sprite_positions == runtime.staging.sprite_positions;
    let animating = finish_running
        || npcs
            .iter_mut()
            .any(|(_, npc, _, _, _, _)| npc.animation.is_some() || npc.hiding);
    if staging_same && !animating {
        return;
    }
    let cut_all = skip_on || reduce_motion;
    let delta_ms = time.map_or(0.0, |time| time.delta_secs() * 1000.0);
    let mut despawn = HashSet::new();
    advance_animations(npcs, draw, delta_ms, cut_all, finish_running, &mut despawn);

    let placements = resolved_placements(stage, &runtime.staging);
    let zs = sprite_z(&placements);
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

    let old_sprites = &applied.sprites;
    for (npc_id, new_pose) in &runtime.staging.sprites {
        let Some(placement) = placements.get(npc_id).copied() else {
            continue;
        };
        let z = zs.get(npc_id).copied().unwrap_or_else(|| placement.z());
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
                    let current = pose_of(npc.placement, npc.z, npc.animation.as_ref());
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
                npc.z = z;
                match stage.tracks.move_track {
                    Some(track) if !cut_all && track.duration_ms > 0 => {
                        npc.animation = Some(SpriteAnimation::Move {
                            from,
                            to: placement,
                            track,
                            elapsed_ms: 0.0,
                        });
                        apply_sprite_pose(
                            placement,
                            z,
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
                        apply_sprite_pose(
                            placement,
                            z,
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
                npc.z = z;
                apply_sprite_pose(
                    npc.placement,
                    z,
                    npc.animation.as_ref(),
                    sprite.as_deref_mut(),
                    quad.as_deref_mut(),
                    &mut transform,
                    material,
                    draw,
                );
            } else if npc.z != z {
                npc.z = z;
                transform.translation.z = z;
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
                z,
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
        let z = npc.z;
        match stage.tracks.hide.as_ref() {
            Some(track) if !cut_all && track.duration_ms > 0 => {
                npc.hiding = true;
                npc.animation = Some(SpriteAnimation::Keyframed {
                    track: track.clone(),
                    elapsed_ms: 0.0,
                    remove_at_end: true,
                });
                apply_sprite_pose(
                    npc.placement,
                    z,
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

    if applied.sprites != runtime.staging.sprites {
        applied.sprites = runtime.staging.sprites.clone();
    }
    if applied.sprite_positions != runtime.staging.sprite_positions {
        applied.sprite_positions = runtime.staging.sprite_positions.clone();
    }
    if applied.preview.is_some() {
        applied.preview = None;
    }
    if applied.force {
        applied.force = false;
    }
    if !applied.initialized {
        applied.initialized = true;
    }
    for entity in despawn {
        commands.entity(entity).despawn();
    }
}
