//! One stage image's applied pose: the transform, the material's tint alpha and
//! the plain-sprite fallback, shared by the sprite tracks and the background
//! transitions so the two draws cannot drift (stage plugin spec §6, §7, §8).

use bevy::prelude::*;

use crate::presentation::stage::{StageMaterial, StageQuad};

use super::staging::StageDraw;

/// Where one stage image stands, its scale and rotation, the opacity its draw
/// carries and whether its art is mirrored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct StagePose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub scale: f32,
    pub rotation_deg: f32,
    pub opacity: f32,
    pub flip: bool,
}

/// How a stage quad carries the pose's scale: a sprite's placement scale lives
/// in the quad's kind, which the image-size sync reapplies, while a
/// background's scale multiplies the fitted frame through the transform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QuadScale {
    Sprite,
    Background,
}

/// Write `pose` into the entity's transform and whichever draw shape the app
/// carries: the plain `Sprite` fallback or the shared `StageQuad` and its
/// `StageMaterial`, whose tint alpha is `base_alpha` times the pose's opacity.
#[allow(
    clippy::too_many_arguments,
    reason = "one pose application touches the transform, the quad's geometry mode and whichever draw shape the app carries"
)]
pub(super) fn apply_pose(
    pose: StagePose,
    base_alpha: f32,
    quad_scale: QuadScale,
    sprite: Option<&mut Sprite>,
    quad: Option<&mut StageQuad>,
    material: Option<&MeshMaterial2d<StageMaterial>>,
    transform: &mut Transform,
    draw: &mut Option<StageDraw>,
) {
    transform.translation = Vec3::new(pose.x, pose.y, pose.z);
    transform.rotation = Quat::from_rotation_z(pose.rotation_deg.to_radians());
    if let Some(sprite) = sprite {
        transform.scale = Vec3::splat(pose.scale);
        sprite.flip_x = pose.flip;
        sprite.color = Color::srgba(1.0, 1.0, 1.0, pose.opacity);
        return;
    }
    let (Some(quad), Some(material)) = (quad, material) else {
        return;
    };
    if quad_scale == QuadScale::Sprite {
        quad.set_sprite_pose(pose.scale, pose.flip);
    }
    let image_size = draw
        .as_ref()
        .and_then(|draw| draw.images.get(&quad.image).map(|image| image.size_f32()));
    let mut asset = draw
        .as_mut()
        .and_then(|draw| draw.materials.get_mut(&material.0));
    quad.apply(image_size, transform, asset.as_deref_mut());
    if quad_scale == QuadScale::Background {
        if let Some((size, _)) = quad.geometry(image_size) {
            transform.scale = Vec3::new(size.x * pose.scale, size.y * pose.scale, 1.0);
        }
    }
    if let Some(mut asset) = asset {
        asset.tint = asset.tint.with_alpha(base_alpha * pose.opacity);
    }
}
