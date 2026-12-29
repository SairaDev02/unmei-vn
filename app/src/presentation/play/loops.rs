//! Ambient overlays and idle loops on the play surface (stage plugin spec §6,
//! §9, §10).
//!
//! An ambient loop draws its `stage/` PNG stretched across the 1280×720 stage
//! above every sprite and below the player's text box, and runs while a
//! background that lists it shows or after an `ambient_on` effect until an
//! `ambient_off`. An NPC's `idle` loop poses that NPC's sprite quad while the
//! sprite is on stage. Both run on real time, so they keep running under the
//! presentation pause and under text skip; with Reduce motion on they are held
//! at their first keyframe. The look active on the stage applies to both.

use std::collections::BTreeSet;

use bevy::prelude::*;
use unmei_engine::motion::{eased, Keyframe};
use unmei_engine::stage::{ambient_z, Loop, Stage};

use crate::core::StageLook;
use crate::menu::MenuState;
use crate::settings::SettingsState;
use crate::Runtime;

use super::placement::top_sprite_z;
use super::staging::StageDraw;
use super::state::{ambient_transform, look_tint, wanted_ambients, AppliedVisuals, NpcSprite};
use super::sync::StageAssets;
use crate::presentation::stage::StageMaterial;

/// The keyframe a loop holds at `elapsed_ms`: the keyframes are evenly spaced
/// and the last closes the ring back to the first, as a UI loop's do.
fn loop_frame(motion: &Loop, elapsed_ms: f32) -> Keyframe {
    let frames = &motion.keyframes;
    match frames.as_slice() {
        [] => Keyframe::REST,
        [only] => *only,
        _ => {
            let period = motion.period_ms.max(1) as f32;
            let progress = (elapsed_ms % period) / period;
            let count = frames.len();
            let scaled = progress * count as f32;
            let index = (scaled.floor() as usize).min(count - 1);
            let along = eased(scaled - index as f32, motion.easing);
            frames[index].lerp(frames[(index + 1) % count], along)
        }
    }
}

/// One ambient loop's overlay entity: its loop, how far it has run and the
/// material whose tint alpha carries the loop's opacity.
#[derive(Component)]
pub(crate) struct AmbientOverlay {
    name: String,
    motion: Loop,
    elapsed_ms: f32,
    material: Handle<StageMaterial>,
}

#[cfg(test)]
impl AmbientOverlay {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }
}

