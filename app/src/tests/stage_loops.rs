//! Looks, ambient overlays, idle loops, the toggle `fx` kinds and their save
//! state (stage plugin spec §4, §6, §8, §9, §10; rules 8, 11, 15, 18, 19).

use super::*;

use std::time::Duration;

use bevy::ecs::system::RunSystemOnce;
use unmei_engine::stage::{Stage, StageOutcome};

use crate::core::{SkipState, StageLook};
use crate::failure::captures;
use crate::presentation::play::StageFxCues;
use crate::presentation::stage::StageMaterial;
use crate::session::RestartOutcome;

const POSITIONS: &str = r#"positions: {
        "far_left": (x: -480.0, y: -120.0, scale: 1.0, layer: 0),
        "left": (x: -240.0, y: -120.0, scale: 1.0, layer: 0),
        "center": (x: 0.0, y: -120.0, scale: 1.0, layer: 0),
        "right": (x: 240.0, y: -120.0, scale: 1.0, layer: 0),
        "far_right": (x: 480.0, y: -120.0, scale: 1.0, layer: 0),
    },"#;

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

fn stage_ron(extra: &str) -> String {
    format!(
        "(\n    format_version: 1,\n    {POSITIONS}\n    auto: (spacing: 240.0, y: -120.0, scale: 1.0, layer: 0),\n{extra}\n)"
    )
}

/// A temp copy of the demo pack with a custom entry scene, an extra `night`
/// background, and the staged files.
fn loops_pack(stage: Option<&str>, scene: &str, second: Option<&str>) -> tempfile::TempDir {
    let dir = temp_pack();
    let root = dir.path().join("pack");
    std::fs::write(root.join("scenes/first_meeting.unmei"), scene).expect("the scene writes");
    if let Some(second) = second {
        std::fs::write(root.join("scenes/second.unmei"), second).expect("the second scene writes");
    }
    std::fs::copy(
        root.join("assets/backgrounds/school_gate.png"),
        root.join("assets/backgrounds/night.png"),
    )
    .expect("the night background copies");
    if let Some(stage) = stage {
        std::fs::create_dir_all(root.join("stage")).expect("the stage folder");
        std::fs::write(root.join("stage/stage.ron"), stage).expect("the stage file writes");
        std::fs::write(root.join("stage/rain.png"), png([0, 255, 0, 255]))
            .expect("the rain image writes");
        std::fs::write(root.join("stage/ember.png"), png([255, 0, 255, 255]))
            .expect("the ember image writes");
    }
    dir
}

const PNG_SIDE: f32 = 32.0;

fn test_image() -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    Image::new(
        Extent3d {
            width: PNG_SIDE as u32,
            height: PNG_SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![255; (PNG_SIDE as usize) * (PNG_SIDE as usize) * 4],
        TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    )
}

#[derive(Resource)]
struct PreloadedImages {
    _handles: Vec<Handle<Image>>,
}

fn preload_images(app: &mut App) {
    let paths = [
        "backgrounds/school_gate.png",
        "backgrounds/night.png",
        "sprites/ace/neutral.png",
        "sprites/mira/neutral.png",
    ];
    let handles: Vec<Handle<Image>> = {
        let server = app.world().resource::<AssetServer>();
        paths.iter().map(|path| server.load(*path)).collect()
    };
    {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        for handle in &handles {
            images
                .insert(handle, test_image())
                .expect("the test image inserts");
        }
    }
    app.insert_resource(PreloadedImages { _handles: handles });
}

fn loops_app(dir: &tempfile::TempDir) -> App {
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

fn sync(app: &mut App) {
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
        .run_system_once(crate::presentation::play::sync_idle_loops)
        .expect("the idle sync runs");
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_stage_fx)
        .expect("the fx sync runs");
}

fn advance(app: &mut App, seconds: f32) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(seconds));
    sync(app);
}

fn staging_look(app: &App) -> Option<String> {
    app.world().resource::<Runtime>().staging.look.clone()
}

fn staging_ambients(app: &App) -> Vec<String> {
    app.world()
        .resource::<Runtime>()
        .staging
        .ambients
        .iter()
        .cloned()
        .collect()
}

type Tint = (f32, f32, f32, f32);

