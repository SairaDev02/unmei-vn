use super::*;

use bevy::ecs::system::RunSystemOnce;
use unmei_engine::stage::{Stage, StageOutcome};

/// A headless play app whose staging sync draws from `stage`: the play
/// surface's own draw systems over the demo pack's runner and assets.
fn staging_app(stage: crate::core::StageLook, staging: StagingState) -> App {
    let loaded = load_pack(&demo_pack_root()).expect("the demo pack loads");
    let root = demo_pack_root();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin {
            file_path: root.join("assets").to_string_lossy().into_owned(),
            ..default()
        })
        .init_asset::<bevy::image::Image>()
        .init_asset::<bevy_kira_audio::AudioSource>()
        .insert_resource(Runtime {
            runner: ScriptRunner::new(loaded.pack),
            staging,
            pack_root: root.clone(),
            asset_root: root.join("assets"),
        })
        .init_resource::<MenuState>()
        .init_resource::<AppliedVisuals>()
        .init_resource::<AssetWatch>()
        .insert_resource(stage);
    app
}

/// Three staged sprites in NPC-id order, with the demo pack's opening
/// background.
fn three_sprites() -> StagingState {
    StagingState {
        background: Some("school_gate".into()),
        sprites: [
            ("ace".to_string(), "neutral".to_string()),
            ("mira".to_string(), "neutral".to_string()),
            ("zed".to_string(), "neutral".to_string()),
        ]
        .into(),
        bgm: None,
    }
}

/// Rule 1: with no `stage/` folder, the pack loads with no new finding, the
/// stage in force is the reference stage, and the play surface draws the
/// background stretched across the 1280×720 stage and the sprites 240 px apart
/// in NPC-id order at y = −120 on z = 1, exactly as before the plugin existed.
#[test]
fn a_pack_with_no_stage_folder_draws_todays_layout() {
    let loaded = load_pack(&demo_pack_root()).expect("the demo pack loads");
    assert_eq!(
        loaded.stage,
        StageOutcome::Absent,
        "the demo pack ships no stage/ folder"
    );
    assert_eq!(loaded.stage.findings(), []);
    assert!(
        loaded.warnings.is_empty(),
        "a missing stage folder adds no finding"
    );

    let stage = crate::core::StageLook::choose(&loaded.stage);
    assert_eq!(stage.0, Stage::reference());
    let mut app = staging_app(stage, three_sprites());
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");

    let background = {
        let world = app.world_mut();
        let mut query = world
            .query_filtered::<(&Transform, &Sprite), With<crate::presentation::play::BackgroundSprite>>();
        let mut found = query.iter(world);
        let first = found.next().expect("the background is drawn");
        assert!(found.next().is_none(), "one background entity");
        (first.0.translation, first.1.custom_size)
    };
    assert_eq!(background.0, Vec3::new(0.0, 0.0, 0.0));
    assert_eq!(background.1, Some(Vec2::new(1280.0, 720.0)));

    let sprites = {
        let world = app.world_mut();
        let mut query =
            world.query_filtered::<&Transform, With<crate::presentation::play::NpcSprite>>();
        let mut drawn: Vec<(f32, f32, f32, Vec3)> = query
            .iter(world)
            .map(|transform| {
                (
                    transform.translation.x,
                    transform.translation.y,
                    transform.translation.z,
                    transform.scale,
                )
            })
            .collect();
        drawn.sort_by(|left, right| left.0.total_cmp(&right.0));
        drawn
    };
    assert_eq!(
        sprites,
        [
            (-240.0, -120.0, 1.0, Vec3::ONE),
            (0.0, -120.0, 1.0, Vec3::ONE),
            (240.0, -120.0, 1.0, Vec3::ONE),
        ],
        "three unplaced sprites stand 240 px apart at y = -120 on z = 1"
    );
}