/// Draw, age and pose the ambient overlays. A new overlay is spawned at its
/// first keyframe; an overlay whose background or toggle went away is removed
/// with its material.
#[allow(
    clippy::too_many_arguments,
    reason = "the ambient sync reads the staging runtime, the stage description, the play menu, real time, the motion setting, the shared stage assets and the overlays it poses"
)]
pub(crate) fn sync_ambient_loops(
    mut commands: Commands,
    runtime: Option<Res<Runtime>>,
    stage: Option<Res<StageLook>>,
    menu: Option<Res<MenuState>>,
    time: Option<Res<Time>>,
    settings: Option<Res<SettingsState>>,
    mut applied: ResMut<AppliedVisuals>,
    mut assets: StageAssets,
    mut overlays: Query<
        (
            Entity,
            &mut AmbientOverlay,
            &mut Transform,
            &MeshMaterial2d<StageMaterial>,
        ),
        With<AmbientOverlay>,
    >,
    sprites: Query<&Transform, (With<NpcSprite>, Without<AmbientOverlay>)>,
) {
    let Some(runtime) = runtime else {
        return;
    };
    if menu.as_deref().is_some_and(MenuState::title_surface_up) {
        if applied.ambient.ready && applied.ambient.title && overlays.is_empty() {
            return;
        }
        for (entity, _, _, material) in &mut overlays {
            if let Some(materials) = assets.materials.as_deref_mut() {
                materials.remove(material.0.id());
            }
            commands.entity(entity).despawn();
        }
        applied.ambient.ready = true;
        applied.ambient.title = true;
        applied.ambient.rest = false;
        return;
    }
    let stage_id = stage
        .as_deref()
        .map(|look| look as *const StageLook as usize);
    let reference;
    let stage = match stage.as_deref() {
        Some(look) => &look.0,
        None => {
            reference = Stage::reference();
            &reference
        }
    };
    let look_name = runtime.staging.look.as_deref();
    let look = stage.looks.active(look_name);
    let reduce_motion = settings
        .as_deref()
        .is_some_and(SettingsState::reduce_motion);
    let layer_z = ambient_z(top_sprite_z(
        sprites.iter().map(|transform| transform.translation.z),
    ));
    let needs_sync = !applied.ambient.ready
        || applied.ambient.title
        || applied.ambient.background.as_deref() != runtime.staging.background.as_deref()
        || applied.ambient.toggles != runtime.staging.ambients
        || applied.ambient.look.as_deref() != look_name
        || applied.ambient.stage != stage_id
        || applied.ambient.draw != assets.meshes.is_some();
    if !needs_sync && reduce_motion && applied.ambient.rest && applied.ambient.layer_z == layer_z {
        return;
    }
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
    let wanted = needs_sync.then(|| wanted_ambients(&runtime, stage));
    if let Some(wanted) = &wanted {
        for (entity, overlay, _, _) in &mut overlays {
            if wanted.contains(&overlay.name) {
                continue;
            }
            if let Some(draw) = draw.as_mut() {
                draw.materials.remove(overlay.material.id());
            }
            commands.entity(entity).despawn();
        }
        let mut present: BTreeSet<String> = overlays
            .iter()
            .map(|(_, overlay, _, _)| overlay.name.clone())
            .collect();
        for name in wanted {
            if present.remove(name) {
                continue;
            }
            let Some(ambient) = stage.ambients.get(name) else {
                continue;
            };
            let Some(draw) = draw.as_mut() else {
                continue;
            };
            let Some(texture) =
                draw.cache
                    .stage_file(&runtime.pack_root, &ambient.image, draw.images)
            else {
                continue;
            };
            let frame = loop_frame(&ambient.motion, 0.0);
            let mut material = StageMaterial::new(texture, look);
            material.tint = look_tint(look, frame.opacity);
            let material = draw.materials.add(material);
            let quad = draw.cache.quad(draw.meshes);
            commands.spawn((
                AmbientOverlay {
                    name: name.clone(),
                    motion: ambient.motion.clone(),
                    elapsed_ms: 0.0,
                    material: material.clone(),
                },
                Mesh2d(quad),
                MeshMaterial2d(material),
                ambient_transform(frame, layer_z),
            ));
        }
        applied.ambient.ready = true;
        applied.ambient.title = false;
        applied.ambient.background = runtime.staging.background.clone();
        applied.ambient.toggles = runtime.staging.ambients.clone();
        applied.ambient.look = runtime.staging.look.clone();
        applied.ambient.stage = stage_id;
        applied.ambient.draw = draw.is_some();
    }
    let delta_ms = time
        .as_deref()
        .map_or(0.0, |time| time.delta_secs() * 1000.0);
    for (_, mut overlay, mut transform, material) in &mut overlays {
        if wanted
            .as_ref()
            .is_some_and(|wanted| !wanted.contains(&overlay.name))
        {
            continue;
        }
        if !reduce_motion {
            overlay.elapsed_ms += delta_ms;
        }
        let elapsed = if reduce_motion {
            0.0
        } else {
            overlay.elapsed_ms
        };
        let frame = loop_frame(&overlay.motion, elapsed);
        let next = ambient_transform(frame, layer_z);
        if *transform != next {
            *transform = next;
        }
        if let Some(draw) = draw.as_mut() {
            if let Some(mut asset) = draw.materials.get_mut(&material.0) {
                let tint = look_tint(look, frame.opacity);
                if asset.tint != tint {
                    asset.tint = tint;
                }
                if asset.brightness != look.brightness {
                    asset.brightness = look.brightness;
                }
                if asset.saturation != look.saturation {
                    asset.saturation = look.saturation;
                }
            }
        }
    }
    if applied.ambient.layer_z != layer_z {
        applied.ambient.layer_z = layer_z;
    }
    if applied.ambient.rest != reduce_motion {
        applied.ambient.rest = reduce_motion;
    }
}

/// One sprite's running idle loop, the transform and alpha it poses from and
/// the ones it last wrote, so a track or `fx` writing the entity in between
/// becomes the new base rather than drifting.
#[derive(Component)]
pub(crate) struct IdlePlayback {
    motion: Loop,
    elapsed_ms: f32,
    base: Transform,
    written: Transform,
    base_alpha: Option<f32>,
    written_alpha: Option<f32>,
}

