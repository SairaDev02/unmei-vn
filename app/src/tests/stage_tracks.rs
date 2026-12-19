use super::*;

use std::collections::HashMap;
use std::time::Duration;

use bevy::ecs::system::RunSystemOnce;
use bevy::math::EulerRot;
use unmei_engine::motion::{Easing, Keyframe};
use unmei_engine::runner::Wait;
use unmei_engine::stage::{Focus, MoveTrack, Placement, Positions, Stage, Track, Tracks};

use crate::core::{SkipState, StageLook};
use crate::menu::MenuView;
use crate::presentation::play::{
    request_replay, AppliedAudio, AppliedUi, AppliedVisuals, NpcSprite, StageTrackRequests,
};
use crate::settings::{Settings, SettingsState};

fn stage_with(tracks: Tracks) -> Stage {
    let reference = Stage::reference();
    Stage {
        background: reference.background,
        positions: reference.positions,
        auto: reference.auto,
        npcs: reference.npcs,
        backgrounds: reference.backgrounds,
        tracks,
        transitions: reference.transitions,
        focus: reference.focus,
        effects: reference.effects,
        looks: reference.looks,
        ambients: reference.ambients,
    }
}

fn keyframed(duration_ms: u32, easing: Easing, keyframes: Vec<Keyframe>) -> Track {
    Track {
        duration_ms,
        easing,
        keyframes,
    }
}

fn staging(
    background: Option<&str>,
    sprites: &[(&str, &str)],
    positions: &[(&str, &str)],
) -> StagingState {
    StagingState {
        background: background.map(str::to_string),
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

fn track_app(stage: Stage, staging: StagingState) -> App {
    let loaded = load_pack(&demo_pack_root()).expect("the demo pack loads");
    let root = demo_pack_root();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin {
            file_path: root.join("assets").to_string_lossy().into_owned(),
            ..default()
        })
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .init_asset::<crate::presentation::stage::StageMaterial>()
        .init_resource::<crate::presentation::stage::StageImages>()
        .init_asset::<bevy_kira_audio::AudioSource>()
        .insert_resource(Runtime {
            runner: ScriptRunner::new(loaded.pack),
            staging,
            pack_root: root.clone(),
            asset_root: root.join("assets"),
        })
        .init_resource::<MenuState>()
        .init_resource::<AppliedVisuals>()
        .init_resource::<AppliedAudio>()
        .init_resource::<AppliedUi>()
        .init_resource::<AssetWatch>()
        .init_resource::<StageTrackRequests>()
        .init_resource::<SkipState>()
        .insert_resource(SettingsState::new(root, Settings::default()))
        .insert_resource(StageLook(stage));
    preload_sprite_images(&mut app);
    app
}

fn play_control_app(stage: Stage) -> (App, tempfile::TempDir) {
    let dir = temp_pack();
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
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AssetWatch>()
        .insert_resource(RuntimeConfig::new(root, None).with_dev_mode(true))
        .add_plugins(RuntimeCorePlugin);
    app.update();
    preload_sprite_images(&mut app);
    enter_play(&mut app);
    app.world_mut().resource_mut::<StageLook>().0 = stage;
    (app, dir)
}

fn sync(app: &mut App) {
    app.world_mut()
        .run_system_once(crate::presentation::play::sync_staging_visuals)
        .expect("the staging sync runs");
}

fn advance(app: &mut App, seconds: f32) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(seconds));
    sync(app);
}

const TEST_IMAGE_SIDE: f32 = 16.0;

