//! `fx` playback: the one-shot stage and sprite effects a script's `fx` cue
//! runs (stage plugin spec §8, §10).
//!
//! The core enqueues each staged `StageCommand::Fx` into [`StageFxCues`] as the
//! script executes; this module resolves the name against the loaded stage
//! plugin and plays the one-shot track on the stage's own entities only. Under
//! the reference stage, or a failed plugin, the stage defines no effects and
//! every cue is a no-op. Nothing here gates input or delays auto: a key press
//! finishes every running effect at once, text skip and Reduce motion cut them
//! to their end, and a load, New Game, restart or the title drops them without
//! replaying.

use std::collections::BTreeMap;

use bevy::prelude::*;
use unmei_engine::motion::{eased, Keyframe};
use unmei_engine::runner::StageCommand;
use unmei_engine::stage::{
    color_layer_alpha, Color as StageColor, EffectKind, Stage, Track, Treatment, STAGE_HEIGHT,
    STAGE_WIDTH,
};

use crate::core::{SkipState, StageLook};
use crate::menu::MenuState;
use crate::presentation::stage::StageMaterial;
use crate::settings::SettingsState;

use super::staging::StageDraw;
use super::state::{AppliedVisuals, BackgroundSprite, NpcSprite};
use super::sync::StageAssets;

/// The z the full-stage colour layer draws at: above every sprite layer and
/// below the player's UI, which the layer never touches.
const FX_LAYER_Z: f32 = 100.0;

/// The marker on the spawned full-stage colour layer entity.
#[derive(Component)]
pub(crate) struct StageFxLayer;

#[derive(Clone, Debug, PartialEq, Eq)]
struct FxCue {
    name: String,
    target: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum FxTarget {
    Stage,
    Sprite(String),
}

#[derive(Clone, Debug)]
struct RunningFx {
    track: Track,
    color: Option<StageColor>,
    elapsed_ms: f32,
}

#[derive(Clone, Copy, Debug)]
struct EntityBase {
    base: Transform,
    written: Transform,
    base_alpha: Option<f32>,
    written_alpha: Option<f32>,
}

#[derive(Clone, Debug)]
struct LayerQuad {
    entity: Entity,
    material: Handle<StageMaterial>,
}

/// The staged `fx` cues waiting for the play surface, the effects currently
/// running and the base poses they animate from.
#[derive(Resource, Default)]
pub(crate) struct StageFxCues {
    pending: Vec<FxCue>,
    running: BTreeMap<FxTarget, RunningFx>,
    bases: BTreeMap<Entity, EntityBase>,
    layer: Option<LayerQuad>,
    finish_running: bool,
    seen_replay: u64,
    active: bool,
}

impl StageFxCues {
    /// Queue the `fx` cues among one run's staged commands, in script order.
    pub(crate) fn enqueue(&mut self, staged: &[StageCommand]) {
        for command in staged {
            if let StageCommand::Fx { name, args } = command {
                self.pending.push(FxCue {
                    name: name.clone(),
                    target: args.first().cloned(),
                });
            }
        }
    }

    /// Finish every running effect at once, the key press's request.
    pub(crate) fn finish_running(&mut self) {
        self.finish_running = true;
    }