fn material(app: &App, id: bevy::asset::AssetId<StageMaterial>) -> Tint {
    let asset = app
        .world()
        .resource::<Assets<StageMaterial>>()
        .get(id)
        .expect("the material");
    let tint = asset.tint.to_srgba();
    (tint.red, tint.green, tint.blue, tint.alpha)
}

fn material_treatment(app: &App, id: bevy::asset::AssetId<StageMaterial>) -> [f32; 6] {
    let asset = app
        .world()
        .resource::<Assets<StageMaterial>>()
        .get(id)
        .expect("the material");
    let tint = asset.tint.to_srgba();
    [
        tint.red,
        tint.green,
        tint.blue,
        tint.alpha,
        asset.brightness,
        asset.saturation,
    ]
}

fn background_material(app: &mut App) -> Tint {
    let world = app.world_mut();
    let mut query = world
        .query_filtered::<&MeshMaterial2d<StageMaterial>, With<crate::presentation::play::BackgroundSprite>>();
    let id = query
        .iter(world)
        .next()
        .expect("the background is drawn")
        .0
        .id();
    material(app, id)
}

fn background_materials(app: &mut App) -> Vec<[f32; 6]> {
    let world = app.world_mut();
    let mut query = world
        .query_filtered::<&MeshMaterial2d<StageMaterial>, With<crate::presentation::play::BackgroundSprite>>();
    let ids: Vec<bevy::asset::AssetId<StageMaterial>> =
        query.iter(world).map(|material| material.0.id()).collect();
    let mut rows: Vec<[f32; 6]> = ids
        .into_iter()
        .map(|id| material_treatment(app, id))
        .collect();
    rows.sort_by(|left, right| left[4].total_cmp(&right[4]));
    rows
}

fn sprite_material(app: &mut App, npc_id: &str) -> Tint {
    let world = app.world_mut();
    let mut query = world.query::<(
        &crate::presentation::play::NpcSprite,
        &MeshMaterial2d<StageMaterial>,
    )>();
    let id = query
        .iter(world)
        .find(|(sprite, _)| sprite.npc_id() == npc_id)
        .map(|(_, material)| material.0.id())
        .unwrap_or_else(|| panic!("{npc_id} is drawn"));
    material(app, id)
}

fn overlays(app: &mut App) -> Vec<(String, Transform, Tint)> {
    let world = app.world_mut();
    let mut query = world.query::<(
        &crate::presentation::play::AmbientOverlay,
        &Transform,
        &MeshMaterial2d<StageMaterial>,
    )>();
    let mut drawn: Vec<(String, Transform, bevy::asset::AssetId<StageMaterial>)> = query
        .iter(world)
        .map(|(overlay, transform, material)| {
            (overlay.name().to_string(), *transform, material.0.id())
        })
        .collect();
    drawn.sort_by(|left, right| left.0.cmp(&right.0));
    drawn
        .into_iter()
        .map(|(name, transform, id)| (name, transform, material(app, id)))
        .collect()
}

fn npc(app: &mut App, npc_id: &str) -> Transform {
    let world = app.world_mut();
    let mut query = world.query::<(&crate::presentation::play::NpcSprite, &Transform)>();
    *query
        .iter(world)
        .find(|(sprite, _)| sprite.npc_id() == npc_id)
        .map(|(_, transform)| transform)
        .unwrap_or_else(|| panic!("{npc_id} is drawn"))
}

fn close(left: f32, right: f32) -> bool {
    (left - right).abs() < 1e-3
}

const LOOKS: &str = r#"    looks: {
        "sepia": (
            tint: (r: 1.0, g: 0.9, b: 0.8, a: 1.0),
            brightness: 0.8,
            saturation: 0.4,
            vignette: 0.5,
        ),
        "night": (
            tint: (r: 0.5, g: 0.6, b: 1.0, a: 1.0),
            brightness: 0.5,
            saturation: 0.7,
        ),
    },
    ambients: {
        "rain": (
            image: "rain.png",
            period_ms: 1000,
            easing: "linear",
            keyframes: [(opacity: 0.5, x: 40.0), (opacity: 1.0, x: 0.0)],
        ),
        "ember": (
            image: "ember.png",
            period_ms: 800,
            easing: "linear",
            keyframes: [(y: 20.0), ()],
        ),
    },
    effects: {
        "rain_on": (kind: "ambient_on", ambient: "rain"),
        "rain_off": (kind: "ambient_off", ambient: "rain"),
        "sepia_on": (kind: "look_on", look: "sepia"),
        "night_on": (kind: "look_on", look: "night"),
        "look_off": (kind: "look_off"),
    },"#;

