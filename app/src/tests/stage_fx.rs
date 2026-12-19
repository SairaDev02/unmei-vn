//! `fx` cues on the play surface (stage plugin spec §8, §10, §13, rules 15–16):
//! the `stage` and `sprite` effect kinds, the full-stage colour layer, the
//! reference stage's no-op, the untouched UI, the key press, skip, Reduce
//! motion and save/load cuts.

use super::*;

use std::collections::BTreeMap;
use std::time::Duration;

use bevy::ecs::system::RunSystemOnce;
use bevy::math::EulerRot;
use unmei_engine::stage::Stage;

use crate::core::{SkipState, StageLook};
use crate::menu::MenuView;
use crate::presentation::play::{StageFxCues, StageFxLayer};
use crate::settings::SettingsState;

fn positions_ron() -> &'static str {
    r#"positions: {
        "far_left": (x: -480.0, y: -120.0, scale: 1.0, layer: 0),
        "left": (x: -240.0, y: -120.0, scale: 1.0, layer: 0),
        "center": (x: 0.0, y: -120.0, scale: 1.0, layer: 0),
        "right": (x: 240.0, y: -120.0, scale: 1.0, layer: 0),
        "far_right": (x: 480.0, y: -120.0, scale: 1.0, layer: 0),
    },
    auto: (spacing: 240.0, y: -120.0, scale: 1.0, layer: 0),"#
}

fn stage_ron(effects: &str) -> String {
    format!(
        "(\n    format_version: 1,\n    {}\n    effects: {effects},\n)",
        positions_ron()
    )
}

fn shake_effect() -> &'static str {
    r#"{
        "shake": (
            kind: "stage",
            duration_ms: 400,
            easing: "linear",
            keyframes: [
                (x: 40.0, y: -20.0, scale: 1.2, rotation_deg: 10.0),
                (),
            ],
        ),
    }"#
}

fn flash_effect() -> &'static str {
    r#"{
        "flash": (
            kind: "stage",
            color: (r: 1.0, g: 1.0, b: 1.0, a: 0.8),
            duration_ms: 400,
            easing: "linear",
            keyframes: [(opacity: 0.0), ()],
        ),
    }"#
}

fn punch_effect() -> &'static str {
    r#"{
        "punch": (
            kind: "sprite",
            duration_ms: 400,
            easing: "linear",
            keyframes: [(x: 30.0, scale: 1.5), ()],
        ),
        "nudge": (
            kind: "stage",
            duration_ms: 5000,
            easing: "linear",
            keyframes: [(x: 8.0), ()],
        ),
    }"#
}

fn temp_pack_with(stage: Option<&str>, scene: &str) -> tempfile::TempDir {
    let dir = temp_pack();
    let root = dir.path().join("pack");
    std::fs::write(root.join("scenes/first_meeting.unmei"), scene).expect("the scene writes");
    if let Some(stage) = stage {
        std::fs::create_dir_all(root.join("stage")).expect("the stage folder");
        std::fs::write(root.join("stage/stage.ron"), stage).expect("the stage file writes");
    }
    dir
}

fn scene_with(effect: &str) -> String {
    format!(
        "bg school_gate\nsprite ace neutral\nsprite mira neutral\nNarrator: One.\nfx {effect}\nNarrator: Two.\nNarrator: Three.\n"
    )
}

fn scene_with_two_fx(effect: &str) -> String {
    format!(
        "bg school_gate\nsprite ace neutral\nsprite mira neutral\nNarrator: One.\nfx {effect}\nNarrator: Two.\nfx {effect}\nNarrator: Three.\n"
    )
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

fn preload_images(app: &mut App) {
    let paths = [
        "backgrounds/school_gate.png",
        "sprites/ace/neutral.png",
        "sprites/mira/neutral.png",
    ];
    let handles: Vec<Handle<Image>> = {
        let server = app.world().resource::<AssetServer>();
        paths.iter().map(|path| server.load(*path)).collect()
    };
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    for handle in handles {
        images
            .insert(&handle, test_image())
            .expect("the test image inserts");
    }
}

fn fx_app(dir: &tempfile::TempDir) -> App {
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
        .init_asset::<crate::presentation::stage::StageMaterial>()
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
        .run_system_once(crate::presentation::play::sync_stage_fx)
        .expect("the fx sync runs");
}

fn advance(app: &mut App, seconds: f32) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(seconds));
    sync(app);
}

