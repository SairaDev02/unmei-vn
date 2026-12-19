use super::*;

use bevy::ecs::system::RunSystemOnce;
use std::collections::BTreeMap;
use unmei_engine::stage::{NpcEntry, Offset, Placement, Position, Positions, Stage, StageOutcome};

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
        sprite_positions: Default::default(),
        bgm: None,
        ambients: Default::default(),
        look: None,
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
        sprites
            .iter()
            .map(|(x, y, _, scale)| (*x, *y, *scale))
            .collect::<Vec<_>>(),
        [
            (-240.0, -120.0, Vec3::ONE),
            (0.0, -120.0, Vec3::ONE),
            (240.0, -120.0, Vec3::ONE),
        ],
        "three unplaced sprites stand 240 px apart at y = -120 at scale 1"
    );
    assert_eq!(sprites[0].2, 1.0, "layer 0 draws at z 1");
    assert!(
        sprites[0].2 < sprites[1].2 && sprites[1].2 < sprites[2].2,
        "equal layers draw in NPC-id order: {sprites:?}"
    );
}

/// The play transforms of every drawn NPC sprite, sorted by x.
fn drawn_npcs(app: &mut App) -> Vec<(f32, f32, f32, Vec3)> {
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
}

/// The drawn `flip_x` of every NPC sprite, ordered by x.
fn drawn_flips_by_x(app: &mut App) -> Vec<(f32, bool)> {
    let world = app.world_mut();
    let mut query =
        world.query_filtered::<(&Transform, &Sprite), With<crate::presentation::play::NpcSprite>>();
    let mut drawn: Vec<(f32, bool)> = query
        .iter(world)
        .map(|(transform, sprite)| (transform.translation.x, sprite.flip_x))
        .collect();
    drawn.sort_by(|left, right| left.0.total_cmp(&right.0));
    drawn
}

/// Rule 2: each of the five named positions draws a sprite at its x, y, scale
/// and layer.
#[test]
fn each_of_the_five_positions_draws_at_its_own_placement() {
    let mut sprites = BTreeMap::new();
    let mut positions = BTreeMap::new();
    for (index, position) in unmei_engine::stage::Position::ALL.into_iter().enumerate() {
        let npc = format!("npc{index}");
        sprites.insert(npc.clone(), "neutral".to_string());
        positions.insert(npc, position.name().to_string());
    }
    let staging = StagingState {
        background: None,
        sprites,
        sprite_positions: positions,
        bgm: None,
        ambients: Default::default(),
        look: None,
    };
    let mut app = staging_app(crate::core::StageLook(Stage::reference()), staging);
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
    let drawn = drawn_npcs(&mut app);
    assert_eq!(
        drawn
            .iter()
            .map(|(x, y, _, scale)| (*x, *y, *scale))
            .collect::<Vec<_>>(),
        [
            (-480.0, -120.0, Vec3::ONE),
            (-240.0, -120.0, Vec3::ONE),
            (0.0, -120.0, Vec3::ONE),
            (240.0, -120.0, Vec3::ONE),
            (480.0, -120.0, Vec3::ONE),
        ]
    );
    assert_eq!(drawn[0].2, 1.0, "layer 0 draws at z 1");
    assert!(
        drawn.windows(2).all(|pair| pair[0].2 < pair[1].2),
        "the five sprites share layer 0 and draw in NPC-id order: {drawn:?}"
    );
}