/// Rule 21 (plugin family F3): a broken stage plugin fails alone. The stage in
/// force is the reference stage while the pack's own UI plugin still loads and
/// draws.
#[test]
fn a_broken_stage_plugin_falls_back_to_the_reference_stage_while_the_ui_plugin_loads() {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("reference-plugin");
    copy_dir(&reference, &root.join("ui"));
    std::fs::create_dir_all(root.join("stage")).unwrap();
    std::fs::write(
        root.join("stage/stage.ron"),
        "(\n    format_version: 1,\n    positions: {\n        \"far_left\": (x: -480.0, y: -120.0, scale: 1.0, layer: 0),\n    },\n    auto: (spacing: 240.0, y: -120.0, scale: 1.0, layer: 0),\n)",
    )
    .unwrap();

    let loaded = load_pack(&root).expect("the pack still loads");
    assert!(
        matches!(loaded.plugin, unmei_engine::ui::PluginOutcome::Loaded(_)),
        "the pack's UI plugin still loads beside the broken stage plugin: {:?}",
        loaded.plugin
    );
    assert!(
        matches!(loaded.stage, StageOutcome::Failed(_)),
        "the broken stage plugin fails: {:?}",
        loaded.stage
    );
    assert!(
        !loaded.stage.findings().is_empty(),
        "the reason the stage plugin failed is reported"
    );
    assert_eq!(loaded.stage.stage(), None, "a failed plugin is not used");

    let app = boot_app(root, None);
    assert_eq!(
        app.world().resource::<crate::core::StageLook>().0,
        Stage::reference(),
        "the reference stage draws"
    );
    assert!(
        app.world()
            .resource::<crate::presentation::render::UiLook>()
            .owned("play"),
        "the pack's own UI plugin draws the play surface"
    );
}

/// Rule 10: the stage shader with neutral values draws pixel-identical to a
/// plain sprite, rendered on the software rasterizer.
#[test]
fn the_stage_shader_with_neutral_values_draws_pixel_identical_to_a_plain_sprite() {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::ImageSampler;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    use unmei_engine::stage::Treatment;

    if !crate::keiko::render::available() {
        eprintln!("skipped: no wgpu fallback adapter");
        return;
    }
    let dir = tempfile::tempdir().expect("a temp dir");
    let mut app = crate::composition::stage_render_app(dir.path());

    let width = 16u32;
    let height = 16u32;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let r = (x * 16) as u8;
            let g = (y * 16) as u8;
            let b = 200u8;
            let a = if x + y > 20 { 200 } else { 255 };
            pixels.extend_from_slice(&[r, g, b, a]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::Default;
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);

    app.world_mut().spawn((Camera2d, Msaa::Off));
    let sprite = app
        .world_mut()
        .spawn((
            Sprite {
                image: image.clone(),
                custom_size: Some(Vec2::new(64.0, 64.0)),
                ..default()
            },
            Transform::default(),
        ))
        .id();
    let frames = dir.path().join("frames");
    let mut rendered = crate::keiko::render::Rendered::new(
        &mut app,
        frames.clone(),
        crate::keiko::render::Naming::Exact,
    );
    let mut run = |app: &mut App| {
        app.update();
        app.update();
    };
    rendered
        .capture(&mut app, &mut run, Some("plain-sprite"))
        .expect("the plain sprite frame captures");

    app.world_mut().despawn(sprite);
    let mesh = app
        .world_mut()
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(64.0, 64.0));
    let material = app
        .world_mut()
        .resource_mut::<Assets<crate::presentation::stage::StageMaterial>>()
        .add(crate::presentation::stage::StageMaterial::new(
            image,
            Treatment::NEUTRAL,
        ));
    app.world_mut()
        .spawn((Mesh2d(mesh), MeshMaterial2d(material), Transform::default()));
    rendered
        .capture(&mut app, &mut run, Some("stage-shader"))
        .expect("the stage shader frame captures");

    let plain = image_decode(&frames.join("plain-sprite.png"));
    let shader = image_decode(&frames.join("stage-shader.png"));
    assert_eq!(plain.dimensions(), shader.dimensions());
    let differing = plain
        .pixels()
        .zip(shader.pixels())
        .filter(|(left, right)| left != right)
        .count();
    assert_eq!(
        differing, 0,
        "neutral stage material and plain sprite must be pixel-identical"
    );
}

fn image_decode(path: &std::path::Path) -> image::RgbaImage {
    image::open(path)
        .unwrap_or_else(|error| panic!("{} decodes: {error}", path.display()))
        .to_rgba8()
}