fn running(app: &App) -> usize {
    app.world().resource::<StageFxCues>().running_count()
}

fn background(app: &mut App) -> Transform {
    let world = app.world_mut();
    let mut query =
        world.query_filtered::<&Transform, With<crate::presentation::play::BackgroundSprite>>();
    *query.iter(world).next().expect("the background is drawn")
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

fn layer(app: &mut App) -> Option<(Entity, Transform, f32)> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<(
        Entity,
        &Transform,
        &MeshMaterial2d<crate::presentation::stage::StageMaterial>,
    ), With<StageFxLayer>>();
    let (entity, transform, material) = query
        .iter(world)
        .next()
        .map(|(entity, transform, material)| (entity, *transform, material.0.id()))?;
    let alpha = world
        .resource::<Assets<crate::presentation::stage::StageMaterial>>()
        .get(material)
        .expect("the layer material")
        .tint
        .alpha();
    Some((entity, transform, alpha))
}

fn degree(transform: &Transform) -> f32 {
    transform.rotation.to_euler(EulerRot::XYZ).2.to_degrees()
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Poses {
    background: Transform,
    ace: Transform,
    mira: Transform,
}

fn poses(app: &mut App) -> Poses {
    Poses {
        background: background(app),
        ace: npc(app, "ace"),
        mira: npc(app, "mira"),
    }
}

fn close(left: f32, right: f32) -> bool {
    (left - right).abs() < 1e-3
}

#[test]
fn a_stage_effect_animates_the_whole_stage_and_ends_at_rest() {
    let dir = temp_pack_with(Some(&stage_ron(shake_effect())), &scene_with("shake"));
    let mut app = fx_app(&dir);
    sync(&mut app);
    let rest = poses(&mut app);
    assert_eq!(running(&app), 0);

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 1, "the cue started the stage effect");

    let bg = background(&mut app);
    assert!(
        close(bg.translation.x, rest.background.translation.x + 40.0),
        "{bg:?}"
    );
    assert!(
        close(bg.translation.y, rest.background.translation.y - 20.0),
        "{bg:?}"
    );
    assert!(close(bg.scale.x, rest.background.scale.x * 1.2), "{bg:?}");
    assert!(close(degree(&bg), 10.0), "{bg:?}");
    let ace = npc(&mut app, "ace");
    assert!(
        close(ace.translation.x, rest.ace.translation.x + 40.0),
        "{ace:?}"
    );
    assert!(
        close(ace.translation.y, rest.ace.translation.y - 20.0),
        "{ace:?}"
    );
    assert!(close(ace.scale.x, rest.ace.scale.x * 1.2), "{ace:?}");
    assert!(close(degree(&ace), 10.0), "{ace:?}");
    let mira = npc(&mut app, "mira");
    assert!(
        close(mira.translation.x, rest.mira.translation.x + 40.0),
        "{mira:?}"
    );

    advance(&mut app, 0.2);
    let bg = background(&mut app);
    assert!(
        close(bg.translation.x, rest.background.translation.x + 20.0),
        "{bg:?}"
    );
    assert!(
        close(bg.translation.y, rest.background.translation.y - 10.0),
        "{bg:?}"
    );
    assert!(close(bg.scale.x, rest.background.scale.x * 1.1), "{bg:?}");
    assert!(close(degree(&bg), 5.0), "{bg:?}");
    let ace = npc(&mut app, "ace");
    assert!(
        close(ace.translation.x, rest.ace.translation.x + 20.0),
        "{ace:?}"
    );
    assert!(
        close(ace.translation.y, rest.ace.translation.y - 10.0),
        "{ace:?}"
    );

    advance(&mut app, 0.2);
    assert_eq!(running(&app), 0, "the one-shot effect ends and cleans up");
    assert_eq!(poses(&mut app), rest);
    assert!(
        layer(&mut app).is_none(),
        "a plain stage effect spawns no layer"
    );
}