/// Rule 4: unplaced sprites use the `auto` arrangement among themselves,
/// ignoring placed sprites, and keep NPC-id order.
#[test]
fn unplaced_sprites_are_arranged_among_themselves_around_placed_ones() {
    let staging = StagingState {
        background: None,
        sprites: [
            ("ace".to_string(), "neutral".to_string()),
            ("mira".to_string(), "happy".to_string()),
            ("zed".to_string(), "neutral".to_string()),
        ]
        .into(),
        sprite_positions: [("ace".to_string(), "left".to_string())].into(),
        bgm: None,
        ambients: Default::default(),
        look: None,
    };
    let mut app = staging_app(crate::core::StageLook(Stage::reference()), staging);
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
    let drawn = drawn_npcs(&mut app);
    assert_eq!(
        drawn
            .iter()
            .map(|(x, y, _, scale)| (*x, *y, *scale))
            .collect::<Vec<_>>(),
        [
            (-240.0, -120.0, Vec3::ONE),
            (-120.0, -120.0, Vec3::ONE),
            (120.0, -120.0, Vec3::ONE),
        ],
        "ace is placed at left; mira and zed share the auto layout centred on 0"
    );
    assert!(
        drawn[0].2 < drawn[1].2 && drawn[1].2 < drawn[2].2,
        "placed and unplaced sprites on one layer still draw in NPC-id order: {drawn:?}"
    );
}

/// Rule 2: a plugin's own x, y, scale and layer reach the drawn transform,
/// and a higher layer draws in front.
#[test]
fn a_plugins_placement_numbers_draw_the_sprite() {
    let custom = Placement {
        x: 42.0,
        y: 24.0,
        scale: 0.5,
        layer: 2,
        flip: false,
    };
    let mut placements = [Placement {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        layer: 0,
        flip: false,
    }; 5];
    placements[2] = custom;
    let stage = Stage {
        positions: Positions::new(placements),
        ..Stage::reference()
    };
    let staging = StagingState {
        background: None,
        sprites: [("ace".to_string(), "neutral".to_string())].into(),
        sprite_positions: [("ace".to_string(), "center".to_string())].into(),
        bgm: None,
        ambients: Default::default(),
        look: None,
    };
    let mut app = staging_app(crate::core::StageLook(stage), staging);
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
    assert_eq!(drawn_npcs(&mut app), [(42.0, 24.0, 3.0, Vec3::splat(0.5))]);
}

/// Rule 6: a position with `flip: true` mirrors the sprite placed there, and an
/// NPC whose entry sets `flip: false` opts out.
#[test]
fn a_flipped_position_mirrors_its_sprite_and_an_npc_opts_out() {
    let mut placements = [Placement {
        x: 0.0,
        y: -120.0,
        scale: 1.0,
        layer: 0,
        flip: false,
    }; 5];
    placements[1] = Placement {
        x: -240.0,
        y: -120.0,
        scale: 1.0,
        layer: 0,
        flip: true,
    };
    placements[2] = Placement {
        x: 0.0,
        y: -120.0,
        scale: 1.0,
        layer: 0,
        flip: true,
    };
    let stage = Stage {
        positions: Positions::new(placements),
        npcs: BTreeMap::from([(
            "ace".to_string(),
            NpcEntry {
                offset: Offset::default(),
                flip: false,
                idle: None,
            },
        )]),
        ..Stage::reference()
    };
    let staging = StagingState {
        background: None,
        sprites: [
            ("ace".to_string(), "neutral".to_string()),
            ("mira".to_string(), "neutral".to_string()),
        ]
        .into(),
        sprite_positions: [
            ("ace".to_string(), "center".to_string()),
            ("mira".to_string(), "left".to_string()),
        ]
        .into(),
        bgm: None,
        ambients: Default::default(),
        look: None,
    };
    let mut app = staging_app(crate::core::StageLook(stage), staging);
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
    assert_eq!(
        drawn_flips_by_x(&mut app),
        [(-240.0, true), (0.0, false)],
        "mira mirrors at left; ace opts out at center"
    );
}