/// Spec §6, rule 11: a look survives a `bg` change and a scene jump (both the
/// script's and the Timeline's), and a new look replaces the active one.
#[test]
fn a_look_survives_a_bg_change_and_a_scene_jump_and_a_new_look_replaces_it() {
    let stage = stage_ron(&format!(
        "{LOOKS}\n    backgrounds: {{\n        \"night\": (brightness: 0.5),\n    }},"
    ));
    let scene = "bg school_gate\nsprite ace neutral\nNarrator: One.\nfx sepia_on\nNarrator: Two.\nbg night\nNarrator: Three.\nfx night_on\nNarrator: Four.\njump second\n";
    let second = "Narrator: Elsewhere.\nNarrator: More.\n";
    let dir = loops_pack(Some(&stage), scene, Some(second));
    let mut app = loops_app(&dir);
    sync(&mut app);
    assert_eq!(staging_look(&app), None);
    let (r, g, b, _) = background_material(&mut app);
    assert!(close(r, 1.0) && close(g, 1.0) && close(b, 1.0), "neutral");

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(staging_look(&app).as_deref(), Some("sepia"));
    let (r, g, b, _) = background_material(&mut app);
    assert!(
        close(r, 1.0) && close(g, 0.9) && close(b, 0.8),
        "the sepia tint draws on the background: {r} {g} {b}"
    );

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(
        staging_look(&app).as_deref(),
        Some("sepia"),
        "a bg change keeps the look"
    );
    let (r, g, b, _) = background_material(&mut app);
    assert!(
        close(r, 1.0) && close(g, 0.9) && close(b, 0.8),
        "the new background draws with the same look: {r} {g} {b}"
    );

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(
        staging_look(&app).as_deref(),
        Some("night"),
        "a new look replaces the active one"
    );
    let (r, g, b, _) = background_material(&mut app);
    assert!(
        close(r, 0.5) && close(g, 0.6) && close(b, 1.0),
        "the night look replaced sepia: {r} {g} {b}"
    );

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(
        staging_look(&app).as_deref(),
        Some("night"),
        "a script scene jump keeps the look"
    );
    let outcome = app
        .world_mut()
        .run_system_once(|mut session: SessionInput| {
            session.transitions().restart_scene("first_meeting")
        })
        .expect("the restart system runs");
    assert_eq!(outcome, RestartOutcome::Restarted);
    sync(&mut app);
    assert_eq!(
        staging_look(&app).as_deref(),
        Some("night"),
        "the Timeline's scene jump keeps the look"
    );
    let (r, g, b, _) = background_material(&mut app);
    assert!(
        close(r, 0.5) && close(g, 0.6) && close(b, 1.0),
        "the look still draws after the Timeline jump: {r} {g} {b}"
    );
}