#[test]
fn a_colour_layer_stage_effect_flashes_the_full_stage_and_leaves_entities_still() {
    let dir = temp_pack_with(Some(&stage_ron(flash_effect())), &scene_with("flash"));
    let mut app = fx_app(&dir);
    sync(&mut app);
    let rest = poses(&mut app);
    assert!(layer(&mut app).is_none());

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 1);

    let (entity, transform, alpha) = layer(&mut app).expect("the colour layer is spawned");
    assert_eq!(
        (transform.translation.x, transform.translation.y),
        (0.0, 0.0)
    );
    assert!(
        transform.translation.z > rest.ace.translation.z.max(rest.mira.translation.z),
        "the colour layer draws above every sprite: {transform:?}"
    );
    assert_eq!(transform.scale, Vec3::new(1280.0, 720.0, 1.0));
    assert!(
        close(alpha, 0.8),
        "a * (1 - opacity 0) is the full colour alpha: {alpha}"
    );
    assert_eq!(poses(&mut app), rest, "the stage's own entities stay still");

    advance(&mut app, 0.2);
    let (same, _, alpha) = layer(&mut app).expect("the layer stays");
    assert_eq!(same, entity);
    assert!(
        close(alpha, 0.4),
        "halfway to rest the layer is half transparent: {alpha}"
    );
    assert_eq!(poses(&mut app), rest);

    advance(&mut app, 0.2);
    assert_eq!(running(&app), 0);
    assert!(layer(&mut app).is_none(), "the layer is despawned at rest");
    assert_eq!(poses(&mut app), rest);
}

#[test]
fn a_sprite_effect_animates_only_its_target_and_no_ops_when_absent() {
    let dir = temp_pack_with(Some(&stage_ron(punch_effect())), &scene_with("punch ace"));
    let mut app = fx_app(&dir);
    sync(&mut app);
    let rest = poses(&mut app);

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 1);
    let ace = npc(&mut app, "ace");
    assert!(
        close(ace.translation.x, rest.ace.translation.x + 30.0),
        "{ace:?}"
    );
    assert!(close(ace.scale.x, rest.ace.scale.x * 1.5), "{ace:?}");
    assert_eq!(background(&mut app), rest.background);
    assert_eq!(npc(&mut app, "mira"), rest.mira);

    advance(&mut app, 0.2);
    let ace = npc(&mut app, "ace");
    assert!(
        close(ace.translation.x, rest.ace.translation.x + 15.0),
        "{ace:?}"
    );
    assert!(close(ace.scale.x, rest.ace.scale.x * 1.25), "{ace:?}");

    advance(&mut app, 0.2);
    assert_eq!(running(&app), 0);
    assert_eq!(poses(&mut app), rest);

    let absent = temp_pack_with(Some(&stage_ron(punch_effect())), &scene_with("punch zed"));
    let mut app = fx_app(&absent);
    sync(&mut app);
    let rest = poses(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 0, "an absent sprite target is a no-op");
    assert_eq!(poses(&mut app), rest);
}

#[test]
fn fx_does_nothing_visible_under_the_reference_stage() {
    let dir = temp_pack_with(None, &scene_with("shake"));
    let mut app = fx_app(&dir);
    sync(&mut app);
    let rest = poses(&mut app);
    assert_eq!(
        app.world().resource::<StageLook>().0,
        Stage::reference(),
        "no stage folder means the reference stage"
    );

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 0);
    assert!(layer(&mut app).is_none());
    assert_eq!(poses(&mut app), rest);
    advance(&mut app, 0.2);
    assert_eq!(poses(&mut app), rest);
}

fn ui_snapshot(app: &mut App) -> BTreeMap<Entity, (Node, Option<Text>)> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<(Entity, &Node, Option<&Text>), With<Node>>();
    query
        .iter(world)
        .map(|(entity, node, text)| (entity, (node.clone(), text.cloned())))
        .collect()
}

#[test]
fn no_fx_moves_the_text_box_or_any_menu() {
    let dir = temp_pack_with(Some(&stage_ron(shake_effect())), &scene_with("shake"));
    let mut app = fx_app(&dir);
    sync(&mut app);
    render_dialogue(&mut app);
    let rest_ui = ui_snapshot(&mut app);
    assert!(rest_ui.len() > 5, "the play frame drew its nodes");
    let rest = poses(&mut app);

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 1);
    let moving = background(&mut app);
    assert!(
        close(moving.translation.x, rest.background.translation.x + 40.0),
        "the stage itself moved: {moving:?}"
    );
    assert_eq!(ui_snapshot(&mut app), rest_ui, "the UI nodes are unchanged");

    advance(&mut app, 0.2);
    assert_eq!(ui_snapshot(&mut app), rest_ui, "still unchanged mid-effect");
}