/// Spec §2: an NPC's offset is added to the drawn position at every one of the
/// five named positions.
#[test]
fn an_npcs_offset_is_added_at_every_position() {
    let mut sprites = BTreeMap::new();
    let mut positions = BTreeMap::new();
    let mut npcs = BTreeMap::new();
    for (index, position) in Position::ALL.into_iter().enumerate() {
        let npc = format!("npc{index}");
        sprites.insert(npc.clone(), "neutral".to_string());
        positions.insert(npc.clone(), position.name().to_string());
        npcs.insert(
            npc,
            NpcEntry {
                offset: Offset { x: 25.0, y: -15.0 },
                flip: true,
                idle: None,
            },
        );
    }
    let stage = Stage {
        npcs,
        ..Stage::reference()
    };
    let staging = StagingState {
        background: None,
        sprites,
        sprite_positions: positions,
        bgm: None,
        ambients: Default::default(),
        look: None,
    };
    let mut app = staging_app(crate::core::StageLook(stage), staging);
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
    let drawn = drawn_npcs(&mut app);
    assert_eq!(
        drawn
            .iter()
            .map(|(x, y, _, scale)| (*x, *y, *scale))
            .collect::<Vec<_>>(),
        [
            (-455.0, -135.0, Vec3::ONE),
            (-215.0, -135.0, Vec3::ONE),
            (25.0, -135.0, Vec3::ONE),
            (265.0, -135.0, Vec3::ONE),
            (505.0, -135.0, Vec3::ONE),
        ]
    );
    assert!(
        drawn.windows(2).all(|pair| pair[0].2 < pair[1].2),
        "the offset moves the sprite without leaving layer 0's NPC-id order: {drawn:?}"
    );
}

/// Spec §2: unplaced sprites take the `auto` arrangement unchanged and never
/// flip, whatever the positions and the NPC's entry ask for.
#[test]
fn unplaced_sprites_never_flip_and_keep_the_auto_arrangement() {
    let mut placements = [Placement {
        x: 0.0,
        y: -120.0,
        scale: 1.0,
        layer: 0,
        flip: true,
    }; 5];
    for (index, placement) in placements.iter_mut().enumerate() {
        placement.x = index as f32 * 240.0;
    }
    let stage = Stage {
        positions: Positions::new(placements),
        npcs: BTreeMap::from([(
            "ace".to_string(),
            NpcEntry {
                offset: Offset { x: 30.0, y: -40.0 },
                flip: true,
                idle: None,
            },
        )]),
        ..Stage::reference()
    };
    let staging = StagingState {
        background: None,
        sprites: [("ace".to_string(), "neutral".to_string())].into(),
        sprite_positions: BTreeMap::new(),
        bgm: None,
        ambients: Default::default(),
        look: None,
    };
    let mut app = staging_app(crate::core::StageLook(stage), staging);
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
    assert_eq!(drawn_npcs(&mut app), [(0.0, -120.0, 1.0, Vec3::ONE)]);
    assert_eq!(drawn_flips_by_x(&mut app), [(0.0, false)]);
}

/// Spec §12: the `stage-positions` preview repeats one sprite at all five
/// positions through the same placement math, including its NPC's offset and
/// mirroring opt-out.
#[test]
fn a_stage_positions_preview_applies_the_npcs_offset_and_opt_out() {
    let mut placements = [Placement {
        x: 0.0,
        y: -120.0,
        scale: 1.0,
        layer: 0,
        flip: true,
    }; 5];
    for (index, x) in [-480.0, -240.0, 0.0, 240.0, 480.0].into_iter().enumerate() {
        placements[index].x = x;
    }
    let stage = Stage {
        positions: Positions::new(placements),
        npcs: BTreeMap::from([(
            "ace".to_string(),
            NpcEntry {
                offset: Offset { x: 10.0, y: -5.0 },
                flip: false,
                idle: None,
            },
        )]),
        ..Stage::reference()
    };
    let staging = StagingState {
        background: None,
        sprites: BTreeMap::new(),
        sprite_positions: BTreeMap::new(),
        bgm: None,
        ambients: Default::default(),
        look: None,
    };
    let mut app = staging_app(crate::core::StageLook(stage), staging);
    app.insert_resource(crate::presentation::play::StagePositionsPreview {
        npc_id: "ace".to_string(),
        pose: "neutral".to_string(),
    });
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
    assert_eq!(
        drawn_npcs(&mut app),
        [
            (-470.0, -125.0, 1.0, Vec3::ONE),
            (-230.0, -125.0, 1.0, Vec3::ONE),
            (10.0, -125.0, 1.0, Vec3::ONE),
            (250.0, -125.0, 1.0, Vec3::ONE),
            (490.0, -125.0, 1.0, Vec3::ONE),
        ]
    );
    assert_eq!(
        drawn_flips_by_x(&mut app),
        [
            (-470.0, false),
            (-230.0, false),
            (10.0, false),
            (250.0, false),
            (490.0, false),
        ]
    );
}

