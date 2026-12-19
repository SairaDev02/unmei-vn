//! The stage's draw order (stage plugin spec §2, §8, §9): equal layers draw in
//! NPC-id order, an ambient overlay draws above every sprite layer and the
//! full-stage colour layer draws above the ambients.

use super::*;

use bevy::ecs::system::RunSystemOnce;
use std::time::Duration;
use unmei_engine::stage::Stage;

use crate::core::StageLook;
use crate::presentation::play::{AmbientOverlay, NpcSprite, StageFxLayer};
use crate::presentation::stage::StageMaterial;

const HIGH_LAYER_STAGE: &str = r#"(
    format_version: 1,
    positions: {
        "far_left": (x: -480.0, y: -120.0, scale: 1.0, layer: 0),
        "left": (x: -240.0, y: -120.0, scale: 1.0, layer: 0),
        "center": (x: 0.0, y: -120.0, scale: 1.0, layer: 20),
        "right": (x: 240.0, y: -120.0, scale: 1.0, layer: 0),
        "far_right": (x: 480.0, y: -120.0, scale: 1.0, layer: 0),
    },
    auto: (spacing: 240.0, y: -120.0, scale: 1.0, layer: 0),
    backgrounds: {
        "school_gate": (ambient: ["rain"]),
    },
    ambients: {
        "rain": (
            image: "rain.png",
            period_ms: 1000,
            easing: "linear",
            keyframes: [(opacity: 0.5), ()],
        ),
    },
    effects: {
        "flash": (
            kind: "stage",
            color: (r: 1.0, g: 1.0, b: 1.0, a: 0.8),
            duration_ms: 400,
            easing: "linear",
            keyframes: [(opacity: 0.0), ()],
        ),
    },
)
"#;

const HIGH_LAYER_SCENE: &str =
    "bg school_gate\nsprite ace neutral at center\nNarrator: One.\nfx flash\nNarrator: Two.\nNarrator: Three.\n";

fn png(rgba: [u8; 4]) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(32, 32, image::Rgba(rgba));
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .expect("the PNG encodes");
    bytes
}

fn staging_of(sprites: &[(&str, &str)], positions: &[(&str, &str)]) -> StagingState {
    StagingState {
        background: None,
        sprites: sprites
            .iter()
            .map(|(npc, pose)| ((*npc).to_string(), (*pose).to_string()))
            .collect(),
        sprite_positions: positions
            .iter()
            .map(|(npc, position)| ((*npc).to_string(), (*position).to_string()))
            .collect(),
        bgm: None,
        ambients: Default::default(),
        look: None,
    }
}

fn plain_app(stage: Stage, staging: StagingState) -> App {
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
        .insert_resource(StageLook(stage));
    app
}

fn plain_sync(app: &mut App) {
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
}

fn plain_z(app: &mut App) -> Vec<(String, f32)> {
    let world = app.world_mut();
    let mut query = world.query::<(&NpcSprite, &Transform)>();
    let mut drawn: Vec<(String, f32)> = query
        .iter(world)
        .map(|(npc, transform)| (npc.npc_id().to_string(), transform.translation.z))
        .collect();
    drawn.sort_by(|left, right| left.0.cmp(&right.0));
    drawn
}

fn plain_z_of(app: &mut App, npc_id: &str) -> f32 {
    plain_z(app)
        .into_iter()
        .find(|(id, _)| id == npc_id)
        .unwrap_or_else(|| panic!("{npc_id} is drawn"))
        .1
}

fn preload_images(app: &mut App) {
    let paths = ["backgrounds/school_gate.png", "sprites/ace/neutral.png"];
    let handles: Vec<Handle<Image>> = {
        let server = app.world().resource::<AssetServer>();
        paths.iter().map(|path| server.load(*path)).collect()
    };
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    for handle in handles {
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
        let image = Image::new(
            Extent3d {
                width: 32,
                height: 32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            vec![255; 32 * 32 * 4],
            TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::default(),
        );
        images
            .insert(&handle, image)
            .expect("the test image inserts");
    }
}

fn high_layer_app(dir: &tempfile::TempDir) -> App {
    let root = dir.path().join("pack");
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::ZERO,
        ))
        .add_plugins(AssetPlugin {
            file_path: root.join("assets").to_string_lossy().into_owned(),
            ..default()
        })
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .init_asset::<StageMaterial>()
        .init_resource::<crate::presentation::stage::StageImages>()
        .init_asset::<bevy_kira_audio::AudioSource>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AssetWatch>()
        .insert_resource(RuntimeConfig::new(root, None).with_dev_mode(true))
        .add_plugins(RuntimeCorePlugin);
    attach_text_faces(&mut app);
    crate::presentation::render::register(&mut app);
    app.update();
    preload_images(&mut app);
    enter_play(&mut app);
    app
}

fn high_layer_sync(app: &mut App) {
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_stage_quads)
        .expect("the quad sync runs");
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_ambient_loops)
        .expect("the ambient sync runs");
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_stage_fx)
        .expect("the fx sync runs");
}