#[test]
fn a_key_press_finishes_every_running_fx_at_once() {
    let dir = temp_pack_with(Some(&stage_ron(shake_effect())), &scene_with("shake"));
    let mut app = fx_app(&dir);
    sync(&mut app);
    let rest = poses(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 1);
    let parked = wait(&app);

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_ne!(wait(&app), parked, "the press advances as today");
    assert_eq!(running(&app), 0, "the running fx finished at once");
    assert_eq!(poses(&mut app), rest);
}

#[test]
fn text_skip_cuts_running_fx_to_its_end() {
    let dir = temp_pack_with(Some(&stage_ron(shake_effect())), &scene_with("shake"));
    let mut app = fx_app(&dir);
    sync(&mut app);
    let rest = poses(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 1);
    let moved = background(&mut app);
    assert!(close(
        moved.translation.x,
        rest.background.translation.x + 40.0
    ));

    app.world_mut().resource_mut::<SkipState>().engage();
    sync(&mut app);
    assert_eq!(running(&app), 0);
    assert_eq!(poses(&mut app), rest);
}

#[test]
fn reduce_motion_cuts_running_fx_and_never_starts_a_new_one() {
    let dir = temp_pack_with(Some(&stage_ron(shake_effect())), &scene_with("shake"));
    let mut app = fx_app(&dir);
    sync(&mut app);
    let rest = poses(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 1);

    app.world_mut()
        .resource_mut::<SettingsState>()
        .toggle_reduce_motion();
    assert!(app.world().resource::<SettingsState>().reduce_motion());
    sync(&mut app);
    assert_eq!(running(&app), 0, "turning Reduce motion on cuts the effect");
    assert_eq!(poses(&mut app), rest);

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(
        running(&app),
        0,
        "a new cue cuts at once under Reduce motion"
    );
    assert_eq!(poses(&mut app), rest);
}

#[test]
fn a_load_and_the_title_drop_running_fx_without_replaying_them() {
    let dir = temp_pack_with(
        Some(&stage_ron(shake_effect())),
        &scene_with_two_fx("shake"),
    );
    let mut app = fx_app(&dir);
    sync(&mut app);
    let rest = poses(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 1);

    let save = {
        let runtime = app.world().resource::<Runtime>();
        SaveFile::capture(&runtime.runner, &runtime.staging)
    };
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
    assert_eq!(running(&app), 0, "a load replays no fx");
    assert_eq!(poses(&mut app), rest);

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 1, "the next scripted fx runs normally");
    {
        let mut menu = app.world_mut().resource_mut::<MenuState>();
        menu.open = true;
        menu.view = MenuView::Title;
    }
    sync(&mut app);
    assert_eq!(running(&app), 0, "the title drops every running fx");
    assert!(layer(&mut app).is_none());
    {
        let mut menu = app.world_mut().resource_mut::<MenuState>();
        menu.open = false;
        menu.view = MenuView::Slots;
    }
    sync(&mut app);
    assert_eq!(running(&app), 0, "returning to play draws the rest state");
    assert_eq!(poses(&mut app), rest);
}

#[test]
fn auto_advances_on_its_own_timing_while_an_fx_runs() {
    let dir = temp_pack_with(Some(&stage_ron(punch_effect())), &scene_with("nudge"));
    let mut app = fx_app(&dir);
    sync(&mut app);
    enable_auto(&mut app);
    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(running(&app), 1, "the 5 s stage effect is running");
    let parked = wait(&app);

    advance_time(&mut app, 1.9);
    sync(&mut app);
    tick_auto(&mut app);
    assert_eq!(wait(&app), parked, "1.9 s is short of the auto dwell");

    advance_time(&mut app, 0.2);
    sync(&mut app);
    assert_eq!(running(&app), 1, "the 5 s effect still runs at 2.1 s");
    tick_auto(&mut app);
    assert_ne!(
        wait(&app),
        parked,
        "auto advances at 2.0 s regardless of fx"
    );
}
