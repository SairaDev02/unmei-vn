//! The play surface's staging draw helpers: the shared stage assets, the
//! background and sprite quads and their removal, kept apart from the sync
//! system so each file stays within the source-size budget.

use bevy::prelude::*;

use super::state::{BackgroundSprite, NpcSprite};
use crate::presentation::stage::{BackgroundVignette, StageImages, StageMaterial, StageQuad};
use unmei_engine::stage::{BackgroundFrame, BackgroundStyle, Placement, Stage, Treatment};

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

pub(super) fn despawn_backgrounds(
    commands: &mut Commands,
    draw: &mut Option<StageDraw>,
    backgrounds: &Query<(Entity, Option<&MeshMaterial2d<StageMaterial>>), With<BackgroundSprite>>,
    vignettes: &Query<&MeshMaterial2d<StageMaterial>, With<BackgroundVignette>>,
) {
    for (entity, material) in backgrounds {
        remove_material(draw, material);
        commands.entity(entity).despawn();
    }
    for material in vignettes {
        remove_material(draw, Some(material));
    }
}

pub(super) fn despawn_sprites(
    commands: &mut Commands,
    draw: &mut Option<StageDraw>,
    npcs: &Query<(Entity, Option<&MeshMaterial2d<StageMaterial>>), With<NpcSprite>>,
) {
    for (entity, material) in npcs {
        remove_material(draw, material);
        commands.entity(entity).despawn();
    }
}

pub(super) fn spawn_background(
    commands: &mut Commands,
    draw: &mut StageDraw,
    frame: BackgroundFrame,
    style: &BackgroundStyle,
    texture: Handle<Image>,
) {
    let quad_mesh = draw.cache.quad(draw.meshes);
    let mut material = StageMaterial::new(texture.clone(), style.treatment);
    let mut quad = StageQuad::background(
        texture.clone(),
        style.fit,
        Vec2::new(frame.width, frame.height),
    );
    let mut transform = Transform::from_xyz(frame.x, frame.y, frame.z());
    let size = draw.images.get(&texture).map(|image| image.size_f32());
    quad.apply(size, &mut transform, Some(&mut material));
    let material = draw.materials.add(material);
    let background = commands
        .spawn((
            BackgroundSprite,
            Mesh2d(quad_mesh.clone()),
            MeshMaterial2d(material),
            transform,
            quad,
        ))
        .id();
    if style.treatment.vignette > 0.0 {
        let vignette_texture = draw.cache.vignette(draw.images);
        let material = draw.materials.add(StageMaterial::vignette(
            vignette_texture,
            style.treatment.vignette,
        ));
        commands.entity(background).with_children(|parent| {
            parent.spawn((
                BackgroundVignette,
                Mesh2d(quad_mesh),
                MeshMaterial2d(material),
                Transform::from_xyz(0.0, 0.0, VIGNETTE_Z),
            ));
        });
    }
}

pub(super) fn spawn_sprite(
    commands: &mut Commands,
    draw: &mut StageDraw,
    npc_id: &str,
    placement: Placement,
    image: Handle<Image>,
    treatment: Treatment,
) {
    let quad_mesh = draw.cache.quad(draw.meshes);
    let mut material = StageMaterial::new(image.clone(), treatment);
    let mut quad = StageQuad::sprite(image.clone(), placement.scale, placement.flip);
    let mut transform = Transform::from_xyz(placement.x, placement.y, placement.z());
    let size = draw.images.get(&image).map(|image| image.size_f32());
    quad.apply(size, &mut transform, Some(&mut material));
    let material = draw.materials.add(material);
    commands.spawn((
        NpcSprite {
            npc_id: npc_id.to_string(),
        },
        Mesh2d(quad_mesh),
        MeshMaterial2d(material),
        transform,
        quad,
    ));
}

/// Write the speaker-focus treatment into every drawn sprite's material in
/// place, so a changed speaking line never rebuilds a sprite entity or asset
/// (stage plugin spec §6).
pub(super) fn apply_sprite_focus(
    materials: &mut Assets<StageMaterial>,
    sprites: &Query<(&NpcSprite, &MeshMaterial2d<StageMaterial>)>,
    stage: &Stage,
    speaking: Option<&str>,
) {
    for (sprite, material) in sprites {
        let Some(mut drawn) = materials.get_mut(&material.0) else {
            continue;
        };
        let treatment = stage.sprite_treatment(&sprite.npc_id, speaking);
        drawn.brightness = treatment.brightness;
        drawn.saturation = treatment.saturation;
    }
}