    #[cfg(test)]
    pub(crate) fn running_count(&self) -> usize {
        self.running.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Delta {
    x: f32,
    y: f32,
    scale: f32,
    rotation_deg: f32,
    opacity: f32,
}

impl Delta {
    const NEUTRAL: Delta = Delta {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        rotation_deg: 0.0,
        opacity: 1.0,
    };

    fn of(frame: Keyframe) -> Delta {
        Delta {
            x: frame.x,
            y: frame.y,
            scale: frame.scale,
            rotation_deg: frame.rotation_deg,
            opacity: frame.opacity,
        }
    }

    fn then(self, inner: Delta) -> Delta {
        Delta {
            x: self.x + inner.x,
            y: self.y + inner.y,
            scale: self.scale * inner.scale,
            rotation_deg: self.rotation_deg + inner.rotation_deg,
            opacity: self.opacity * inner.opacity,
        }
    }

    fn is_neutral(self) -> bool {
        self == Delta::NEUTRAL
    }
}

fn keyframe_at(track: &Track, elapsed_ms: f32) -> Keyframe {
    let frames = &track.keyframes;
    match frames.as_slice() {
        [] => Keyframe::REST,
        [only] => *only,
        _ => {
            let count = frames.len();
            let progress = if track.duration_ms == 0 {
                1.0
            } else {
                (elapsed_ms / track.duration_ms as f32).clamp(0.0, 1.0)
            };
            let scaled = progress * (count - 1) as f32;
            let index = (scaled.floor() as usize).min(count - 2);
            let along = eased(scaled - index as f32, track.easing);
            frames[index].lerp(frames[index + 1], along)
        }
    }
}

fn layer_transform(frame: Keyframe) -> Transform {
    Transform::from_xyz(frame.x, frame.y, FX_LAYER_Z)
        .with_scale(Vec3::new(
            STAGE_WIDTH * frame.scale,
            STAGE_HEIGHT * frame.scale,
            1.0,
        ))
        .with_rotation(Quat::from_rotation_z(frame.rotation_deg.to_radians()))
}

fn clear_layer(commands: &mut Commands, cues: &mut StageFxCues, draw: &mut Option<StageDraw>) {
    if let Some(layer) = cues.layer.take() {
        if let Some(draw) = draw.as_mut() {
            draw.materials.remove(layer.material.id());
        }
        commands.entity(layer.entity).despawn();
    }
}

fn clear(commands: &mut Commands, cues: &mut StageFxCues, draw: &mut Option<StageDraw>) {
    cues.pending.clear();
    cues.running.clear();
    cues.bases.clear();
    cues.finish_running = false;
    cues.active = false;
    clear_layer(commands, cues, draw);
}

fn spawn_layer(
    commands: &mut Commands,
    draw: &mut StageDraw,
    color: StageColor,
    alpha: f32,
    frame: Keyframe,
) -> (Entity, Handle<StageMaterial>) {
    let texture = draw.cache.white(draw.images);
    let mut material = StageMaterial::new(texture, Treatment::NEUTRAL);
    material.tint = Color::srgba(color.r, color.g, color.b, alpha);
    let material = draw.materials.add(material);
    let quad_mesh = draw.cache.quad(draw.meshes);
    let entity = commands
        .spawn((
            StageFxLayer,
            Mesh2d(quad_mesh),
            MeshMaterial2d(material.clone()),
            layer_transform(frame),
        ))
        .id();
    (entity, material)
}

#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "the fx sync reads the cue state, the stage description, the cut conditions, the draw assets and the stage entities it animates"
)]
pub(crate) fn sync_stage_fx(
    mut commands: Commands,
    menu: Option<Res<MenuState>>,
    stage: Option<Res<StageLook>>,
    time: Option<Res<Time>>,
    skip: Option<Res<SkipState>>,
    settings: Option<Res<SettingsState>>,
    applied: Option<Res<AppliedVisuals>>,
    mut cues: ResMut<StageFxCues>,
    mut assets: StageAssets,
    mut quads: ParamSet<(
        Query<
            (
                Entity,
                Option<&NpcSprite>,
                &mut Transform,
                Option<&MeshMaterial2d<StageMaterial>>,
            ),
            Or<(With<BackgroundSprite>, With<NpcSprite>)>,
        >,
        Query<(Entity, &mut Transform), With<StageFxLayer>>,
    )>,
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

    let replay = applied
        .as_deref()
        .map_or(cues.seen_replay, |applied| applied.replay_serial);
    if replay != cues.seen_replay {
        cues.seen_replay = replay;
        clear(&mut commands, &mut cues, &mut draw);
        return;
    }
    if menu.as_deref().is_some_and(MenuState::title_surface_up) {
        clear(&mut commands, &mut cues, &mut draw);
        return;
    }

    let cut_all = skip.as_deref().is_some_and(SkipState::is_on)
        || settings
            .as_deref()
            .is_some_and(SettingsState::reduce_motion);
    let finish = std::mem::take(&mut cues.finish_running);
    let delta_ms = time
        .as_deref()
        .map_or(0.0, |time| time.delta_secs() * 1000.0);
    let mut ended = Vec::new();
    for (target, running) in cues.running.iter_mut() {
        if finish || cut_all {
            ended.push(target.clone());
            continue;
        }
        running.elapsed_ms += delta_ms;
        if running.elapsed_ms >= running.track.duration_ms as f32 {
            ended.push(target.clone());
        }
    }
    for target in ended {
        cues.running.remove(&target);
    }

    let pending = std::mem::take(&mut cues.pending);
    if !pending.is_empty() {
        let reference;
        let stage = match stage.as_deref() {
            Some(look) => &look.0,
            None => {
                reference = Stage::reference();
                &reference
            }
        };
        for cue in pending {
            let Some(effect) = stage.effects.get(&cue.name) else {
                continue;
            };
            let target = match &effect.kind {
                EffectKind::Stage => FxTarget::Stage,
                EffectKind::Sprite => {
                    let Some(npc_id) = cue.target.clone() else {
                        continue;
                    };
                    let present = quads
                        .p0()
                        .iter_mut()
                        .any(|(_, npc, ..)| npc.is_some_and(|npc| npc.npc_id == npc_id));
                    if !present {
                        continue;
                    }
                    FxTarget::Sprite(npc_id)
                }
                EffectKind::AmbientOn { .. }
                | EffectKind::AmbientOff { .. }
                | EffectKind::LookOn { .. }
                | EffectKind::LookOff => continue,
            };
            let Some(track) = effect.track.clone() else {
                continue;
            };
            if cut_all {
                continue;
            }
            cues.running.insert(
                target,
                RunningFx {
                    track,
                    color: effect.color,
                    elapsed_ms: 0.0,
                },
            );
        }
    }

    if cues.running.is_empty() && !cues.active {
        return;
    }

    let stage_delta = cues
        .running
        .get(&FxTarget::Stage)
        .filter(|running| running.color.is_none())
        .map(|running| Delta::of(keyframe_at(&running.track, running.elapsed_ms)))
        .unwrap_or(Delta::NEUTRAL);
    let layer_pose = cues.running.get(&FxTarget::Stage).and_then(|running| {
        let color = running.color?;
        let frame = keyframe_at(&running.track, running.elapsed_ms);
        Some((color, color_layer_alpha(color, frame), frame))
    });

    let mut next_bases: BTreeMap<Entity, EntityBase> = BTreeMap::new();
    {
        let mut entities = quads.p0();
        for (entity, npc, mut transform, material) in entities.iter_mut() {
            let sprite_delta = npc
                .and_then(|npc| cues.running.get(&FxTarget::Sprite(npc.npc_id.clone())))
                .map(|running| Delta::of(keyframe_at(&running.track, running.elapsed_ms)))
                .unwrap_or(Delta::NEUTRAL);
            let delta = stage_delta.then(sprite_delta);
            let current = *transform;
            let documented = cues
                .bases
                .get(&entity)
                .copied()
                .filter(|entry| entry.written == current);
            let base = documented.map_or(current, |entry| entry.base);
            if delta.is_neutral() {
                if current != base {
                    *transform = base;
                }
            } else {
                *transform = Transform {
                    translation: base.translation + Vec3::new(delta.x, delta.y, 0.0),
                    rotation: base.rotation
                        * Quat::from_rotation_z(delta.rotation_deg.to_radians()),
                    scale: base.scale * Vec3::splat(delta.scale),
                };
            }
            let written = *transform;
            let mut base_alpha = None;
            let mut written_alpha = None;
            if let (Some(draw), Some(material)) = (draw.as_mut(), material) {
                if let Some(mut asset) = draw.materials.get_mut(&material.0) {
                    let current_alpha = asset.tint.alpha();
                    let base = documented
                        .filter(|entry| entry.written_alpha == Some(current_alpha))
                        .and_then(|entry| entry.base_alpha)
                        .unwrap_or(current_alpha);
                    let next_alpha = base * delta.opacity;
                    if next_alpha != current_alpha {
                        asset.tint = asset.tint.with_alpha(next_alpha);
                    }
                    base_alpha = Some(base);
                    written_alpha = Some(next_alpha);
                }
            }
            next_bases.insert(
                entity,
                EntityBase {
                    base,
                    written,
                    base_alpha,
                    written_alpha,
                },
            );
        }
    }

    match (layer_pose, draw.as_mut()) {
        (Some((color, alpha, frame)), Some(draw)) => {
            let (entity, material) = match cues.layer.clone() {
                Some(layer) => (layer.entity, layer.material),
                None => {
                    let (entity, material) = spawn_layer(&mut commands, draw, color, alpha, frame);
                    cues.layer = Some(LayerQuad {
                        entity,
                        material: material.clone(),
                    });
                    (entity, material)
                }
            };
            if let Some(mut asset) = draw.materials.get_mut(&material) {
                let tint = Color::srgba(color.r, color.g, color.b, alpha);
                if asset.tint != tint {
                    asset.tint = tint;
                }
            }
            if let Ok((_, mut transform)) = quads.p1().get_mut(entity) {
                let next = layer_transform(frame);
                if *transform != next {
                    *transform = next;
                }
            }
        }
        _ => clear_layer(&mut commands, &mut cues, &mut draw),
    }
    let current_layer = cues.layer.as_ref().map(|layer| layer.entity);
    let orphans: Vec<Entity> = quads
        .p1()
        .iter()
        .map(|(entity, _)| entity)
        .filter(|entity| Some(*entity) != current_layer)
        .collect();
    for entity in orphans {
        commands.entity(entity).despawn();
    }

    cues.bases = next_bases;
    cues.active = !cues.running.is_empty();
    if !cues.active {
        cues.bases.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deltas_compose_additively_and_scale_multiplicatively() {
        let outer = Delta {
            x: 4.0,
            y: -2.0,
            scale: 1.5,
            rotation_deg: 10.0,
            opacity: 0.5,
        };
        let inner = Delta {
            x: 1.0,
            y: 1.0,
            scale: 2.0,
            rotation_deg: 5.0,
            opacity: 0.5,
        };
        assert_eq!(
            outer.then(inner),
            Delta {
                x: 5.0,
                y: -1.0,
                scale: 3.0,
                rotation_deg: 15.0,
                opacity: 0.25,
            }
        );
        assert!(Delta::NEUTRAL.then(Delta::NEUTRAL).is_neutral());
    }

    #[test]
    fn a_keyframe_midway_between_two_frames_interpolates() {
        let track = Track {
            duration_ms: 400,
            easing: unmei_engine::motion::Easing::Linear,
            keyframes: vec![
                Keyframe {
                    x: 40.0,
                    ..Keyframe::REST
                },
                Keyframe::REST,
            ],
        };
        let mid = keyframe_at(&track, 200.0);
        assert!((mid.x - 20.0).abs() < 1e-4);
        assert_eq!(keyframe_at(&track, 400.0), Keyframe::REST);
    }
}