/// Rule 8: a save naming a position the current plugin lacks loads with the
/// field dropped, the sprite unplaced, and one log line.
#[test]
fn a_load_dropping_an_unknown_saved_position_logs_one_line() {
    crate::failure::captures::install();
    let pack = temp_pack();
    let mut app = app_for_pack(pack.path().join("pack"));
    let runtime = app.world().resource::<Runtime>();
    let mut save = SaveFile::capture(&runtime.runner, &runtime.staging);
    save.staging
        .sprites
        .insert("ace".to_string(), "neutral".to_string());
    save.staging
        .sprite_positions
        .insert("ace".to_string(), "middle".to_string());
    let path = std::path::PathBuf::from("demo-pack.slot1.save.ron");
    let save = Mutex::new(Some(save));
    crate::failure::captures::take();
    let outcome = app
        .world_mut()
        .run_system_once(move |mut session: SessionInput| {
            let save = save.lock().expect("lock").take().expect("one save");
            session.transitions().restore_loaded(save, &path)
        })
        .expect("the restore system runs");
    assert_eq!(outcome, LoadOutcome::Loaded);
    let records = crate::failure::captures::take();
    let dropped: Vec<_> = records
        .iter()
        .filter(|(_, _, line)| line.contains("unknown sprite position"))
        .collect();
    assert_eq!(dropped.len(), 1, "{records:?}");
    assert!(
        dropped[0].2.contains("middle") && dropped[0].2.contains("ace"),
        "{records:?}"
    );
    let staging = &app.world().resource::<Runtime>().staging;
    assert!(staging.sprite_positions.is_empty());
    assert_eq!(
        staging.sprites.get("ace").map(String::as_str),
        Some("neutral"),
        "the sprite stays, unplaced"
    );
}

