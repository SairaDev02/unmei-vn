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
    };
    let mut app = staging_app(crate::core::StageLook(Stage::reference()), staging);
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
    };
    let mut app = staging_app(crate::core::StageLook(Stage::reference()), staging);
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
    assert_eq!(
        drawn_npcs(&mut app),
        [
            (-240.0, -120.0, 1.0, Vec3::ONE),
            (-120.0, -120.0, 1.0, Vec3::ONE),
            (120.0, -120.0, 1.0, Vec3::ONE),
        ],
        "ace is placed at left; mira and zed share the auto layout centred on 0"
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
        background: Stage::reference().background,
        positions: Positions::new(placements),
        auto: Stage::reference().auto,
        npcs: BTreeMap::new(),
        backgrounds: Stage::reference().backgrounds,
    };
    let staging = StagingState {
        background: None,
        sprites: [("ace".to_string(), "neutral".to_string())].into(),
        sprite_positions: [("ace".to_string(), "center".to_string())].into(),
        bgm: None,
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
    };
    let mut app = staging_app(crate::core::StageLook(stage), staging);
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
    assert_eq!(
        drawn_npcs(&mut app),
        [
            (-455.0, -135.0, 1.0, Vec3::ONE),
            (-215.0, -135.0, 1.0, Vec3::ONE),
            (25.0, -135.0, 1.0, Vec3::ONE),
            (265.0, -135.0, 1.0, Vec3::ONE),
            (505.0, -135.0, 1.0, Vec3::ONE),
        ]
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
            },
        )]),
        ..Stage::reference()
    };
    let staging = StagingState {
        background: None,
        sprites: [("ace".to_string(), "neutral".to_string())].into(),
        sprite_positions: BTreeMap::new(),
        bgm: None,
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
            },
        )]),
        ..Stage::reference()
    };
    let staging = StagingState {
        background: None,
        sprites: BTreeMap::new(),
        sprite_positions: BTreeMap::new(),
        bgm: None,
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
