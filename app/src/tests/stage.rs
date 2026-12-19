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
