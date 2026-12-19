//! The stage shader and the images the play surface draws through it (stage
//! plugin spec §5, §6): one [`StageMaterial`] draws every background, sprite and
//! overlay with a tint, brightness and saturation, and [`StageImages`] caches the
//! `stage/` images and the one vignette gradient.

use std::collections::BTreeMap;
use std::path::Path;

use bevy::asset::{embedded_asset, embedded_path, AssetPath, RenderAssetUsages};
use bevy::color::{ColorToComponents, LinearRgba};
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::math::primitives::Rectangle;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    AsBindGroup, AsBindGroupShaderType, Extent3d, ShaderType, TextureDimension, TextureFormat,
};
use bevy::render::texture::GpuImage;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};
use unmei_engine::plugin_folder::check_relative;
use unmei_engine::stage::{Fit, Treatment};

/// The width of the generated vignette, in pixels: drawn stretched to the
/// background's frame, the gradient needs no more detail.
const VIGNETTE_WIDTH: u32 = 256;
/// The height of the generated vignette.
const VIGNETTE_HEIGHT: u32 = 144;

/// The stage material's uniform data, matching [`stage.wgsl`]'s layout.
#[derive(Clone, Default, ShaderType)]
pub(crate) struct StageMaterialUniform {
    pub tint: Vec4,
    pub uv_rect: Vec4,
    pub brightness: f32,
    pub saturation: f32,
    pub _padding: Vec2,
}

/// The one shared material that draws every stage image (spec §6). Neutral
/// values draw the image exactly as a plain sprite.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, PartialEq)]
#[reflect(Default, Debug, Clone)]
#[uniform(0, StageMaterialUniform)]
pub(crate) struct StageMaterial {
    pub tint: Color,
    pub uv_rect: Vec4,
    pub brightness: f32,
    pub saturation: f32,
    #[texture(1)]
    #[sampler(2)]
    pub texture: Handle<Image>,
}

impl Default for StageMaterial {
    fn default() -> StageMaterial {
        StageMaterial {
            tint: Color::WHITE,
            uv_rect: Vec4::new(0.0, 0.0, 1.0, 1.0),
            brightness: 1.0,
            saturation: 1.0,
            texture: Handle::default(),
        }
    }
}

impl StageMaterial {
    /// A material for `texture` with `treatment`'s tint, brightness and
    /// saturation.
    pub(crate) fn new(texture: Handle<Image>, treatment: Treatment) -> StageMaterial {
        StageMaterial {
            tint: Color::srgba(
                treatment.tint.r,
                treatment.tint.g,
                treatment.tint.b,
                treatment.tint.a,
            ),
            uv_rect: Vec4::new(0.0, 0.0, 1.0, 1.0),
            brightness: treatment.brightness,
            saturation: treatment.saturation,
            texture,
        }
    }

    /// The vignette overlay's material: black with `strength`'s alpha gradient.
    pub(crate) fn vignette(texture: Handle<Image>, strength: f32) -> StageMaterial {
        StageMaterial {
            tint: Color::srgba(1.0, 1.0, 1.0, strength),
            uv_rect: Vec4::new(0.0, 0.0, 1.0, 1.0),
            brightness: 1.0,
            saturation: 1.0,
            texture,
        }
    }
}

impl AsBindGroupShaderType<StageMaterialUniform> for StageMaterial {
    fn as_bind_group_shader_type(&self, _images: &RenderAssets<GpuImage>) -> StageMaterialUniform {
        StageMaterialUniform {
            tint: LinearRgba::from(self.tint).to_f32_array().into(),
            uv_rect: self.uv_rect.to_array().into(),
            brightness: self.brightness,
            saturation: self.saturation,
            _padding: Vec2::ZERO,
        }
    }
}

impl Material2d for StageMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("stage.wgsl")).with_source("embedded"),
        )
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

/// Register the stage shader, its material type and the stage image cache. The
/// shader is embedded in the player, so no pack ships it.
pub(crate) fn register(app: &mut App) {
    embedded_asset!(app, "stage.wgsl");
    app.add_plugins(Material2dPlugin::<StageMaterial>::default())
        .init_resource::<StageImages>();
    if !app.world().contains_resource::<Assets<Mesh>>() {
        app.init_asset::<Mesh>();
    }
}

