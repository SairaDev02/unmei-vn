//! The play surface's staging draw helpers: the shared stage assets, the
//! background and sprite quads and their removal, kept apart from the sync
//! system so each file stays within the source-size budget.

use bevy::prelude::*;
use unmei_engine::motion::sample;
use unmei_engine::stage::{BackgroundFrame, BackgroundStyle, Stage, Treatment};

use super::backgrounds::BackgroundFade;
use super::state::{BackgroundSprite, NpcSprite};
use crate::presentation::stage::{BackgroundVignette, StageImages, StageMaterial, StageQuad};

/// The z the vignette overlay draws at: above the background's z = 0 and below
/// every sprite layer's z = 1.
const VIGNETTE_Z: f32 = 0.5;

/// The stage's shared assets, present in the player and absent in the
/// renderer-free test apps that drive the staging sync alone.
pub(super) struct StageDraw<'a> {
    pub(super) meshes: &'a mut Assets<Mesh>,
    pub(super) materials: &'a mut Assets<StageMaterial>,
    pub(super) images: &'a mut Assets<Image>,
    pub(super) cache: &'a mut StageImages,
}

pub(super) fn remove_material(
    draw: &mut Option<StageDraw>,
    material: Option<&MeshMaterial2d<StageMaterial>>,
) {
    if let (Some(draw), Some(material)) = (draw.as_mut(), material) {
        draw.materials.remove(material.0.id());
    }
}

pub(super) fn spawn_background(
    commands: &mut Commands,
    draw: &mut StageDraw,
    frame: BackgroundFrame,
    style: &BackgroundStyle,
    texture: Handle<Image>,
    fade: Option<BackgroundFade>,
) -> Entity {
    let keyframe = fade
        .as_ref()
        .map_or(unmei_engine::motion::Keyframe::REST, |fade| {
            sample(
                &fade.track.keyframes,
                fade.track.duration_ms,
                fade.track.easing,
                0.0,
            )
        });
    let base_alpha = fade
        .as_ref()
        .map_or(style.treatment.tint.a, |fade| fade.base_alpha);
    let quad_mesh = draw.cache.quad(draw.meshes);
    let mut material = StageMaterial::new(texture.clone(), style.treatment);
    material.tint = material.tint.with_alpha(base_alpha * keyframe.opacity);
    let mut quad = StageQuad::background(
        texture.clone(),
        style.fit,
        Vec2::new(frame.width, frame.height),
    );
    let mut transform = Transform::from_xyz(frame.x + keyframe.x, frame.y + keyframe.y, frame.z())
        .with_rotation(Quat::from_rotation_z(keyframe.rotation_deg.to_radians()));
    let size = draw.images.get(&texture).map(|image| image.size_f32());
    quad.apply(size, &mut transform, Some(&mut material));
    transform.scale *= keyframe.scale;
    let material = draw.materials.add(material);
    let mut spawn = commands.spawn((
        BackgroundSprite,
        Mesh2d(quad_mesh.clone()),
        MeshMaterial2d(material),
        transform,
        quad,
    ));
    if let Some(fade) = fade {
        spawn.insert(fade);
    }
    let background = spawn.id();
    if style.treatment.vignette > 0.0 {
        let vignette_texture = draw.cache.vignette(draw.images);
        let strength = style.treatment.vignette;
        let material = draw.materials.add(StageMaterial::vignette(
            vignette_texture,
            strength * keyframe.opacity,
        ));
        commands.entity(background).with_children(|parent| {
            parent.spawn((
                BackgroundVignette { strength },
                Mesh2d(quad_mesh),
                MeshMaterial2d(material),
                Transform::from_xyz(0.0, 0.0, VIGNETTE_Z),
            ));
        });
    }
    background
}

/// Write the speaker-focus treatment and the active look into every drawn
/// sprite's material in place, so a changed speaking line or look never
/// rebuilds a sprite entity or asset (stage plugin spec §6).
pub(super) fn apply_sprite_focus(
    materials: &mut Assets<StageMaterial>,
    sprites: &Query<(&NpcSprite, &MeshMaterial2d<StageMaterial>)>,
    stage: &Stage,
    speaking: Option<&str>,
    look: Treatment,
) {
    for (sprite, material) in sprites {
        let Some(mut drawn) = materials.get_mut(&material.0) else {
            continue;
        };
        let treatment = stage
            .sprite_treatment(&sprite.npc_id, speaking)
            .combine(look);
        drawn.tint = Color::srgba(
            treatment.tint.r,
            treatment.tint.g,
            treatment.tint.b,
            treatment.tint.a,
        );
        drawn.brightness = treatment.brightness;
        drawn.saturation = treatment.saturation;
    }
}