fn high_layer_pack() -> tempfile::TempDir {
    let dir = temp_pack();
    let root = dir.path().join("pack");
    std::fs::write(root.join("scenes/first_meeting.unmei"), HIGH_LAYER_SCENE)
        .expect("the scene writes");
    std::fs::create_dir_all(root.join("stage")).expect("the stage folder");
    std::fs::write(root.join("stage/stage.ron"), HIGH_LAYER_STAGE).expect("the stage file writes");
    std::fs::write(root.join("stage/rain.png"), png([0, 255, 0, 255]))
        .expect("the rain image writes");
    dir
}

fn sprite_z(app: &mut App, npc_id: &str) -> f32 {
    let world = app.world_mut();
    let mut query = world.query::<(&NpcSprite, &Transform)>();
    query
        .iter(world)
        .find(|(npc, _)| npc.npc_id() == npc_id)
        .map(|(_, transform)| transform.translation.z)
        .unwrap_or_else(|| panic!("{npc_id} is drawn"))
}

fn ambient_zs(app: &mut App) -> Vec<f32> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<&Transform, With<AmbientOverlay>>();
    query
        .iter(world)
        .map(|transform| transform.translation.z)
        .collect()
}

fn colour_layer_z(app: &mut App) -> Option<f32> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<&Transform, With<StageFxLayer>>();
    query
        .iter(world)
        .next()
        .map(|transform| transform.translation.z)
}

/// Spec §2: two sprites on one layer draw in NPC-id order, so the higher NPC
/// id draws in front whatever the staging or spawn order and whether they are
/// placed or arranged by `auto`.
#[test]
fn equal_layer_sprites_draw_in_npc_id_order() {
    let reversed = staging_of(
        &[("zed", "neutral"), ("mira", "neutral"), ("ace", "neutral")],
        &[],
    );
    let mut app = plain_app(Stage::reference(), reversed);
    plain_sync(&mut app);
    let auto = plain_z(&mut app);
    assert_eq!(
        auto.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["ace", "mira", "zed"],
        "the auto arrangement keeps NPC-id order"
    );
    assert!(
        auto[0].1 < auto[1].1 && auto[1].1 < auto[2].1,
        "equal layers draw in ascending NPC-id order: {auto:?}"
    );

    let placed = staging_of(
        &[("zed", "neutral"), ("mira", "neutral"), ("ace", "neutral")],
        &[("zed", "left"), ("mira", "center"), ("ace", "right")],
    );
    let mut app = plain_app(Stage::reference(), placed);
    plain_sync(&mut app);
    let zed = plain_z_of(&mut app, "zed");
    let mira = plain_z_of(&mut app, "mira");
    let ace = plain_z_of(&mut app, "ace");
    assert!(
        ace < mira && mira < zed,
        "the NPC-id order holds across the placed positions too: ace {ace}, mira {mira}, zed {zed}"
    );
}

/// Spec §2: the layer decides the order across layers, so a sprite on a higher
/// layer draws in front even when its NPC id sorts first.
#[test]
fn a_higher_layer_draws_in_front_of_a_lower_one() {
    let mut placements = [unmei_engine::stage::Placement {
        x: 0.0,
        y: -120.0,
        scale: 1.0,
        layer: 0,
        flip: false,
    }; 5];
    placements[1] = unmei_engine::stage::Placement {
        x: -240.0,
        y: -120.0,
        scale: 1.0,
        layer: 1,
        flip: false,
    };
    let stage = Stage {
        positions: unmei_engine::stage::Positions::new(placements),
        ..Stage::reference()
    };
    let staging = staging_of(
        &[("aaa", "neutral"), ("zzz", "neutral")],
        &[("aaa", "left"), ("zzz", "center")],
    );
    let mut app = plain_app(stage, staging);
    plain_sync(&mut app);
    assert!(
        plain_z_of(&mut app, "aaa") > plain_z_of(&mut app, "zzz"),
        "the higher layer draws in front even though its NPC id sorts first"
    );
}

/// Spec §8, §9: an ambient overlay draws above every sprite layer, the
/// full-stage colour layer above the ambient, and both stay below the player's
/// UI because the UI draws in its own pass.
#[test]
fn the_ambient_and_the_colour_layer_draw_above_a_high_sprite_layer() {
    let dir = high_layer_pack();
    let mut app = high_layer_app(&dir);
    high_layer_sync(&mut app);

    let sprite = sprite_z(&mut app, "ace");
    assert_eq!(sprite, 21.0, "layer 20 draws at z 21");
    let ambient = ambient_zs(&mut app);
    assert_eq!(ambient.len(), 1, "the background's ambient is drawn");
    assert!(
        ambient[0] > sprite,
        "the ambient overlay ({}) draws above the layer-20 sprite ({sprite})",
        ambient[0]
    );

    press_and_update(&mut app, KeyCode::Space);
    high_layer_sync(&mut app);
    let flash = colour_layer_z(&mut app).expect("the flash's colour layer is spawned");
    assert!(
        flash > ambient[0],
        "the colour layer ({flash}) draws above the ambient overlay ({})",
        ambient[0]
    );
}