/// The stage images loaded once and shared: the unit quad mesh, the vignette
/// gradient and every `stage/` image an override names. A texture is generated
/// or decoded once and reused, never rebuilt per frame.
#[derive(Resource, Default)]
pub(crate) struct StageImages {
    quad: Option<Handle<Mesh>>,
    vignette: Option<Handle<Image>>,
    white: Option<Handle<Image>>,
    stage_files: BTreeMap<String, Option<Handle<Image>>>,
}

impl StageImages {
    /// The unit quad every stage image draws with.
    pub(crate) fn quad(&mut self, meshes: &mut Assets<Mesh>) -> Handle<Mesh> {
        if let Some(quad) = &self.quad {
            return quad.clone();
        }
        let quad = meshes.add(Rectangle::new(1.0, 1.0));
        self.quad = Some(quad.clone());
        quad
    }

    /// The one vignette gradient: black with alpha rising from the centre to
    /// the corners.
    pub(crate) fn vignette(&mut self, images: &mut Assets<Image>) -> Handle<Image> {
        if let Some(vignette) = &self.vignette {
            return vignette.clone();
        }
        let vignette = images.add(vignette_image());
        self.vignette = Some(vignette.clone());
        vignette
    }

    /// The one opaque white pixel the full-stage colour layer tints.
    pub(crate) fn white(&mut self, images: &mut Assets<Image>) -> Handle<Image> {
        if let Some(white) = &self.white {
            return white.clone();
        }
        let white = images.add(Image::new(
            Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            vec![255, 255, 255, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        ));
        self.white = Some(white.clone());
        white
    }

    /// One PNG inside the pack's `stage/` folder, decoded once. A file the
    /// stage plugin admitted is PNG, so a read or decode failure here is
    /// reported once and leaves the background undrawn.
    pub(crate) fn stage_file(
        &mut self,
        pack_root: &Path,
        path: &str,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        if let Some(cached) = self.stage_files.get(path) {
            return cached.clone();
        }
        let loaded = load_stage_file(pack_root, path).and_then(|bytes| {
            Image::from_buffer(
                &bytes,
                ImageType::Extension("png"),
                CompressedImageFormats::all(),
                true,
                ImageSampler::Default,
                RenderAssetUsages::RENDER_WORLD,
            )
            .map_err(|error| error.to_string())
        });
        let handle = match loaded {
            Ok(image) => Some(images.add(image)),
            Err(reason) => {
                warn!("the stage image `{path}` is not drawn: {reason}");
                None
            }
        };
        self.stage_files.insert(path.to_string(), handle.clone());
        handle
    }
}

/// Read one image from the pack's `stage/` folder with the stage confinement
/// and file-limit rules applied again, so the runtime path never trusts a
/// changed file more than the loader did.
fn load_stage_file(pack_root: &Path, path: &str) -> Result<Vec<u8>, String> {
    check_relative(path)?;
    let file = pack_root.join("stage").join(path);
    unmei_engine::check_pack_file(&file).map_err(|error| error.to_string())?;
    std::fs::read(&file).map_err(|error| error.to_string())
}

fn vignette_image() -> Image {
    let mut data = Vec::with_capacity((VIGNETTE_WIDTH * VIGNETTE_HEIGHT * 4) as usize);
    for y in 0..VIGNETTE_HEIGHT {
        let v = (y as f32 + 0.5) / VIGNETTE_HEIGHT as f32 * 2.0 - 1.0;
        for x in 0..VIGNETTE_WIDTH {
            let u = (x as f32 + 0.5) / VIGNETTE_WIDTH as f32 * 2.0 - 1.0;
            let radius = ((u * u + v * v) * 0.5).sqrt();
            let t = ((radius - 0.35) / 0.65).clamp(0.0, 1.0);
            let alpha = t * t * (3.0 - 2.0 * t);
            data.extend_from_slice(&[0, 0, 0, (alpha * 255.0).round() as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: VIGNETTE_WIDTH,
            height: VIGNETTE_HEIGHT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// What one stage quad draws as: its background fit or its sprite placement
/// scale, with the image whose natural size gives it geometry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum QuadKind {
    Background { fit: Fit, frame: Vec2 },
    Sprite { scale: f32, flip: bool },
}

/// One stage image entity's geometry source, so the sprite's size and the
/// background's fit are applied once the texture's size is known.
#[derive(Component)]
pub(crate) struct StageQuad {
    pub(crate) kind: QuadKind,
    pub(crate) image: Handle<Image>,
    applied: bool,
    applied_size: Option<Vec2>,
    applied_uv: Vec4,
}

impl StageQuad {
    pub(crate) fn background(image: Handle<Image>, fit: Fit, frame: Vec2) -> StageQuad {
        StageQuad {
            kind: QuadKind::Background { fit, frame },
            image,
            applied: false,
            applied_size: None,
            applied_uv: Vec4::new(0.0, 0.0, 1.0, 1.0),
        }
    }

    pub(crate) fn sprite(image: Handle<Image>, scale: f32, flip: bool) -> StageQuad {
        StageQuad {
            kind: QuadKind::Sprite { scale, flip },
            image,
            applied: false,
            applied_size: None,
            applied_uv: Vec4::new(0.0, 0.0, 1.0, 1.0),
        }
    }

    pub(crate) fn set_image(&mut self, image: Handle<Image>) {
        if self.image != image {
            self.image = image;
            self.applied = false;
        }
    }

    pub(crate) fn set_sprite_pose(&mut self, scale: f32, flip: bool) {
        let kind = QuadKind::Sprite { scale, flip };
        if self.kind != kind {
            self.kind = kind;
            self.applied = false;
        }
    }

    /// The quad size in stage pixels and its UV rectangle for an image of
    /// `image_size`, or `None` while a size-dependent fit waits for the texture.
    pub(crate) fn geometry(&self, image_size: Option<Vec2>) -> Option<(Vec2, Vec4)> {
        match self.kind {
            QuadKind::Background { fit, frame } => match fit {
                Fit::Stretch => Some((frame, Vec4::new(0.0, 0.0, 1.0, 1.0))),
                Fit::Contain => {
                    let size = image_size?;
                    let scale = (frame.x / size.x).min(frame.y / size.y);
                    Some((size * scale, Vec4::new(0.0, 0.0, 1.0, 1.0)))
                }
                Fit::Cover => {
                    let size = image_size?;
                    let scale = (frame.x / size.x).max(frame.y / size.y);
                    let drawn = size * scale;
                    let span = Vec2::new(frame.x / drawn.x, frame.y / drawn.y);
                    let offset = (Vec2::ONE - span) * 0.5;
                    Some((frame, Vec4::new(offset.x, offset.y, span.x, span.y)))
                }
            },
            QuadKind::Sprite { scale, flip } => {
                let size = image_size?;
                let uv = if flip {
                    Vec4::new(1.0, 0.0, -1.0, 1.0)
                } else {
                    Vec4::new(0.0, 0.0, 1.0, 1.0)
                };
                Some((size * scale, uv))
            }
        }
    }

    /// Apply the geometry for `image_size`, writing the transform and the
    /// material only when something changed.
    pub(crate) fn apply(
        &mut self,
        image_size: Option<Vec2>,
        transform: &mut Transform,
        material: Option<&mut StageMaterial>,
    ) {
        if self.applied && image_size == self.applied_size {
            return;
        }
        let Some((size, uv)) = self.geometry(image_size) else {
            return;
        };
        let scale = Vec3::new(size.x, size.y, 1.0);
        if transform.scale != scale {
            transform.scale = scale;
        }
        if uv != self.applied_uv {
            if let Some(material) = material {
                material.uv_rect = uv;
            }
            self.applied_uv = uv;
        }
        self.applied = true;
        self.applied_size = image_size;
    }
}

/// The one marker for the vignette overlay a background draws above itself:
/// the strength the background's `vignette` field asked for, kept so a
/// background transition can fade the overlay with its background.
#[derive(Component)]
pub(crate) struct BackgroundVignette {
    pub(crate) strength: f32,
}

/// Keep every stage quad's transform and UV rectangle in step with the natural
/// size of the texture it samples, once the image loads.
pub(crate) fn sync_stage_quads(
    images: Option<Res<Assets<Image>>>,
    mut materials: Option<ResMut<Assets<StageMaterial>>>,
    mut quads: Query<(
        &mut StageQuad,
        &mut Transform,
        &MeshMaterial2d<StageMaterial>,
    )>,
) {
    let Some(images) = images else {
        return;
    };
    for (mut quad, mut transform, material) in &mut quads {
        let size = images.get(&quad.image).map(|image| image.size_f32());
        let mut material = materials
            .as_deref_mut()
            .and_then(|materials| materials.get_mut(&material.0));
        quad.apply(size, &mut transform, material.as_deref_mut());
    }
}