/// Spec §8, rule 15: `ambient_on` starts an ambient loop, `ambient_off` stops
/// it, `look_on` switches a look on and `look_off` switches it off. The
/// overlays draw above the sprites and below the text box, and the look
/// applies to the sprites and the overlay too.
#[test]
fn the_toggle_effects_switch_ambient_overlays_and_the_look() {
    let stage = stage_ron(LOOKS);
    let scene = "bg school_gate\nsprite ace neutral\nNarrator: One.\nfx rain_on\nNarrator: Two.\nfx sepia_on\nNarrator: Three.\nfx rain_off\nNarrator: Four.\nfx look_off\nNarrator: Five.\n";
    let dir = loops_pack(Some(&stage), scene, None);
    let mut app = loops_app(&dir);
    sync(&mut app);
    assert!(overlays(&mut app).is_empty(), "no ambient runs yet");

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(staging_ambients(&app), ["rain".to_string()]);
    let drawn = overlays(&mut app);
    assert_eq!(drawn.len(), 1, "the ambient overlay is drawn");
    let (name, transform, (_, _, _, alpha)) = &drawn[0];
    assert_eq!(name, "rain");
    assert!(
        transform.translation.z > npc(&mut app, "ace").translation.z,
        "the ambient overlay draws above the sprites: {transform:?}"
    );
    assert_eq!(transform.scale.x, 1280.0);
    assert_eq!(transform.scale.y, 720.0);
    assert!(close(*alpha, 0.5), "the first keyframe's opacity: {alpha}");
    assert!(
        close(transform.translation.x, 40.0),
        "the first keyframe's x offset: {transform:?}"
    );

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(staging_look(&app).as_deref(), Some("sepia"));
    let (r, g, b, _) = background_material(&mut app);
    assert!(close(r, 1.0) && close(g, 0.9) && close(b, 0.8));
    let (sr, sg, sb, _) = sprite_material(&mut app, "ace");
    assert!(
        close(sr, 1.0) && close(sg, 0.9) && close(sb, 0.8),
        "the look applies to the sprites: {sr} {sg} {sb}"
    );
    let (_, _, (_, _, vb, _)) = overlays(&mut app).remove(0);
    assert!(
        close(vb, 0.8),
        "the look's tint applies to the overlay: {vb}"
    );

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert!(staging_ambients(&app).is_empty());
    assert!(overlays(&mut app).is_empty(), "ambient_off stops the loop");

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(staging_look(&app), None);
    let (r, g, b, _) = background_material(&mut app);
    assert!(close(r, 1.0) && close(g, 1.0) && close(b, 1.0));
    let (sr, sg, sb, _) = sprite_material(&mut app, "ace");
    assert!(close(sr, 1.0) && close(sg, 1.0) && close(sb, 1.0));
}