impl IdlePlayback {
    fn new(motion: &Loop, base: Transform, base_alpha: Option<f32>) -> IdlePlayback {
        IdlePlayback {
            motion: motion.clone(),
            elapsed_ms: 0.0,
            base,
            written: base,
            base_alpha,
            written_alpha: base_alpha,
        }
    }
}

fn idle_transform(base: Transform, frame: Keyframe) -> Transform {
    Transform {
        translation: base.translation + Vec3::new(frame.x, frame.y, 0.0),
        rotation: base.rotation * Quat::from_rotation_z(frame.rotation_deg.to_radians()),
        scale: base.scale * Vec3::splat(frame.scale),
    }
}

/// Age and pose every NPC's `idle` loop on its sprite quad. A sprite entering
/// the stage takes the loop at its first keyframe; a sprite with no idle loop
/// keeps its track and `fx` pose untouched. Reduce motion holds the loop at its
/// first keyframe, and text skip never cuts it.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "the idle sync reads the stage description, real time, the motion setting, the shared material store and the sprite's transform, sprite fallback, material and playback state"
)]
pub(crate) fn sync_idle_loops(
    mut commands: Commands,
    stage: Option<Res<StageLook>>,
    time: Option<Res<Time>>,
    settings: Option<Res<SettingsState>>,
    mut assets: StageAssets,
    mut sprites: Query<(
        Entity,
        &NpcSprite,
        &mut Transform,
        Option<&mut Sprite>,
        Option<&MeshMaterial2d<StageMaterial>>,
        Option<&mut IdlePlayback>,
    )>,
) {
    let Some(stage) = stage else {
        return;
    };
    if sprites.is_empty() {
        return;
    }
    let reduce_motion = settings
        .as_deref()
        .is_some_and(SettingsState::reduce_motion);
    let delta_ms = time
        .as_deref()
        .map_or(0.0, |time| time.delta_secs() * 1000.0);
    let mut materials = assets.materials.as_deref_mut();
    for (entity, npc, mut transform, mut sprite, material, playback) in &mut sprites {
        let idle = stage.0.idle(&npc.npc_id);
        match (idle, playback) {
            (None, None) => {}
            (None, Some(playback)) => {
                if *transform == playback.written {
                    *transform = playback.base;
                }
                if let (Some(materials), Some(material)) = (materials.as_deref_mut(), material) {
                    if let Some(mut asset) = materials.get_mut(&material.0) {
                        if Some(asset.tint.alpha()) == playback.written_alpha {
                            if let Some(base) = playback.base_alpha {
                                asset.tint = asset.tint.with_alpha(base);
                            }
                        }
                    }
                }
                if let Some(sprite) = sprite.as_deref_mut() {
                    if Some(sprite.color.alpha()) == playback.written_alpha {
                        if let Some(base) = playback.base_alpha {
                            sprite.color = Color::srgba(1.0, 1.0, 1.0, base);
                        }
                    }
                }
                commands.entity(entity).remove::<IdlePlayback>();
            }
            (Some(motion), None) => {
                let base = *transform;
                let base_alpha = current_alpha(material, &mut materials, sprite.as_deref());
                let mut state = IdlePlayback::new(motion, base, base_alpha);
                pose_idle(
                    &mut state,
                    base,
                    base_alpha,
                    &mut transform,
                    material,
                    &mut materials,
                    sprite.as_deref_mut(),
                );
                commands.entity(entity).insert(state);
            }
            (Some(motion), Some(mut playback)) => {
                if !reduce_motion {
                    playback.elapsed_ms += delta_ms;
                }
                let elapsed = if reduce_motion {
                    0.0
                } else {
                    playback.elapsed_ms
                };
                let frame = loop_frame(motion, elapsed);
                let current = *transform;
                let base = if current == playback.written {
                    playback.base
                } else {
                    current
                };
                let current_alpha = current_alpha(material, &mut materials, sprite.as_deref());
                let base_alpha = if current_alpha == playback.written_alpha {
                    playback.base_alpha
                } else {
                    current_alpha
                };
                let next = idle_transform(base, frame);
                let next_alpha = base_alpha.map(|base| base * frame.opacity);
                if reduce_motion
                    && current == next
                    && next == playback.written
                    && next_alpha == playback.written_alpha
                    && playback.base == base
                    && playback.base_alpha == base_alpha
                    && playback.motion == *motion
                {
                    continue;
                }
                if playback.motion != *motion {
                    playback.motion = motion.clone();
                }
                if current != next {
                    *transform = next;
                }
                write_alpha(next_alpha, material, &mut materials, sprite.as_deref_mut());
                if playback.base != base {
                    playback.base = base;
                }
                if playback.written != next {
                    playback.written = next;
                }
                if playback.base_alpha != base_alpha {
                    playback.base_alpha = base_alpha;
                }
                if playback.written_alpha != next_alpha {
                    playback.written_alpha = next_alpha;
                }
            }
        }
    }
}