/// Rule 23: the preview's synthetic `stage-positions` sample draws one sprite
/// at each of the five positions through the play surface's own sync.
#[test]
fn a_stage_positions_preview_draws_five_placed_sprites() {
    let staging = StagingState {
        background: None,
        sprites: BTreeMap::new(),
        sprite_positions: BTreeMap::new(),
        bgm: None,
        ambients: Default::default(),
        look: None,
    };
    let mut app = staging_app(crate::core::StageLook(Stage::reference()), staging);
    app.insert_resource(crate::presentation::play::StagePositionsPreview {
        npc_id: "ace".to_string(),
        pose: "neutral".to_string(),
    });
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
    assert_eq!(
        drawn_npcs(&mut app),
        [
            (-480.0, -120.0, 1.0, Vec3::ONE),
            (-240.0, -120.0, 1.0, Vec3::ONE),
            (0.0, -120.0, 1.0, Vec3::ONE),
            (240.0, -120.0, 1.0, Vec3::ONE),
            (480.0, -120.0, 1.0, Vec3::ONE),
        ]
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

/// A headless play app whose staging sync draws through the stage shader, so
/// every sprite's `StageMaterial` carries its brightness and saturation.
fn focus_app(pack_root: std::path::PathBuf, stage: Stage, staging: StagingState) -> App {
    let loaded = load_pack(&pack_root).expect("the pack loads");
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin {
            file_path: pack_root.join("assets").to_string_lossy().into_owned(),
            ..default()
        })
        .init_asset::<bevy::image::Image>()
        .init_asset::<bevy_kira_audio::AudioSource>()
        .init_asset::<Mesh>()
        .init_asset::<crate::presentation::stage::StageMaterial>()
        .init_resource::<crate::presentation::stage::StageImages>()
        .insert_resource(Runtime {
            runner: ScriptRunner::new(loaded.pack),
            staging,
            pack_root: pack_root.clone(),
            asset_root: pack_root.join("assets"),
        })
        .init_resource::<MenuState>()
        .init_resource::<AppliedVisuals>()
        .init_resource::<AssetWatch>()
        .insert_resource(crate::core::StageLook(stage));
    app
}

/// A copy of the demo pack whose `ace` NPC is named `Ace Tanaka` and which also
/// has a `mira` NPC, so the speaker match can tell a name from an id.
fn named_pack() -> tempfile::TempDir {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    let ace = std::fs::read_to_string(root.join("npcs/ace.ron")).unwrap();
    std::fs::write(
        root.join("npcs/ace.ron"),
        ace.replace("name: \"Ace\"", "name: \"Ace Tanaka\""),
    )
    .unwrap();
    std::fs::write(
        root.join("npcs/mira.ron"),
        "(id: \"mira\", name: \"Mira\", decisions: {})\n",
    )
    .unwrap();
    pack
}

/// A stage with speaker focus: every sprite that is not speaking draws at
/// brightness 0.5 and saturation 0.25.
fn focus_stage() -> Stage {
    Stage {
        focus: Some(unmei_engine::stage::Focus {
            brightness: 0.5,
            saturation: 0.25,
        }),
        ..Stage::reference()
    }
}

fn say(speaker: &str) -> Wait {
    Wait::Say {
        speaker: speaker.to_string(),
        text: "a line".to_string(),
    }
}

/// Park the demo pack's runner on `wait` at the entry scene's first line.
fn park_on(app: &mut App, wait: Wait) {
    app.world_mut()
        .resource_mut::<Runtime>()
        .runner
        .restore_position("first_meeting".to_string(), 1, HashMap::new(), Some(wait))
        .expect("the demo pack has its entry scene");
}

fn sync_visuals(app: &mut App) {
    app.world_mut()
        .run_system_once(sync_staging_visuals)
        .expect("the staging sync runs");
}

/// Every drawn sprite's NPC id with its stage material's brightness and
/// saturation, sorted by NPC id.
fn sprite_focus(app: &mut App) -> Vec<(String, f32, f32)> {
    let world = app.world_mut();
    let mut query = world.query::<(
        &crate::presentation::play::NpcSprite,
        &MeshMaterial2d<crate::presentation::stage::StageMaterial>,
    )>();
    let handles: Vec<(String, AssetId<crate::presentation::stage::StageMaterial>)> = query
        .iter(world)
        .map(|(sprite, material)| (sprite.npc_id.clone(), material.0.id()))
        .collect();
    let materials = world.resource::<Assets<crate::presentation::stage::StageMaterial>>();
    let mut drawn: Vec<(String, f32, f32)> = handles
        .into_iter()
        .map(|(npc_id, handle)| {
            let material = materials
                .get(handle)
                .expect("the sprite's stage material exists");
            (npc_id, material.brightness, material.saturation)
        })
        .collect();
    drawn.sort_by(|left, right| left.0.cmp(&right.0));
    drawn
}

/// Each sprite's NPC id with its entity and material handle, sorted by NPC id.
fn sprite_entities(
    app: &mut App,
) -> Vec<(
    String,
    Entity,
    AssetId<crate::presentation::stage::StageMaterial>,
)> {
    let world = app.world_mut();
    let mut query = world.query::<(
        Entity,
        &crate::presentation::play::NpcSprite,
        &MeshMaterial2d<crate::presentation::stage::StageMaterial>,
    )>();
    let mut rows: Vec<_> = query
        .iter(world)
        .map(|(entity, sprite, material)| (sprite.npc_id.clone(), entity, material.0.id()))
        .collect();
    rows.sort_by(|left, right| left.0.cmp(&right.0));
    rows
}

fn neutral() -> (f32, f32) {
    (1.0, 1.0)
}

fn dimmed() -> (f32, f32) {
    (0.5, 0.25)
}

fn focus_by_npc(app: &mut App) -> Vec<(String, (f32, f32))> {
    sprite_focus(app)
        .into_iter()
        .map(|(npc_id, brightness, saturation)| (npc_id, (brightness, saturation)))
        .collect()
}

fn expected_focus(dimmed_npcs: &[&str]) -> Vec<(String, (f32, f32))> {
    ["ace", "mira", "zed"]
        .into_iter()
        .map(|npc_id| {
            let values = if dimmed_npcs.contains(&npc_id) {
                dimmed()
            } else {
                neutral()
            };
            (npc_id.to_string(), values)
        })
        .collect()
}

/// Rule 12: focus applies while a say-line whose speaker matches a sprite on
/// stage is shown; the speaking sprite draws neutral and every other sprite
/// draws with the focus's brightness and saturation.
#[test]
fn a_matched_say_line_dims_every_sprite_but_the_speaking_one() {
    let mut app = focus_app(demo_pack_root(), focus_stage(), three_sprites());
    park_on(&mut app, say("Ace"));
    sync_visuals(&mut app);
    assert_eq!(focus_by_npc(&mut app), expected_focus(&["mira", "zed"]));
}

/// Rule 12, S8: the speaker matches by NPC `name` first, then by NPC id
/// ignoring case.
#[test]
fn the_speaker_matches_by_name_and_by_id_ignoring_case() {
    let pack = named_pack();
    let mut app = focus_app(pack.path().join("pack"), focus_stage(), three_sprites());
    for speaker in ["Ace Tanaka", "ace tanaka", "ACE", "ace"] {
        park_on(&mut app, say(speaker));
        sync_visuals(&mut app);
        assert_eq!(
            focus_by_npc(&mut app),
            expected_focus(&["mira", "zed"]),
            "`{speaker}` speaks through ace"
        );
    }
}

/// Rule 12: narration, an unmatched speaker, a choice and a decision show
/// every sprite unfocused.
#[test]
fn narration_choices_and_decisions_leave_every_sprite_unfocused() {
    let mut app = focus_app(demo_pack_root(), focus_stage(), three_sprites());
    for wait in [
        say("Narrator"),
        say("Teacher"),
        Wait::Choice {
            options: vec![("Yes".to_string(), "yes".to_string())],
        },
        Wait::Decision {
            npc_id: "ace".to_string(),
            question: "greet".to_string(),
            prefix: "greet".to_string(),
        },
    ] {
        park_on(&mut app, wait.clone());
        sync_visuals(&mut app);
        assert_eq!(
            focus_by_npc(&mut app),
            expected_focus(&[]),
            "{wait:?} leaves every sprite unfocused"
        );
    }
}

/// Spec §6: a speaker whose sprite is not on stage focuses nothing.
#[test]
fn a_speaker_with_no_sprite_on_stage_leaves_every_sprite_unfocused() {
    let staging = StagingState {
        background: None,
        sprites: [
            ("mira".to_string(), "neutral".to_string()),
            ("zed".to_string(), "neutral".to_string()),
        ]
        .into(),
        sprite_positions: Default::default(),
        bgm: None,
        ambients: Default::default(),
        look: None,
    };
    let mut app = focus_app(demo_pack_root(), focus_stage(), staging);
    park_on(&mut app, say("Ace"));
    sync_visuals(&mut app);
    assert_eq!(
        focus_by_npc(&mut app),
        [
            ("mira".to_string(), neutral()),
            ("zed".to_string(), neutral()),
        ]
    );
}

/// Rule 12: every menu shows all sprites unfocused, and closing it restores
/// the focus of the line still parked underneath.
#[test]
fn an_open_menu_leaves_every_sprite_unfocused() {
    let mut app = focus_app(demo_pack_root(), focus_stage(), three_sprites());
    park_on(&mut app, say("Ace"));
    app.world_mut().resource_mut::<MenuState>().open = true;
    sync_visuals(&mut app);
    assert_eq!(focus_by_npc(&mut app), expected_focus(&[]));

    app.world_mut().resource_mut::<MenuState>().open = false;
    sync_visuals(&mut app);
    assert_eq!(focus_by_npc(&mut app), expected_focus(&["mira", "zed"]));
}

/// Spec §6: the reference stage has no focus, so a matched say-line leaves
/// every sprite neutral.
#[test]
fn the_reference_stage_leaves_every_sprite_unfocused() {
    let mut app = focus_app(demo_pack_root(), Stage::reference(), three_sprites());
    park_on(&mut app, say("Ace"));
    sync_visuals(&mut app);
    assert_eq!(focus_by_npc(&mut app), expected_focus(&[]));
}

/// Spec §6: a changed speaking line updates the drawn materials in place, with
/// no sprite entity or material asset rebuilt.
#[test]
fn a_changed_say_line_updates_the_focus_without_rebuilding_the_sprites() {
    let pack = named_pack();
    let mut app = focus_app(pack.path().join("pack"), focus_stage(), three_sprites());
    park_on(&mut app, say("Narrator"));
    sync_visuals(&mut app);
    assert_eq!(focus_by_npc(&mut app), expected_focus(&[]));
    let before = sprite_entities(&mut app);

    park_on(&mut app, say("Mira"));
    sync_visuals(&mut app);
    assert_eq!(focus_by_npc(&mut app), expected_focus(&["ace", "zed"]));
    assert_eq!(
        sprite_entities(&mut app),
        before,
        "the sprites and their materials stay as they were"
    );

    park_on(
        &mut app,
        Wait::Choice {
            options: vec![("Yes".to_string(), "yes".to_string())],
        },
    );
    sync_visuals(&mut app);
    assert_eq!(focus_by_npc(&mut app), expected_focus(&[]));
    assert_eq!(sprite_entities(&mut app), before);
}

/// Rule 12 through the real script: the demo pack's narration leaves every
/// sprite unfocused, its Ace line dims the others, and the choice after it
/// releases the focus again.
#[test]
fn the_script_narration_line_choice_sequence_focuses_only_on_the_say_line() {
    let mut app = focus_app(demo_pack_root(), focus_stage(), StagingState::default());
    let first = app
        .world_mut()
        .resource_mut::<Runtime>()
        .runner
        .run()
        .expect("the script runs");
    assert!(
        matches!(&first.wait, Some(Wait::Say { speaker, .. }) if speaker == "Narrator"),
        "{:?}",
        first.wait
    );
    {
        let mut runtime = app.world_mut().resource_mut::<Runtime>();
        runtime.staging.apply_all(&first.staged);
        runtime.staging.sprites = three_sprites().sprites;
    }
    sync_visuals(&mut app);
    assert_eq!(focus_by_npc(&mut app), expected_focus(&[]), "narration");

    let second = {
        let mut runtime = app.world_mut().resource_mut::<Runtime>();
        runtime.runner.advance_say().expect("parked on a say-line");
        let outcome = runtime.runner.run().expect("the script runs");
        runtime.staging.apply_all(&outcome.staged);
        outcome
    };
    assert!(
        matches!(&second.wait, Some(Wait::Say { speaker, .. }) if speaker == "Ace"),
        "{:?}",
        second.wait
    );
    sync_visuals(&mut app);
    assert_eq!(focus_by_npc(&mut app), expected_focus(&["mira", "zed"]));

    let third = {
        let mut runtime = app.world_mut().resource_mut::<Runtime>();
        runtime.runner.advance_say().expect("parked on a say-line");
        runtime.runner.run().expect("the script runs")
    };
    assert!(
        matches!(third.wait, Some(Wait::Choice { .. })),
        "{:?}",
        third.wait
    );
    sync_visuals(&mut app);
    assert_eq!(focus_by_npc(&mut app), expected_focus(&[]), "choice");
}