/// Spec §8: under the reference stage (a pack with no `stage/` folder) the
/// toggle effects do nothing visible and leave no staging state.
#[test]
fn toggle_fx_does_nothing_under_the_reference_stage() {
    let scene = "bg school_gate\nsprite ace neutral\nNarrator: One.\nfx rain_on\nNarrator: Two.\n";
    let dir = loops_pack(None, scene, None);
    let mut app = loops_app(&dir);
    assert_eq!(
        app.world().resource::<StageLook>().0,
        Stage::reference(),
        "no stage folder means the reference stage"
    );
    sync(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(staging_look(&app), None);
    assert!(staging_ambients(&app).is_empty());
    assert!(overlays(&mut app).is_empty());
}

/// Spec §6, §8: while a background transition runs, the look is applied on
/// top of each background's own treatment on both the old and the new quad.
#[test]
fn a_look_applies_to_both_quads_during_a_background_transition() {
    let stage = stage_ron(&format!(
        "{LOOKS}\n    transitions: {{\n        \"fade\": (\n            from: (duration_ms: 400, easing: \"linear\", keyframes: [(opacity: 1.0), (opacity: 0.0)]),\n            to: (duration_ms: 400, easing: \"linear\", keyframes: [(opacity: 0.0), (opacity: 1.0)]),\n        ),\n    }},\n    default_transition: \"fade\",\n    backgrounds: {{\n        \"night\": (brightness: 0.5),\n    }},"
    ));
    let scene = "bg school_gate\nsprite ace neutral\nNarrator: One.\nfx sepia_on\nNarrator: Two.\nbg night\nNarrator: Three.\n";
    let dir = loops_pack(Some(&stage), scene, None);
    let mut app = loops_app(&dir);
    sync(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(staging_look(&app).as_deref(), Some("sepia"));
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    let shown = background_materials(&mut app);
    assert_eq!(
        shown.len(),
        2,
        "the old and new background quads draw during the transition: {shown:?}"
    );
    for row in &shown {
        let [r, g, b, _, _, saturation] = *row;
        assert!(
            close(r, 1.0) && close(g, 0.9) && close(b, 0.8),
            "both quads draw the look's tint: {shown:?}"
        );
        assert!(close(saturation, 0.4), "the look's saturation: {shown:?}");
    }
    assert!(
        close(shown[0][4], 0.4),
        "the new background's own brightness combines with the look: {shown:?}"
    );
    assert!(
        close(shown[1][4], 0.8),
        "the old background's own brightness combines with the look: {shown:?}"
    );
}

/// Spec §9: an ambient a background lists runs while that background shows,
/// without any `fx` toggle and without entering the toggled set.
#[test]
fn a_backgrounds_ambient_list_runs_while_it_shows() {
    let stage = stage_ron(&format!(
        "{LOOKS}\n    backgrounds: {{\n        \"school_gate\": (ambient: [\"ember\"]),\n        \"night\": (ambient: [\"rain\"]),\n    }},"
    ));
    let scene = "bg school_gate\nsprite ace neutral\nNarrator: One.\nbg night\nNarrator: Two.\n";
    let dir = loops_pack(Some(&stage), scene, None);
    let mut app = loops_app(&dir);
    sync(&mut app);
    let drawn = overlays(&mut app);
    assert_eq!(
        drawn
            .iter()
            .map(|(name, ..)| name.as_str())
            .collect::<Vec<_>>(),
        ["ember"],
        "the background's ambient runs with no fx"
    );
    assert!(staging_ambients(&app).is_empty(), "not a toggled ambient");

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    let drawn = overlays(&mut app);
    assert_eq!(
        drawn
            .iter()
            .map(|(name, ..)| name.as_str())
            .collect::<Vec<_>>(),
        ["rain"],
        "the next background swaps its listed ambients"
    );
}

/// Spec §9, rule 18: ambient and idle loops run on real time and keep running
/// under the presentation pause and under text skip.
#[test]
fn ambient_and_idle_loops_keep_running_under_skip_and_the_presentation_pause() {
    let stage = stage_ron(&format!(
        "{LOOKS}\n    npcs: {{\n        \"ace\": (idle: (period_ms: 1000, easing: \"linear\", keyframes: [(x: 40.0), ()])),\n    }},"
    ));
    let scene = "bg school_gate\nsprite ace neutral\nNarrator: One.\nfx rain_on\nNarrator: Two.\n";
    let dir = loops_pack(Some(&stage), scene, None);
    let mut app = loops_app(&dir);
    sync(&mut app);
    let start = npc(&mut app, "ace");
    assert!(
        close(start.translation.x, 40.0),
        "the idle loop starts at its first keyframe: {start:?}"
    );
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(overlays(&mut app).len(), 1);

    advance(&mut app, 0.125);
    let placed = npc(&mut app, "ace");
    assert!(
        close(placed.translation.x, 30.0),
        "the idle loop ages on real time: {placed:?}"
    );
    let (_, transform, (_, _, _, alpha)) = overlays(&mut app).remove(0);
    assert!(close(transform.translation.x, 30.0), "{transform:?}");
    assert!(close(alpha, 0.625), "the ambient ages too: {alpha}");

    app.world_mut().resource_mut::<SkipState>().engage();
    advance(&mut app, 0.125);
    let placed = npc(&mut app, "ace");
    assert!(
        close(placed.translation.x, 20.0),
        "text skip never cuts an idle loop: {placed:?}"
    );
    let (_, transform, (_, _, _, alpha)) = overlays(&mut app).remove(0);
    assert!(close(transform.translation.x, 20.0), "{transform:?}");
    assert!(
        close(alpha, 0.75),
        "text skip keeps the ambient running: {alpha}"
    );
    app.world_mut().resource_mut::<SkipState>().disarm();

    {
        let mut menu = app.world_mut().resource_mut::<MenuState>();
        menu.open = true;
        menu.view = MenuView::Slots;
    }
    advance(&mut app, 0.125);
    let placed = npc(&mut app, "ace");
    assert!(
        close(placed.translation.x, 10.0),
        "the presentation pause keeps the idle loop running: {placed:?}"
    );
    let (_, transform, (_, _, _, alpha)) = overlays(&mut app).remove(0);
    assert!(close(transform.translation.x, 10.0), "{transform:?}");
    assert!(
        close(alpha, 0.875),
        "the pause keeps the ambient running: {alpha}"
    );
}

/// Spec §10, rule 19: with Reduce motion on (`play.reduce_motion`), ambient
/// and idle loops hold at their first keyframe, and resume when it is off.
#[test]
fn reduce_motion_holds_ambient_and_idle_loops_at_their_first_keyframe() {
    let stage = stage_ron(&format!(
        "{LOOKS}\n    npcs: {{\n        \"ace\": (idle: (period_ms: 1000, easing: \"linear\", keyframes: [(x: 40.0), ()])),\n    }},"
    ));
    let scene = "bg school_gate\nsprite ace neutral\nNarrator: One.\nfx rain_on\nNarrator: Two.\n";
    let dir = loops_pack(Some(&stage), scene, None);
    let mut app = loops_app(&dir);
    sync(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    advance(&mut app, 0.25);
    assert!(
        close(npc(&mut app, "ace").translation.x, 20.0),
        "the idle loop runs before Reduce motion is on"
    );
    let (_, moved, _) = overlays(&mut app).remove(0);
    assert!(close(moved.translation.x, 20.0), "{moved:?}");

    app.world_mut()
        .resource_mut::<SettingsState>()
        .toggle_reduce_motion();
    assert!(app.world().resource::<SettingsState>().reduce_motion());
    sync(&mut app);
    assert!(
        close(npc(&mut app, "ace").translation.x, 40.0),
        "Reduce motion holds the idle loop at its first keyframe"
    );
    let (_, held, (_, _, _, alpha)) = overlays(&mut app).remove(0);
    assert!(close(held.translation.x, 40.0), "{held:?}");
    assert!(close(alpha, 0.5), "{alpha}");

    advance(&mut app, 0.5);
    assert!(
        close(npc(&mut app, "ace").translation.x, 40.0),
        "the held idle loop does not age"
    );
    let (_, held, (_, _, _, alpha)) = overlays(&mut app).remove(0);
    assert!(close(held.translation.x, 40.0), "{held:?}");
    assert!(close(alpha, 0.5), "{alpha}");
}

/// Spec §4, §8, §9, rule 8: a save holds the toggled ambients and the look as
/// version 3; loading restores them without replaying a track or effect; a
/// saved ambient or look the plugin lacks is dropped with one log line.
#[test]
fn a_load_restores_the_look_and_ambients_without_replay_and_drops_unknown_names() {
    let stage = stage_ron(&format!(
        "{LOOKS}\n    tracks: (\n        appear: (\n            duration_ms: 500,\n            easing: \"linear\",\n            keyframes: [(opacity: 0.0), ()],\n        ),\n    ),"
    ));
    let scene = "bg school_gate\nsprite ace neutral\nNarrator: One.\nfx rain_on\nNarrator: Two.\nfx sepia_on\nNarrator: Three.\n";
    let dir = loops_pack(Some(&stage), scene, None);
    let mut app = loops_app(&dir);
    sync(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(staging_look(&app).as_deref(), Some("sepia"));
    assert_eq!(staging_ambients(&app), ["rain".to_string()]);

    let save = {
        let runtime = app.world().resource::<Runtime>();
        SaveFile::capture(&runtime.runner, &runtime.staging)
    };
    assert_eq!(save.version, save::SAVE_VERSION);
    assert_eq!(save.version, 3, "the save format is version 3");
    let text = save.to_ron().expect("the save encodes");
    assert!(text.contains("ambients"), "{text}");
    assert!(text.contains("look"), "{text}");

    app.world_mut()
        .run_system_once(|mut session: SessionInput| {
            session.transitions().new_game();
        })
        .expect("the new game system runs");
    sync(&mut app);
    assert_eq!(staging_look(&app), None);
    assert!(staging_ambients(&app).is_empty());
    assert!(overlays(&mut app).is_empty());

    let path = PathBuf::from("demo-pack.slot1.save.ron");
    let save = Mutex::new(Some(save));
    let outcome = app
        .world_mut()
        .run_system_once(move |mut session: SessionInput| {
            let save = save.lock().expect("lock").take().expect("one save");
            session.transitions().restore_loaded(save, &path)
        })
        .expect("the restore system runs");
    assert_eq!(outcome, LoadOutcome::Loaded);
    sync(&mut app);
    assert_eq!(staging_look(&app).as_deref(), Some("sepia"));
    assert_eq!(staging_ambients(&app), ["rain".to_string()]);
    assert_eq!(overlays(&mut app).len(), 1, "the toggled ambient restored");
    let (r, g, b, _) = background_material(&mut app);
    assert!(close(r, 1.0) && close(g, 0.9) && close(b, 0.8));
    assert_eq!(
        app.world().resource::<StageFxCues>().running_count(),
        0,
        "a load replays no effect"
    );
    let world = app.world_mut();
    let mut sprites = world.query::<&crate::presentation::play::NpcSprite>();
    assert!(
        sprites.iter(world).all(|sprite| !sprite.is_animating()),
        "a load replays no track"
    );

    let mut foreign = {
        let runtime = app.world().resource::<Runtime>();
        SaveFile::capture(&runtime.runner, &runtime.staging)
    };
    foreign.staging.ambients.insert("snow".to_string());
    foreign.staging.ambients.insert("hail".to_string());
    foreign.staging.look = Some("dusk".to_string());
    captures::install();
    captures::take();
    let path = PathBuf::from("demo-pack.slot2.save.ron");
    let foreign = Mutex::new(Some(foreign));
    let outcome = app
        .world_mut()
        .run_system_once(move |mut session: SessionInput| {
            let save = foreign.lock().expect("lock").take().expect("one save");
            session.transitions().restore_loaded(save, &path)
        })
        .expect("the restore system runs");
    assert_eq!(outcome, LoadOutcome::Loaded);
    assert_eq!(staging_look(&app), None);
    assert_eq!(
        staging_ambients(&app),
        ["rain".to_string()],
        "the known ambient stays, the unknown ones drop"
    );
    let dropped: Vec<String> = captures::take()
        .into_iter()
        .filter(|(_, _, message)| message.contains("dropped unknown stage"))
        .map(|(_, _, message)| message)
        .collect();
    assert_eq!(dropped.len(), 1, "one log line: {dropped:?}");
    for name in ["look `dusk`", "ambient `hail`", "ambient `snow`"] {
        assert!(dropped[0].contains(name), "{name} in {}", dropped[0]);
    }
}

/// Spec §9: an idle loop is an inline loop on the NPC entry, so an NPC with no
/// entry and a stage without the game's idle loop keep their tracks only.
#[test]
fn the_idle_loop_is_inline_on_the_npc_and_an_npc_without_one_stays_put() {
    let stage = stage_ron(
        r#"    npcs: {
        "ace": (idle: (period_ms: 1000, easing: "linear", keyframes: [(scale: 1.5), ()])),
    },"#,
    );
    let scene = "bg school_gate\nsprite ace neutral\nsprite mira neutral\nNarrator: One.\n";
    let dir = loops_pack(Some(&stage), scene, None);
    let mut app = loops_app(&dir);
    sync(&mut app);
    let ace = npc(&mut app, "ace");
    let mira = npc(&mut app, "mira");
    assert!(
        close(ace.scale.x, 1.5 * PNG_SIDE),
        "the idle loop scales the sprite quad: {ace:?}"
    );
    assert!(
        close(mira.scale.x, PNG_SIDE),
        "an NPC with no idle entry stays put: {mira:?}"
    );
    advance(&mut app, 0.25);
    let ace = npc(&mut app, "ace");
    assert!(
        close(ace.scale.x, 1.25 * PNG_SIDE),
        "the idle loop interpolates on the sprite: {ace:?}"
    );
    assert_eq!(npc(&mut app, "mira"), mira);
}

#[test]
fn the_stage_plugin_loads_the_looks_ambients_and_idles_of_the_fixture() {
    let stage = stage_ron(&format!(
        "{LOOKS}\n    backgrounds: {{\n        \"night\": (ambient: [\"rain\"]),\n    }},"
    ));
    let dir = loops_pack(Some(&stage), "Narrator: One.\n", None);
    let loaded = load_pack(&dir.path().join("pack")).expect("the pack loads");
    assert!(
        matches!(loaded.stage, StageOutcome::Loaded(_)),
        "{:?}",
        loaded.stage.findings()
    );
    let stage = loaded.stage.stage().expect("the stage plugin loaded");
    assert_eq!(stage.looks.len(), 2);
    assert_eq!(stage.ambients.len(), 2);
    assert_eq!(stage.backgrounds.style("night").ambient, ["rain"]);
}