fn pose_idle(
    state: &mut IdlePlayback,
    base: Transform,
    base_alpha: Option<f32>,
    transform: &mut Transform,
    material: Option<&MeshMaterial2d<StageMaterial>>,
    materials: &mut Option<&mut Assets<StageMaterial>>,
    sprite: Option<&mut Sprite>,
) {
    let frame = loop_frame(&state.motion, 0.0);
    let next = idle_transform(base, frame);
    *transform = next;
    let next_alpha = base_alpha.map(|base| base * frame.opacity);
    write_alpha(next_alpha, material, materials, sprite);
    state.base = base;
    state.written = next;
    state.base_alpha = base_alpha;
    state.written_alpha = next_alpha;
}

fn current_alpha(
    material: Option<&MeshMaterial2d<StageMaterial>>,
    materials: &mut Option<&mut Assets<StageMaterial>>,
    sprite: Option<&Sprite>,
) -> Option<f32> {
    if let (Some(materials), Some(material)) = (materials.as_deref_mut(), material) {
        if let Some(asset) = materials.get_mut(&material.0) {
            return Some(asset.tint.alpha());
        }
    }
    sprite.map(|sprite| sprite.color.alpha())
}

fn write_alpha(
    alpha: Option<f32>,
    material: Option<&MeshMaterial2d<StageMaterial>>,
    materials: &mut Option<&mut Assets<StageMaterial>>,
    sprite: Option<&mut Sprite>,
) {
    let Some(alpha) = alpha else {
        return;
    };
    if let (Some(materials), Some(material)) = (materials.as_deref_mut(), material) {
        if let Some(mut asset) = materials.get_mut(&material.0) {
            let tint = asset.tint.with_alpha(alpha);
            if asset.tint != tint {
                asset.tint = tint;
            }
        }
    }
    if let Some(sprite) = sprite {
        let color = Color::srgba(1.0, 1.0, 1.0, alpha);
        if sprite.color != color {
            sprite.color = color;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unmei_engine::motion::Easing;

    fn loop_of(period_ms: u32, keyframes: Vec<Keyframe>) -> Loop {
        Loop {
            period_ms,
            easing: Easing::Linear,
            keyframes,
        }
    }

    #[test]
    fn a_loop_rings_from_its_last_keyframe_back_to_its_first() {
        let motion = loop_of(
            1000,
            vec![
                Keyframe::REST,
                Keyframe {
                    x: 40.0,
                    ..Keyframe::REST
                },
            ],
        );
        assert_eq!(loop_frame(&motion, 0.0), Keyframe::REST);
        let quarter = loop_frame(&motion, 250.0);
        assert!((quarter.x - 20.0).abs() < 1e-4, "{quarter:?}");
        let half = loop_frame(&motion, 500.0);
        assert!(
            (half.x - 40.0).abs() < 1e-4,
            "the second keyframe: {half:?}"
        );
        let three_quarters = loop_frame(&motion, 750.0);
        assert!(
            (three_quarters.x - 20.0).abs() < 1e-4,
            "the ring closes back from the last keyframe: {three_quarters:?}"
        );
        assert_eq!(loop_frame(&motion, 1000.0), Keyframe::REST);
    }

    #[test]
    fn a_loop_with_one_keyframe_holds_it() {
        let held = Keyframe {
            scale: 1.2,
            ..Keyframe::REST
        };
        let motion = loop_of(800, vec![held]);
        for elapsed in [0.0, 200.0, 799.0, 1600.0] {
            assert_eq!(loop_frame(&motion, elapsed), held);
        }
        assert_eq!(loop_frame(&loop_of(800, Vec::new()), 0.0), Keyframe::REST);
    }
}
