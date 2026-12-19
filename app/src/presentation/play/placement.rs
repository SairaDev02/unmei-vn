//! The play surface's sprite placement and pose: resolving every staged sprite
//! to its placement and z, the appear, hide and move pose of one sprite, and
//! the sprite draw and image swaps (stage plugin spec §2, §7).

use std::collections::BTreeMap;

use bevy::prelude::*;
use unmei_engine::motion::eased;
use unmei_engine::save::StagingState;
use unmei_engine::stage::{MoveTrack, Placement, Position, Stage, Track, Treatment, SPRITE_Z_BASE};

use crate::presentation::stage::{StageMaterial, StageQuad};

use super::pose::{apply_pose, QuadScale, StagePose};
use super::staging::StageDraw;
use super::state::NpcSprite;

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
    pub(super) fn duration_ms(&self) -> u32 {
        match self {
            SpriteAnimation::Keyframed { track, .. } => track.duration_ms,
            SpriteAnimation::Move { track, .. } => track.duration_ms,
        }
    }

    pub(super) fn elapsed_ms_mut(&mut self) -> &mut f32 {
        match self {
            SpriteAnimation::Keyframed { elapsed_ms, .. }
            | SpriteAnimation::Move { elapsed_ms, .. } => elapsed_ms,
        }
    }

    pub(super) fn elapsed_ms(&self) -> f32 {
        match self {
            SpriteAnimation::Keyframed { elapsed_ms, .. }
            | SpriteAnimation::Move { elapsed_ms, .. } => *elapsed_ms,
        }
    }

    pub(super) fn advance(&mut self, delta_ms: f32) {
        *self.elapsed_ms_mut() += delta_ms;
    }

    pub(super) fn snap(&mut self) {
        let duration = self.duration_ms() as f32;
        *self.elapsed_ms_mut() = duration;
    }

    pub(super) fn finished(&self) -> bool {
        self.elapsed_ms() >= self.duration_ms() as f32
    }

    pub(super) fn remove_at_end(&self) -> bool {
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

/// The pose one sprite draws with at `placement` and `z`: its placement, or
/// its placement offset by the frame of its running track.
pub(super) fn pose_of(
    placement: Placement,
    z: f32,
    animation: Option<&SpriteAnimation>,
) -> StagePose {
    match animation {
        None => StagePose {
            x: placement.x,
            y: placement.y,
            z,
            scale: placement.scale,
            rotation_deg: 0.0,
            opacity: 1.0,
            flip: placement.flip,
        },
        Some(SpriteAnimation::Keyframed {
            track, elapsed_ms, ..
        }) => {
            let frame = track.frame_at(*elapsed_ms);
            StagePose {
                x: placement.x + frame.x,
                y: placement.y + frame.y,
                z,
                scale: placement.scale * frame.scale,
                rotation_deg: frame.rotation_deg,
                opacity: frame.opacity,
                flip: placement.flip,
            }
        }
        Some(SpriteAnimation::Move {
            from,
            to,
            track,
            elapsed_ms,
        }) => {
            let pose = moved_placement(*from, *to, *track, *elapsed_ms);
            StagePose {
                x: pose.x,
                y: pose.y,
                z,
                scale: pose.scale,
                rotation_deg: 0.0,
                opacity: 1.0,
                flip: pose.flip,
            }
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "one sprite pose application touches the transform and whichever draw shape the app carries"
)]
pub(super) fn apply_sprite_pose(
    placement: Placement,
    z: f32,
    animation: Option<&SpriteAnimation>,
    sprite: Option<&mut Sprite>,
    quad: Option<&mut StageQuad>,
    transform: &mut Transform,
    material: Option<&MeshMaterial2d<StageMaterial>>,
    draw: &mut Option<StageDraw>,
) {
    apply_pose(
        pose_of(placement, z, animation),
        1.0,
        QuadScale::Sprite,
        sprite,
        quad,
        material,
        transform,
        draw,
    );
}

pub(super) fn set_sprite_image(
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

/// The z of the frontmost sprite drawn over `sprites`, the sprite transforms on
/// stage, or [`SPRITE_Z_BASE`] when no sprite is on stage: the ambient overlays
/// and the full-stage colour layer draw above it.
pub(super) fn top_sprite_z(sprites: impl Iterator<Item = f32>) -> f32 {
    sprites.fold(SPRITE_Z_BASE, f32::max)
}

#[allow(
    clippy::too_many_arguments,
    reason = "the spawn carries the command, draw assets, identity, placement, z, image, animation and focus treatment in one place"
)]
pub(super) fn spawn_sprite(
    commands: &mut Commands,
    draw: &mut Option<StageDraw>,
    npc_id: &str,
    pose: &str,
    placement: Placement,
    z: f32,
    image: Handle<Image>,
    animation: Option<SpriteAnimation>,
    treatment: Treatment,
) {
    let npc = NpcSprite {
        npc_id: npc_id.to_string(),
        pose: pose.to_string(),
        placement,
        z,
        animation,
        hiding: false,
    };
    let drawn = pose_of(placement, z, npc.animation.as_ref());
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