fn test_sprite_image() -> Image {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    Image::new(
        Extent3d {
            width: TEST_IMAGE_SIDE as u32,
            height: TEST_IMAGE_SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![255; (TEST_IMAGE_SIDE as usize) * (TEST_IMAGE_SIDE as usize) * 4],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn preload_sprite_images(app: &mut App) {
    let paths = [
        "sprites/ace/neutral.png",
        "sprites/ace/happy.png",
        "sprites/mira/neutral.png",
        "backgrounds/school_gate.png",
        "backgrounds/hall.png",
    ];
    let handles: Vec<Handle<Image>> = {
        let server = app.world().resource::<AssetServer>();
        paths.iter().map(|path| server.load(*path)).collect()
    };
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    for handle in handles {
        images
            .insert(&handle, test_sprite_image())
            .expect("the test image inserts");
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drawn {
    x: f32,
    y: f32,
    scale: f32,
    rotation_deg: f32,
    alpha: f32,
}

fn drawn(app: &mut App, npc_id: &str) -> Option<Drawn> {
    let row = {
        let world = app.world_mut();
        let mut query = world.query::<(
            &NpcSprite,
            &Transform,
            &MeshMaterial2d<crate::presentation::stage::StageMaterial>,
        )>();
        query
            .iter(world)
            .find(|(npc, ..)| npc.npc_id() == npc_id)
            .map(|(_, transform, material)| {
                (
                    transform.translation.x,
                    transform.translation.y,
                    transform.scale.x,
                    transform.rotation.to_euler(EulerRot::XYZ).2.to_degrees(),
                    material.0.id(),
                )
            })
    }?;
    let (x, y, scaled_side, rotation_deg, material_id) = row;
    let alpha = app
        .world()
        .resource::<Assets<crate::presentation::stage::StageMaterial>>()
        .get(material_id)
        .map_or(1.0, |material| material.tint.alpha());
    Some(Drawn {
        x,
        y,
        scale: scaled_side / TEST_IMAGE_SIDE,
        rotation_deg,
        alpha,
    })
}

fn sprite_count(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut query = world.query_filtered::<Entity, With<NpcSprite>>();
    query.iter(world).count()
}

fn background_count(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut query =
        world.query_filtered::<Entity, With<crate::presentation::play::BackgroundSprite>>();
    query.iter(world).count()
}

fn has_animation(app: &mut App, npc_id: &str) -> bool {
    let world = app.world_mut();
    let mut query = world.query::<&NpcSprite>();
    query
        .iter(world)
        .any(|npc| npc.npc_id() == npc_id && npc.is_animating())
}

fn appear_track() -> Track {
    keyframed(
        400,
        Easing::Linear,
        vec![
            Keyframe {
                opacity: 0.0,
                x: -40.0,
                y: 20.0,
                scale: 0.5,
                rotation_deg: 90.0,
            },
            Keyframe::REST,
        ],
    )
}

fn hide_track() -> Track {
    keyframed(
        400,
        Easing::Linear,
        vec![
            Keyframe::REST,
            Keyframe {
                opacity: 0.0,
                y: 30.0,
                ..Keyframe::REST
            },
        ],
    )
}

#[test]
fn an_appearing_sprite_plays_its_track_and_ends_at_rest() {
    let stage = stage_with(Tracks {
        appear: Some(appear_track()),
        hide: None,
        move_track: None,
    });
    let mut app = track_app(stage, staging(None, &[], &[]));
    sync(&mut app);

    app.world_mut()
        .resource_mut::<Runtime>()
        .staging
        .sprites
        .insert("ace".to_string(), "neutral".to_string());
    sync(&mut app);

    let start = Drawn {
        x: -40.0,
        y: -100.0,
        scale: 0.5,
        rotation_deg: 90.0,
        alpha: 0.0,
    };
    assert_eq!(drawn(&mut app, "ace"), Some(start));
    assert!(has_animation(&mut app, "ace"));

    advance(&mut app, 0.2);
    let half = drawn(&mut app, "ace").expect("ace is drawn");
    assert!((half.x - (-20.0)).abs() < 1e-4, "{half:?}");
    assert!((half.y - (-110.0)).abs() < 1e-4, "{half:?}");
    assert!((half.scale - 0.75).abs() < 1e-4, "{half:?}");
    assert!((half.rotation_deg - 45.0).abs() < 1e-3, "{half:?}");
    assert!((half.alpha - 0.5).abs() < 1e-4, "{half:?}");

    advance(&mut app, 0.2);
    assert_eq!(
        drawn(&mut app, "ace"),
        Some(Drawn {
            x: 0.0,
            y: -120.0,
            scale: 1.0,
            rotation_deg: 0.0,
            alpha: 1.0,
        })
    );
    assert!(!has_animation(&mut app, "ace"));
}

#[test]
fn a_hidden_sprite_plays_its_track_then_is_removed() {
    let stage = stage_with(Tracks {
        appear: None,
        hide: Some(hide_track()),
        move_track: None,
    });
    let mut app = track_app(
        stage,
        staging(Some("school_gate"), &[("ace", "neutral")], &[]),
    );
    sync(&mut app);
    assert_eq!(sprite_count(&mut app), 1);

    app.world_mut()
        .resource_mut::<Runtime>()
        .staging
        .sprites
        .clear();
    sync(&mut app);
    assert_eq!(sprite_count(&mut app), 1, "the sprite stays while hiding");
    assert!(has_animation(&mut app, "ace"));

    advance(&mut app, 0.2);
    let half = drawn(&mut app, "ace").expect("ace is still drawn");
    assert!((half.alpha - 0.5).abs() < 1e-4, "{half:?}");
    assert!((half.y - (-105.0)).abs() < 1e-4, "{half:?}");
    assert_eq!(background_count(&mut app), 1);

    advance(&mut app, 0.2);
    assert_eq!(sprite_count(&mut app), 0, "removed at the hide track's end");
    assert_eq!(background_count(&mut app), 1);
}

#[test]
fn hide_all_plays_each_sprites_hide_together_and_keeps_the_background() {
    let stage = stage_with(Tracks {
        appear: None,
        hide: Some(hide_track()),
        move_track: None,
    });
    let mut app = track_app(
        stage,
        staging(
            Some("school_gate"),
            &[("ace", "neutral"), ("mira", "neutral")],
            &[],
        ),
    );
    sync(&mut app);
    assert_eq!(sprite_count(&mut app), 2);

    app.world_mut()
        .resource_mut::<Runtime>()
        .staging
        .sprites
        .clear();
    sync(&mut app);
    assert_eq!(sprite_count(&mut app), 2);
    advance(&mut app, 0.2);
    for npc in ["ace", "mira"] {
        let pose = drawn(&mut app, npc).expect("both sprites are drawn");
        assert!((pose.alpha - 0.5).abs() < 1e-4, "{npc}: {pose:?}");
        assert!((pose.y - (-105.0)).abs() < 1e-4, "{npc}: {pose:?}");
    }
    advance(&mut app, 0.2);
    assert_eq!(sprite_count(&mut app), 0);
    assert_eq!(background_count(&mut app), 1);
}

#[test]
fn a_placed_sprite_moves_from_its_old_placement_to_the_new_one() {
    let stage = stage_with(Tracks {
        appear: None,
        hide: None,
        move_track: Some(MoveTrack {
            duration_ms: 400,
            easing: Easing::Linear,
        }),
    });
    let mut app = track_app(
        stage,
        staging(None, &[("ace", "neutral")], &[("ace", "left")]),
    );
    sync(&mut app);
    assert_eq!(
        drawn(&mut app, "ace").map(|pose| (pose.x, pose.y)),
        Some((-240.0, -120.0))
    );

    app.world_mut()
        .resource_mut::<Runtime>()
        .staging
        .sprite_positions
        .insert("ace".to_string(), "right".to_string());
    sync(&mut app);
    assert_eq!(drawn(&mut app, "ace").map(|pose| pose.x), Some(-240.0));
    assert!(has_animation(&mut app, "ace"));

    advance(&mut app, 0.2);
    assert_eq!(drawn(&mut app, "ace").map(|pose| pose.x), Some(0.0));
    advance(&mut app, 0.2);
    assert_eq!(
        drawn(&mut app, "ace").map(|pose| (pose.x, pose.y, pose.scale)),
        Some((240.0, -120.0, 1.0))
    );
    assert!(!has_animation(&mut app, "ace"));
}

#[test]
fn a_pose_change_swaps_instantly_without_a_move() {
    let stage = stage_with(Tracks {
        appear: None,
        hide: None,
        move_track: Some(MoveTrack {
            duration_ms: 400,
            easing: Easing::Linear,
        }),
    });
    let mut app = track_app(
        stage,
        staging(None, &[("ace", "neutral")], &[("ace", "left")]),
    );
    sync(&mut app);
    let before_entity = {
        let world = app.world_mut();
        let mut query = world.query::<(Entity, &NpcSprite)>();
        query
            .iter(world)
            .find(|(_, npc)| npc.npc_id() == "ace")
            .map(|(entity, _)| entity)
            .expect("ace is drawn")
    };
    let before_image = {
        let world = app.world_mut();
        let mut query = world.query::<(&NpcSprite, &crate::presentation::stage::StageQuad)>();
        query
            .iter(world)
            .find(|(npc, _)| npc.npc_id() == "ace")
            .map(|(_, quad)| quad.image.clone())
            .expect("ace has an image")
    };

    app.world_mut()
        .resource_mut::<Runtime>()
        .staging
        .sprites
        .insert("ace".to_string(), "happy".to_string());
    sync(&mut app);

    let (entity, npc, quad_image, texture, transform_xy) = {
        let world = app.world_mut();
        let mut query = world.query::<(
            Entity,
            &NpcSprite,
            &crate::presentation::stage::StageQuad,
            &MeshMaterial2d<crate::presentation::stage::StageMaterial>,
            &Transform,
        )>();
        let (found_entity, found_npc, image, material_id, found_xy) = query
            .iter(world)
            .find(|(_, npc, ..)| npc.npc_id() == "ace")
            .map(|(entity, npc, quad, material, transform)| {
                (
                    entity,
                    npc,
                    quad.image.clone(),
                    material.0.id(),
                    (transform.translation.x, transform.translation.y),
                )
            })
            .expect("ace stays drawn");
        let texture = world
            .resource::<Assets<crate::presentation::stage::StageMaterial>>()
            .get(material_id)
            .map(|material| material.texture.clone());
        (found_entity, found_npc, image, texture, found_xy)
    };
    assert_eq!(entity, before_entity, "the entity is not rebuilt");
    assert_eq!(npc.pose(), "happy");
    assert_eq!(
        npc.placement(),
        Placement {
            x: -240.0,
            y: -120.0,
            scale: 1.0,
            layer: 0,
            flip: false,
        }
    );
    assert_ne!(quad_image, before_image);
    assert_eq!(texture, Some(quad_image));
    assert_eq!(transform_xy, (-240.0, -120.0));
    assert!(!npc.is_animating());
}

#[test]
fn a_key_press_finishes_running_tracks_at_once_and_advances() {
    let stage = stage_with(Tracks {
        appear: Some(keyframed(
            2000,
            Easing::Linear,
            vec![
                Keyframe {
                    opacity: 0.0,
                    x: -30.0,
                    y: 0.0,
                    scale: 1.0,
                    rotation_deg: 0.0,
                },
                Keyframe::REST,
            ],
        )),
        hide: None,
        move_track: None,
    });
    let (mut app, _dir) = play_control_app(stage);
    sync(&mut app);

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_eq!(
        drawn(&mut app, "ace").map(|pose| pose.x),
        Some(-30.0),
        "the new line's sprite starts its appear track"
    );
    assert!(has_animation(&mut app, "ace"));
    let parked = wait(&app);
    assert!(parked.is_some());

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_ne!(wait(&app), parked, "the press advances as today");
    assert_eq!(
        drawn(&mut app, "ace").map(|pose| (pose.x, pose.alpha)),
        Some((0.0, 1.0)),
        "the running track finishes at rest at once"
    );
    assert!(!has_animation(&mut app, "ace"));
}

#[test]
fn auto_advances_on_its_own_timing_while_a_track_is_running() {
    let stage = stage_with(Tracks {
        appear: Some(keyframed(
            5000,
            Easing::Linear,
            vec![
                Keyframe {
                    opacity: 0.2,
                    ..Keyframe::REST
                },
                Keyframe::REST,
            ],
        )),
        hide: None,
        move_track: None,
    });
    let (mut app, _dir) = play_control_app(stage);
    sync(&mut app);
    enable_auto(&mut app);

    {
        let mut runtime = app.world_mut().resource_mut::<Runtime>();
        runtime
            .staging
            .sprites
            .insert("ace".to_string(), "neutral".to_string());
    }
    sync(&mut app);
    assert!(has_animation(&mut app, "ace"));
    let parked = wait(&app);

    advance_time(&mut app, 1.9);
    sync(&mut app);
    tick_auto(&mut app);
    assert_eq!(wait(&app), parked, "1.9 s is short of the auto dwell");

    advance_time(&mut app, 0.2);
    sync(&mut app);
    assert!(
        has_animation(&mut app, "ace"),
        "the 5 s appear track is still running at 2.1 s"
    );
    tick_auto(&mut app);
    assert_ne!(
        wait(&app),
        parked,
        "auto advances at 2.0 s regardless of the running track"
    );
    let pose = drawn(&mut app, "ace").expect("ace is still drawn");
    assert!(
        pose.alpha < 1.0,
        "auto does not finish the running track: {pose:?}"
    );
}

#[test]
fn skip_cuts_every_running_track_to_its_end() {
    let stage = stage_with(Tracks {
        appear: Some(appear_track()),
        hide: Some(hide_track()),
        move_track: None,
    });
    let mut app = track_app(stage, staging(Some("school_gate"), &[], &[]));
    sync(&mut app);
    {
        let mut runtime = app.world_mut().resource_mut::<Runtime>();
        runtime
            .staging
            .sprites
            .insert("ace".to_string(), "neutral".to_string());
    }
    sync(&mut app);
    assert!(has_animation(&mut app, "ace"));

    app.world_mut().resource_mut::<SkipState>().engage();
    sync(&mut app);
    assert_eq!(
        drawn(&mut app, "ace").map(|pose| pose.x),
        Some(0.0),
        "the appear track cuts to its end"
    );
    assert!(!has_animation(&mut app, "ace"));

    app.world_mut()
        .resource_mut::<Runtime>()
        .staging
        .sprites
        .clear();
    sync(&mut app);
    assert_eq!(sprite_count(&mut app), 0, "the hide track cuts to its end");

    app.world_mut()
        .resource_mut::<Runtime>()
        .staging
        .sprites
        .insert("mira".to_string(), "neutral".to_string());
    sync(&mut app);
    assert_eq!(sprite_count(&mut app), 1);
    assert!(!has_animation(&mut app, "mira"));
}

#[test]
fn reduce_motion_cuts_existing_and_new_tracks() {
    let stage = stage_with(Tracks {
        appear: Some(appear_track()),
        hide: Some(hide_track()),
        move_track: None,
    });
    let mut app = track_app(stage, staging(None, &[], &[]));
    sync(&mut app);
    app.world_mut()
        .resource_mut::<SettingsState>()
        .toggle_reduce_motion();

    {
        let mut runtime = app.world_mut().resource_mut::<Runtime>();
        runtime
            .staging
            .sprites
            .insert("ace".to_string(), "neutral".to_string());
    }
    sync(&mut app);
    assert_eq!(drawn(&mut app, "ace").map(|pose| pose.x), Some(0.0));
    assert!(!has_animation(&mut app, "ace"), "a new track cuts at once");

    app.world_mut()
        .resource_mut::<SettingsState>()
        .toggle_reduce_motion();
    app.world_mut()
        .resource_mut::<Runtime>()
        .staging
        .sprites
        .remove("ace");
    sync(&mut app);
    assert_eq!(sprite_count(&mut app), 1, "the hide track runs normally");
    assert!(has_animation(&mut app, "ace"));

    app.world_mut()
        .resource_mut::<SettingsState>()
        .toggle_reduce_motion();
    sync(&mut app);
    assert_eq!(
        sprite_count(&mut app),
        0,
        "turning Reduce motion on cuts the hide track to its end"
    );
}

#[test]
fn a_load_and_a_title_rebuild_show_end_states_without_replaying_tracks() {
    let stage = stage_with(Tracks {
        appear: Some(appear_track()),
        hide: Some(hide_track()),
        move_track: Some(MoveTrack {
            duration_ms: 400,
            easing: Easing::Linear,
        }),
    });
    let mut app = track_app(stage, staging(None, &[], &[]));
    sync(&mut app);
    {
        let mut runtime = app.world_mut().resource_mut::<Runtime>();
        runtime
            .staging
            .sprites
            .insert("ace".to_string(), "neutral".to_string());
    }
    sync(&mut app);
    assert!(has_animation(&mut app, "ace"));

    {
        let mut runtime = app.world_mut().resource_mut::<Runtime>();
        runtime.staging = staging(
            Some("school_gate"),
            &[("ace", "neutral")],
            &[("ace", "right")],
        );
    }
    app.world_mut()
        .run_system_once(
            |mut audio: ResMut<AppliedAudio>,
             mut visuals: ResMut<AppliedVisuals>,
             mut ui: ResMut<AppliedUi>| {
                request_replay(&mut audio, &mut visuals, &mut ui);
            },
        )
        .expect("the replay request runs");
    sync(&mut app);
    assert_eq!(
        drawn(&mut app, "ace"),
        Some(Drawn {
            x: 240.0,
            y: -120.0,
            scale: 1.0,
            rotation_deg: 0.0,
            alpha: 1.0,
        })
    );
    assert!(!has_animation(&mut app, "ace"), "a load replays no track");

    {
        let mut menu = app.world_mut().resource_mut::<MenuState>();
        menu.open = true;
        menu.view = MenuView::Title;
    }
    sync(&mut app);
    assert_eq!(sprite_count(&mut app), 0, "the title hides stage sprites");

    {
        let mut menu = app.world_mut().resource_mut::<MenuState>();
        menu.open = false;
        menu.view = MenuView::Slots;
    }
    sync(&mut app);
    assert_eq!(sprite_count(&mut app), 1);
    assert!(
        !has_animation(&mut app, "ace"),
        "returning to play draws the end state without a new appear track"
    );
}

#[test]
fn track_pose_composes_with_focus_treatment_and_placement_flip_on_material_quads() {
    let mut placements = [Placement {
        x: 0.0,
        y: -120.0,
        scale: 1.0,
        layer: 0,
        flip: false,
    }; 5];
    placements[2] = Placement {
        x: 120.0,
        y: -140.0,
        scale: 1.0,
        layer: 1,
        flip: true,
    };
    let stage = Stage {
        positions: Positions::new(placements),
        focus: Some(Focus {
            brightness: 0.5,
            saturation: 0.25,
        }),
        tracks: Tracks {
            appear: Some(appear_track()),
            hide: None,
            move_track: None,
        },
        ..Stage::reference()
    };
    let mut app = track_app(stage, staging(None, &[], &[]));
    sync(&mut app);
    {
        let mut runtime = app.world_mut().resource_mut::<Runtime>();
        runtime
            .runner
            .restore_position(
                "first_meeting".to_string(),
                1,
                HashMap::new(),
                Some(Wait::Say {
                    speaker: "Ace".to_string(),
                    text: "a line".to_string(),
                }),
            )
            .expect("the demo pack has its entry scene");
        runtime
            .staging
            .sprites
            .insert("ace".to_string(), "neutral".to_string());
        runtime
            .staging
            .sprites
            .insert("mira".to_string(), "neutral".to_string());
        runtime
            .staging
            .sprite_positions
            .insert("ace".to_string(), "center".to_string());
        runtime
            .staging
            .sprite_positions
            .insert("mira".to_string(), "center".to_string());
    }
    sync(&mut app);

    let spoke = drawn(&mut app, "ace").expect("ace is drawn");
    assert_eq!(
        spoke,
        Drawn {
            x: 80.0,
            y: -120.0,
            scale: 0.5,
            rotation_deg: 90.0,
            alpha: 0.0,
        }
    );
    let other = drawn(&mut app, "mira").expect("mira is drawn");
    assert_eq!(
        other,
        Drawn {
            x: 80.0,
            y: -120.0,
            scale: 0.5,
            rotation_deg: 90.0,
            alpha: 0.0,
        }
    );

    let material = |app: &mut App, npc_id: &str| -> (bool, f32, f32, f32) {
        let world = app.world_mut();
        let mut query = world.query::<(
            &NpcSprite,
            &crate::presentation::stage::StageQuad,
            &MeshMaterial2d<crate::presentation::stage::StageMaterial>,
        )>();
        let (flip, id) = query
            .iter(world)
            .find(|(npc, ..)| npc.npc_id() == npc_id)
            .map(|(_, quad, material)| {
                let flip = match quad.kind {
                    crate::presentation::stage::QuadKind::Sprite { flip, .. } => flip,
                    _ => panic!("sprite quad"),
                };
                (flip, material.0.id())
            })
            .expect("sprite drawn");
        let drawn = world
            .resource::<Assets<crate::presentation::stage::StageMaterial>>()
            .get(id)
            .expect("sprite material");
        (flip, drawn.brightness, drawn.saturation, drawn.tint.alpha())
    };
    assert_eq!(material(&mut app, "ace"), (true, 1.0, 1.0, 0.0));
    assert_eq!(material(&mut app, "mira"), (true, 0.5, 0.25, 0.0));

    advance(&mut app, 0.2);
    let other = drawn(&mut app, "mira").expect("mira is drawn");
    assert!((other.x - 100.0).abs() < 1e-4, "{other:?}");
    assert!((other.y - (-130.0)).abs() < 1e-4, "{other:?}");
    assert!((other.scale - 0.75).abs() < 1e-4, "{other:?}");
    assert!((other.rotation_deg - 45.0).abs() < 1e-3, "{other:?}");
    assert!((other.alpha - 0.5).abs() < 1e-4, "{other:?}");
    assert_eq!(material(&mut app, "mira"), (true, 0.5, 0.25, 0.5));
}

const POSITIONS_AND_AUTO: &str = r#"
    positions: {
        "far_left": (x: -480.0, y: -120.0, scale: 1.0, layer: 0),
        "left": (x: -240.0, y: -120.0, scale: 1.0, layer: 0),
        "center": (x: 0.0, y: -120.0, scale: 1.0, layer: 0),
        "right": (x: 240.0, y: -120.0, scale: 1.0, layer: 0),
        "far_right": (x: 480.0, y: -120.0, scale: 1.0, layer: 0),
    },
    auto: (spacing: 240.0, y: -120.0, scale: 1.0, layer: 0),
"#;

fn stage_from_body(body: &str) -> Stage {
    let text = format!("(\n    format_version: 1,\n{POSITIONS_AND_AUTO}\n{body}\n)\n");
    let outcome = unmei_engine::stage::load_from(&unmei_engine::stage::MemorySource::from_text(
        &unmei_engine::stage::FOLDER,
        &[("stage.ron", text.as_str())],
    ));
    assert!(
        outcome.findings().is_empty(),
        "the test stage loads: {:?}",
        outcome.findings()
    );
    outcome.stage().expect("the stage loads").clone()
}

const FADE_TRANSITION: &str = r#"
    transitions: {
        "fade": (
            from: (duration_ms: 400, easing: "linear", keyframes: [(opacity: 1.0), (opacity: 0.0)]),
            to: (duration_ms: 400, easing: "linear", keyframes: [(opacity: 0.0), (opacity: 1.0)]),
        ),
        "slide": (
            from: (duration_ms: 400, easing: "linear", keyframes: [(opacity: 1.0, x: 0.0), (opacity: 0.0, x: -100.0)]),
            to: (duration_ms: 400, easing: "linear", keyframes: [(opacity: 0.0, x: 100.0), (opacity: 1.0, x: 0.0)]),
        ),
    },
    default_transition: "fade",
"#;

fn fade_stage() -> Stage {
    stage_from_body(FADE_TRANSITION)
}

fn transition_app(stage: Stage, staging: StagingState) -> App {
    let loaded = load_pack(&demo_pack_root()).expect("the demo pack loads");
    let root = demo_pack_root();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin {
            file_path: root.join("assets").to_string_lossy().into_owned(),
            ..default()
        })
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .init_asset::<crate::presentation::stage::StageMaterial>()
        .init_resource::<crate::presentation::stage::StageImages>()
        .init_asset::<bevy_kira_audio::AudioSource>()
        .insert_resource(Runtime {
            runner: ScriptRunner::new(loaded.pack),
            staging,
            pack_root: root.clone(),
            asset_root: root.join("assets"),
        })
        .init_resource::<MenuState>()
        .init_resource::<AppliedVisuals>()
        .init_resource::<AppliedAudio>()
        .init_resource::<AppliedUi>()
        .init_resource::<AssetWatch>()
        .init_resource::<StageTrackRequests>()
        .init_resource::<SkipState>()
        .init_resource::<crate::presentation::play::BackgroundCue>()
        .insert_resource(SettingsState::new(root, Settings::default()))
        .insert_resource(StageLook(stage));
    preload_sprite_images(&mut app);
    app
}

fn change_background(app: &mut App, id: &str, transition: Option<&str>) {
    let command = unmei_engine::runner::StageCommand::Bg {
        id: id.to_string(),
        transition: transition.map(str::to_string),
    };
    app.world_mut()
        .run_system_once(
            move |mut runtime: ResMut<Runtime>,
                  mut cue: ResMut<crate::presentation::play::BackgroundCue>,
                  stage: Option<Res<StageLook>>| {
                let reference = Stage::reference();
                let stage = stage.as_deref().map_or(&reference, |look| &look.0);
                crate::core::apply_staged(
                    &mut runtime,
                    stage,
                    &mut cue,
                    None,
                    std::slice::from_ref(&command),
                );
            },
        )
        .expect("the staged background applies");
}

#[derive(Clone, Debug, PartialEq)]
struct DrawnBackground {
    image: AssetId<Image>,
    fit: unmei_engine::stage::Fit,
    alpha: f32,
    x: f32,
    y: f32,
    brightness: f32,
    vignette: Option<f32>,
}

fn backgrounds_shown(app: &mut App) -> Vec<DrawnBackground> {
    let rows = {
        let world = app.world_mut();
        let mut query = world.query_filtered::<(
            Entity,
            &Transform,
            &crate::presentation::stage::StageQuad,
            &MeshMaterial2d<crate::presentation::stage::StageMaterial>,
        ), With<crate::presentation::play::BackgroundSprite>>();
        query
            .iter(world)
            .map(|(entity, transform, quad, material)| {
                let fit = match quad.kind {
                    crate::presentation::stage::QuadKind::Background { fit, .. } => fit,
                    crate::presentation::stage::QuadKind::Sprite { .. } => {
                        panic!("a background quad")
                    }
                };
                (
                    entity,
                    quad.image.id(),
                    fit,
                    transform.translation.x,
                    transform.translation.y,
                    material.0.id(),
                )
            })
            .collect::<Vec<_>>()
    };
    let vignettes = {
        let world = app.world_mut();
        let mut query = world.query::<(
            &ChildOf,
            &MeshMaterial2d<crate::presentation::stage::StageMaterial>,
        )>();
        query
            .iter(world)
            .map(|(child, material)| (child.parent(), material.0.id()))
            .collect::<Vec<_>>()
    };
    let world = app.world_mut();
    let materials = world.resource::<Assets<crate::presentation::stage::StageMaterial>>();
    rows.into_iter()
        .map(|(entity, image, fit, x, y, material_id)| {
            let material = materials.get(material_id).expect("the background material");
            let vignette = vignettes
                .iter()
                .find(|(parent, _)| *parent == entity)
                .map(|(_, id)| {
                    materials
                        .get(*id)
                        .expect("the vignette material")
                        .tint
                        .alpha()
                });
            DrawnBackground {
                image,
                fit,
                alpha: material.tint.alpha(),
                x,
                y,
                brightness: material.brightness,
                vignette,
            }
        })
        .collect()
}

fn split_transition(
    shown: &[DrawnBackground],
    old: AssetId<Image>,
) -> (&DrawnBackground, &DrawnBackground) {
    let outgoing = shown
        .iter()
        .find(|bg| bg.image == old)
        .unwrap_or_else(|| panic!("the old quad: {shown:?}"));
    let incoming = shown
        .iter()
        .find(|bg| bg.image != old)
        .unwrap_or_else(|| panic!("the new quad: {shown:?}"));
    (outgoing, incoming)
}

fn two_background_staging() -> StagingState {
    staging(Some("school_gate"), &[], &[])
}

#[test]
fn the_default_transition_plays_and_the_old_background_is_removed_at_its_end() {
    let stage = stage_from_body(&format!(
        "{FADE_TRANSITION}\n    backgrounds: {{\n        \"school_gate\": (fit: \"cover\", vignette: 0.5, brightness: 0.8),\n        \"hall\": (fit: \"contain\", vignette: 1.0, brightness: 0.6),\n    }},"
    ));
    let mut app = transition_app(stage, two_background_staging());
    sync(&mut app);
    let steady = backgrounds_shown(&mut app);
    assert_eq!(steady.len(), 1);
    assert_eq!(steady[0].alpha, 1.0);
    let gate_image = steady[0].image;
    assert_eq!(steady[0].fit, unmei_engine::stage::Fit::Cover);

    change_background(&mut app, "hall", None);
    sync(&mut app);
    let started = backgrounds_shown(&mut app);
    assert_eq!(started.len(), 2, "the old quad stays during the transition");
    let (old, new) = split_transition(&started, gate_image);
    let hall_image = new.image;
    assert_eq!(old.alpha, 1.0);
    assert_eq!(new.alpha, 0.0);
    assert_eq!(old.fit, unmei_engine::stage::Fit::Cover);
    assert_eq!(new.fit, unmei_engine::stage::Fit::Contain);
    assert_eq!(old.brightness, 0.8);
    assert_eq!(new.brightness, 0.6);
    assert_eq!(old.vignette, Some(0.5));
    assert_eq!(new.vignette, Some(0.0));

    advance(&mut app, 0.2);
    let middle = backgrounds_shown(&mut app);
    assert_eq!(middle.len(), 2);
    let (old, new) = split_transition(&middle, gate_image);
    assert!((old.alpha - 0.5).abs() < 1e-4, "{old:?}");
    assert!((new.alpha - 0.5).abs() < 1e-4, "{new:?}");
    assert!((old.vignette.unwrap() - 0.25).abs() < 1e-4, "{old:?}");
    assert!((new.vignette.unwrap() - 0.5).abs() < 1e-4, "{new:?}");

    advance(&mut app, 0.2);
    let ended = backgrounds_shown(&mut app);
    assert_eq!(
        ended.len(),
        1,
        "the old background quad is removed at the end"
    );
    assert_eq!(ended[0].image, hall_image);
    assert!((ended[0].alpha - 1.0).abs() < 1e-4, "{ended:?}");
    assert_eq!(ended[0].fit, unmei_engine::stage::Fit::Contain);
    assert!((ended[0].vignette.unwrap() - 1.0).abs() < 1e-4, "{ended:?}");
}

#[test]
fn a_with_name_picks_that_transition_over_the_default() {
    let mut app = transition_app(fade_stage(), two_background_staging());
    sync(&mut app);
    let gate_image = backgrounds_shown(&mut app)[0].image;

    change_background(&mut app, "hall", Some("slide"));
    sync(&mut app);
    let started = backgrounds_shown(&mut app);
    let (old, new) = split_transition(&started, gate_image);
    let hall_image = new.image;
    assert_eq!((old.x, old.alpha), (0.0, 1.0));
    assert_eq!((new.x, new.alpha), (100.0, 0.0));

    advance(&mut app, 0.2);
    let middle = backgrounds_shown(&mut app);
    let (old, new) = split_transition(&middle, gate_image);
    assert!((old.x - (-50.0)).abs() < 1e-4, "{old:?}");
    assert!((old.alpha - 0.5).abs() < 1e-4, "{old:?}");
    assert!((new.x - 50.0).abs() < 1e-4, "{new:?}");
    assert!((new.alpha - 0.5).abs() < 1e-4, "{new:?}");

    advance(&mut app, 0.2);
    let ended = backgrounds_shown(&mut app);
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].image, hall_image);
    assert_eq!((ended[0].x, ended[0].alpha), (0.0, 1.0));
}

#[test]
fn an_unknown_transition_name_cuts_the_background_instantly() {
    let mut app = transition_app(fade_stage(), two_background_staging());
    sync(&mut app);
    let gate_image = backgrounds_shown(&mut app)[0].image;

    change_background(&mut app, "hall", Some("nope"));
    sync(&mut app);
    let shown = backgrounds_shown(&mut app);
    assert_eq!(
        shown.len(),
        1,
        "an unknown name cuts like the reference stage"
    );
    assert_ne!(shown[0].image, gate_image);
    assert_eq!(shown[0].alpha, 1.0);
}

#[test]
fn the_reference_stage_cuts_every_background_change() {
    let mut app = transition_app(Stage::reference(), two_background_staging());
    sync(&mut app);
    let gate_image = backgrounds_shown(&mut app)[0].image;

    change_background(&mut app, "hall", None);
    sync(&mut app);
    let shown = backgrounds_shown(&mut app);
    assert_eq!(shown.len(), 1);
    assert_ne!(shown[0].image, gate_image);
    assert_eq!(shown[0].alpha, 1.0);
    let hall_image = shown[0].image;

    change_background(&mut app, "school_gate", Some("fade"));
    sync(&mut app);
    let shown = backgrounds_shown(&mut app);
    assert_eq!(shown.len(), 1);
    assert_ne!(shown[0].image, hall_image);
    assert_eq!(shown[0].alpha, 1.0);
}

#[test]
fn reduce_motion_cuts_a_background_transition_to_its_end() {
    let mut app = transition_app(fade_stage(), two_background_staging());
    sync(&mut app);
    let gate_image = backgrounds_shown(&mut app)[0].image;
    app.world_mut()
        .resource_mut::<SettingsState>()
        .toggle_reduce_motion();

    change_background(&mut app, "hall", None);
    sync(&mut app);
    let shown = backgrounds_shown(&mut app);
    assert_eq!(shown.len(), 1, "Reduce motion starts no transition");
    assert_ne!(shown[0].image, gate_image);
    assert_eq!(shown[0].alpha, 1.0);

    app.world_mut()
        .resource_mut::<SettingsState>()
        .toggle_reduce_motion();
    change_background(&mut app, "school_gate", None);
    sync(&mut app);
    assert_eq!(backgrounds_shown(&mut app).len(), 2, "the transition runs");

    app.world_mut()
        .resource_mut::<SettingsState>()
        .toggle_reduce_motion();
    sync(&mut app);
    let cut = backgrounds_shown(&mut app);
    assert_eq!(cut.len(), 1, "turning Reduce motion on cuts to the end");
    assert_eq!(cut[0].alpha, 1.0);
}

#[test]
fn skip_cuts_a_running_background_transition_to_its_end() {
    let mut app = transition_app(fade_stage(), two_background_staging());
    sync(&mut app);
    let gate_image = backgrounds_shown(&mut app)[0].image;

    change_background(&mut app, "hall", None);
    sync(&mut app);
    advance(&mut app, 0.1);
    assert_eq!(backgrounds_shown(&mut app).len(), 2);

    app.world_mut().resource_mut::<SkipState>().engage();
    sync(&mut app);
    let cut = backgrounds_shown(&mut app);
    assert_eq!(cut.len(), 1);
    assert_ne!(cut[0].image, gate_image);
    assert_eq!(cut[0].alpha, 1.0);
}

#[test]
fn a_load_and_a_title_rebuild_show_the_new_background_without_replaying_the_transition() {
    let mut app = transition_app(fade_stage(), two_background_staging());
    sync(&mut app);
    let gate_image = backgrounds_shown(&mut app)[0].image;

    change_background(&mut app, "hall", None);
    sync(&mut app);
    advance(&mut app, 0.2);
    let running = backgrounds_shown(&mut app);
    assert_eq!(running.len(), 2);
    let (_, new) = split_transition(&running, gate_image);
    let hall_image = new.image;

    app.world_mut()
        .run_system_once(
            |mut audio: ResMut<AppliedAudio>,
             mut visuals: ResMut<AppliedVisuals>,
             mut ui: ResMut<AppliedUi>| {
                request_replay(&mut audio, &mut visuals, &mut ui);
            },
        )
        .expect("the replay request runs");
    sync(&mut app);
    let loaded = backgrounds_shown(&mut app);
    assert_eq!(loaded.len(), 1, "a load shows the end state");
    assert_eq!((loaded[0].image, loaded[0].alpha), (hall_image, 1.0));
    advance(&mut app, 0.2);
    assert_eq!(backgrounds_shown(&mut app)[0].alpha, 1.0);

    {
        let mut menu = app.world_mut().resource_mut::<MenuState>();
        menu.open = true;
        menu.view = MenuView::Title;
    }
    sync(&mut app);
    assert_eq!(
        backgrounds_shown(&mut app).len(),
        0,
        "the title hides the world"
    );
    {
        let mut menu = app.world_mut().resource_mut::<MenuState>();
        menu.open = false;
        menu.view = MenuView::Slots;
    }
    sync(&mut app);
    let rebuilt = backgrounds_shown(&mut app);
    assert_eq!(rebuilt.len(), 1, "returning to play draws the end state");
    assert_eq!((rebuilt[0].image, rebuilt[0].alpha), (hall_image, 1.0));
    advance(&mut app, 0.2);
    assert_eq!(
        backgrounds_shown(&mut app)[0].alpha,
        1.0,
        "no transition replays on a rebuild"
    );
}

const TRANSITION_SCRIPT: &str = "bg school_gate\nNarrator: First line.\nbg hall with fade\nNarrator: Second line.\nNarrator: Third line.\n";

fn transition_script_app(stage: Stage) -> (App, tempfile::TempDir) {
    let dir = temp_pack();
    let root = dir.path().join("pack");
    std::fs::write(root.join("scenes/first_meeting.unmei"), TRANSITION_SCRIPT).unwrap();
    std::fs::copy(
        root.join("assets/backgrounds/school_gate.png"),
        root.join("assets/backgrounds/hall.png"),
    )
    .unwrap();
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
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AssetWatch>()
        .insert_resource(RuntimeConfig::new(root, None).with_dev_mode(true))
        .add_plugins(RuntimeCorePlugin);
    app.update();
    preload_sprite_images(&mut app);
    enter_play(&mut app);
    app.world_mut().resource_mut::<StageLook>().0 = stage;
    (app, dir)
}

#[test]
fn a_key_press_finishes_a_background_transition_at_once_and_advances() {
    let (mut app, _dir) = transition_script_app(fade_stage());
    sync(&mut app);
    let parked = wait(&app);
    assert!(matches!(parked, Some(Wait::Say { .. })));
    let gate_image = backgrounds_shown(&mut app)[0].image;

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    let started = backgrounds_shown(&mut app);
    assert_eq!(
        started.len(),
        2,
        "the script's `bg hall with fade` starts the transition"
    );
    let (old, new) = split_transition(&started, gate_image);
    let hall_image = new.image;
    assert_eq!(old.alpha, 1.0);
    assert_eq!(new.alpha, 0.0);

    press_and_update(&mut app, KeyCode::Space);
    sync(&mut app);
    assert_ne!(wait(&app), parked, "the press advances as today");
    let cut = backgrounds_shown(&mut app);
    assert_eq!(cut.len(), 1, "the press finishes the transition at once");
    assert_eq!((cut[0].image, cut[0].alpha), (hall_image, 1.0));
}
