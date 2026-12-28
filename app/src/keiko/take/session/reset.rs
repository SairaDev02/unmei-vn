//! The world, resource and entity reset between cases in one player start.

use std::any::type_name;
use std::collections::BTreeSet;
use std::sync::Arc;

use bevy::ecs::observer::Observer;
use bevy::ecs::system::RunSystemOnce;
use bevy::ecs::world::FromWorld;
use bevy::input::keyboard::Key;
use bevy::picking::pointer::PointerId;
use bevy::prelude::*;
use bevy::time::{Fixed, Real, TimeUpdateStrategy, Virtual};
use bevy_kira_audio::AudioChannel;

use crate::core::PackPlugin;
use crate::keiko::assets::{AssetFaults, SharedAssetFaults};
use crate::keiko::sandbox::Sandbox;
use crate::keiko::take::request::TakeRequest;
use crate::menu::MenuState;
use crate::presentation::assets::AssetWatch;
use crate::presentation::play::{
    AppliedAudio, AppliedUi, AppliedVisuals, AppliedVolume, BackgroundCue, Bgm,
    InterfaceSoundRequests, InterfaceSounds, InterfaceVoices, PlayFrame, Sfx, StageFxCues,
    StageFxLayer, StagePositionsPreview, StageTrackRequests, TextReveal,
};
use crate::presentation::render::tree::SurfaceTrees;
use crate::presentation::render::UiLook;
use crate::presentation::settings_view::SettingsDrag;
use crate::presentation::MenuBuilt;
use crate::read_log::ReadLogState;
use crate::settings::{SettingsState, StartupSettings};
use crate::Runtime;

use super::LiveApp;
use crate::keiko::render::Rendered;

/// What the reset does with one resource type, or why it leaves it alone.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the completeness test reads it")
)]
enum Fate {
    Act(fn(&mut World)),
    Keep(&'static str),
}

/// The resource types one rule covers. `Under` covers every type below its
/// path prefixes that names no workspace crate, so player state is always
/// listed by its own type.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the completeness test reads it")
)]
enum Names {
    Type(fn() -> &'static str),
    Path(&'static [&'static str]),
    Under(&'static [&'static str]),
}

/// One row of [`RESOURCES`]: a resource type the reset acts on, or keeps on
/// purpose with the reason.
struct Rule {
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the completeness test reads it")
    )]
    names: Names,
    fate: Fate,
}

impl Rule {
    const fn reset<R: Resource + FromWorld>() -> Self {
        Self {
            names: Names::Type(type_name::<R>),
            fate: Fate::Act(reset_resource::<R>),
        }
    }

    const fn reset_if_present<R: Resource + FromWorld>() -> Self {
        Self {
            names: Names::Type(type_name::<R>),
            fate: Fate::Act(reset_if_present::<R>),
        }
    }

    const fn remove<R: Resource>() -> Self {
        Self {
            names: Names::Type(type_name::<R>),
            fate: Fate::Act(remove_resource::<R>),
        }
    }

    const fn keep<R: Resource>(why: &'static str) -> Self {
        Self {
            names: Names::Type(type_name::<R>),
            fate: Fate::Keep(why),
        }
    }

    const fn keep_path(paths: &'static [&'static str], why: &'static str) -> Self {
        Self {
            names: Names::Path(paths),
            fate: Fate::Keep(why),
        }
    }

    const fn keep_under(prefixes: &'static [&'static str], why: &'static str) -> Self {
        Self {
            names: Names::Under(prefixes),
            fate: Fate::Keep(why),
        }
    }
}

/// Every resource a player start holds, in the order the reset acts on them.
/// A type a player start holds that no row covers fails
/// `every_resource_and_entity_kind_in_a_player_start_is_listed`.
const RESOURCES: &[Rule] = &[
    Rule::reset::<crate::failure::Notice>(),
    Rule::reset::<crate::failure::DefensiveHold>(),
    Rule::reset::<crate::failure::TapLog>(),
    Rule::reset::<crate::core::PendingDecision>(),
    Rule::reset::<crate::core::HeldDecision>(),
    Rule::reset::<crate::core::PendingKeyCheck>(),
    Rule::reset::<crate::core::AutoDwell>(),
    Rule::reset::<crate::core::SkipState>(),
    Rule::reset::<MenuState>(),
    Rule::reset::<MenuBuilt>(),
    Rule::reset::<crate::interface::InterfaceFrame>(),
    Rule::reset::<Messages<crate::InterfaceEvent>>(),
    Rule::reset::<Messages<crate::VoiceBlip>>(),
    Rule::reset_if_present::<InterfaceSoundRequests>(),
    Rule::reset::<InterfaceVoices>(),
    Rule::reset::<ReadLogState>(),
    Rule::reset::<crate::backlog::BacklogState>(),
    Rule::reset::<crate::slots::PendingAutosave>(),
    Rule::reset::<crate::input::ChoicePresses>(),
    Rule::reset::<crate::input::InputOwnership>(),
    Rule::reset::<crate::credentials::CredentialsState>(),
    Rule::reset::<crate::credentials::CopyPathLabel>(),
    Rule::reset::<crate::credentials::ClipboardPort>(),
    Rule::reset::<crate::core::DecisionFactory>(),
    Rule::reset::<crate::core::KeyCheckChannel>(),
    Rule::reset_if_present::<crate::input::InputQuarantine>(),
    Rule::reset_if_present::<crate::drawer::MonitorPanel>(),
    Rule::reset_if_present::<crate::drawer::MonitorProjection>(),
    Rule::reset_if_present::<crate::drawer::MonitorWork>(),
    Rule::reset_if_present::<crate::drawer::MonitorScrollbarDrag>(),
    Rule::reset_if_present::<crate::drawer::MonitorPageRepeat>(),
    Rule::reset_if_present::<crate::monitor::MonitorHistory>(),
    Rule::reset::<crate::menu::SettingsOpenSeen>(),
    Rule::reset::<crate::presentation::timeline::TimelineLastFocus>(),
    Rule::reset::<crate::presentation::gallery::GalleryLastFocus>(),
    Rule::reset::<crate::presentation::settings_view::SettingsLastFocus>(),
    Rule::reset_if_present::<crate::drawer::MonitorOpenSeen>(),
    Rule::reset_if_present::<crate::drawer::MonitorFocusSeen>(),
    Rule::reset::<AppliedAudio>(),
    Rule::reset::<AppliedVolume>(),
    Rule::reset::<AppliedVisuals>(),
    Rule::remove::<StagePositionsPreview>(),
    Rule::reset::<StageTrackRequests>(),
    Rule::reset::<BackgroundCue>(),
    Rule::reset::<StageFxCues>(),
    Rule::reset::<AppliedUi>(),
    Rule::reset::<PlayFrame>(),
    Rule::reset::<TextReveal>(),
    Rule::reset::<crate::presentation::play::BlipClock>(),
    Rule::reset::<SettingsDrag>(),
    Rule::reset::<SurfaceTrees>(),
    Rule::reset::<AssetWatch>(),
    Rule::keep::<crate::presentation::stage::StageImages>(
        "the stage image handles and the one vignette, the same for every case of one pack",
    ),
    Rule::reset::<AudioChannel<Bgm>>(),
    Rule::reset::<AudioChannel<Sfx>>(),
    Rule::reset::<Time>(),
    Rule::reset::<Time<Real>>(),
    Rule::reset::<Time<Virtual>>(),
    Rule::reset::<Time<Fixed>>(),
    Rule::reset::<TimeUpdateStrategy>(),
    Rule::reset::<ButtonInput<KeyCode>>(),
    Rule::reset::<ButtonInput<Key>>(),
    Rule::reset::<ButtonInput<MouseButton>>(),
    Rule::reset::<bevy::input_focus::InputFocus>(),
    Rule::reset::<bevy::input_focus::InputFocusVisible>(),
    Rule::remove::<Runtime>(),
    Rule::remove::<PackPlugin>(),
    Rule::remove::<crate::language::PackLanguages>(),
    Rule::remove::<crate::core::StageLook>(),
    Rule::remove::<crate::core::DecisionChannel>(),
    Rule::remove::<crate::failure::StartupFailure>(),
    Rule::remove::<crate::failure::PluginFailure>(),
    Rule::remove::<crate::failure::SessionLog>(),
    Rule::remove::<crate::failure::LogOpenError>(),
    Rule::remove::<crate::failure::AudioSetupFailure>(),
    Rule::remove::<crate::credentials::StartupCredentials>(),
    Rule::remove::<SettingsState>(),
    Rule::remove::<StartupSettings>(),
    Rule::remove::<InterfaceSounds>(),
    Rule::keep::<crate::RuntimeConfig>("`reset_app` inserts the case's own config over it"),
    Rule::keep::<UiLook>(
        "`reset_app` keeps the look only while the pack's plugin outcome is unchanged",
    ),
    Rule::keep::<crate::presentation::style::TextFaces>(
        "the bundled font handles, the same for every case",
    ),
    Rule::keep_path(
        &["bevy_ui_widgets::text_input::QueuedSelectAll"],
        "a text field's queued select-all, cleared by the release after its press",
    ),
    Rule::keep_path(
        &["bevy_picking::events::PointerState"],
        "a press's state, cleared by its release; a Keiko click releases within its step",
    ),
    Rule::keep_path(
        &[
            "bevy_input::mouse::AccumulatedMouseMotion",
            "bevy_input::mouse::AccumulatedMouseScroll",
            "bevy_picking::backend::ray::RayMap",
            "bevy_picking::hover::HoverMap",
            "bevy_picking::hover::PreviousHoverMap",
            "bevy_ui::stack::UiStack",
        ],
        "rebuilt every frame",
    ),
    Rule::keep_path(&["bevy_input::touch::Touches"], "Keiko sends no touch input"),
    Rule::keep_path(
        &["bevy_picking::pointer::PointerMap"],
        "maps the mouse pointer to its entity, which the reset keeps",
    ),
    Rule::keep_path(
        &["bevy_ui::layout::ui_surface::UiSurface"],
        "the layout tree mirror, which drops a node when its entity is despawned",
    ),
    Rule::keep_path(
        &["bevy_time::TimeReceiver"],
        "the render world's time channel",
    ),
    Rule::keep_path(
        &["bevy_clipboard::Clipboard"],
        "the system clipboard; a take uses the in-memory `ClipboardPort` reset above",
    ),
    Rule::keep_path(
        &[
            "bevy_picking::PickingSettings",
            "bevy_picking::input::PointerInputSettings",
            "bevy_ui::UiScale",
            "bevy_ui::picking_backend::UiPickingSettings",
        ],
        "engine settings the player never changes",
    ),
    Rule::keep_under(
        &["bevy_ecs::", "bevy_app::"],
        "the schedules, registries and message buffers; a take settles over several frames, which empties the buffers",
    ),
    Rule::keep_under(
        &["bevy_asset::"],
        "the asset server and stores; `reset_app` reloads each asset whose fault changed, and the rest belong to the same pack",
    ),
    Rule::keep_path(
        &[
            "bevy_asset::asset_changed::AssetChanges<unmei_app::presentation::stage::StageMaterial>",
            "bevy_asset::assets::Assets<unmei_app::presentation::stage::StageMaterial>",
            "bevy_ecs::message::messages::Messages<bevy_asset::event::AssetEvent<unmei_app::presentation::stage::StageMaterial>>",
            "bevy_ecs::message::messages::Messages<bevy_asset::event::AssetLoadFailedEvent<unmei_app::presentation::stage::StageMaterial>>",
            "bevy_render::render_asset::CachedExtractRenderAssetSystemState<bevy_sprite_render::mesh2d::material::PreparedMaterial2d<unmei_app::presentation::stage::StageMaterial>>",
            "bevy_sprite_render::mesh2d::material::EntitiesNeedingSpecialization<unmei_app::presentation::stage::StageMaterial>",
        ],
        "the stage material's Bevy asset store, event queues and render caches, kept for the same pack",
    ),
    Rule::keep_under(
        &["bevy_text::"],
        "text shaping caches and the rem size, which the player never changes",
    ),
    Rule::keep_under(
        &["bevy_diagnostic::"],
        "frame and diagnostic counters that nothing the player shows reads",
    ),
    Rule::keep_under(
        &[
            "bevy_a11y::",
            "bevy_animation::",
            "bevy_camera::",
            "bevy_core_pipeline::",
            "bevy_gizmos::",
            "bevy_gizmos_render::",
            "bevy_gltf::",
            "bevy_image::",
            "bevy_light::",
            "bevy_pbr::",
            "bevy_render::",
            "bevy_scene::",
            "bevy_sprite::",
            "bevy_sprite_render::",
            "bevy_transform::",
            "bevy_ui_render::",
            "bevy_world_serialization::",
        ],
        "renderer caches and settings, rebuilt from the main world each frame",
    ),
];

/// What the reset does with an entity of one kind, or why it leaves it alone.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the completeness test reads it")
)]
enum EntityFate {
    Despawn,
    Keep(&'static str),
}

/// One row of [`ENTITY_KINDS`]: an entity kind, told apart by `matches`.
struct EntityKind {
    matches: fn(&EntityRef) -> bool,
    fate: EntityFate,
}

fn has<C: Component>(entity: &EntityRef) -> bool {
    entity.contains::<C>()
}

fn is_gizmo_renderer(entity: &EntityRef) -> bool {
    entity
        .get::<Name>()
        .is_some_and(|name| name.as_str().ends_with("GizmoRenderer"))
}

/// Every entity kind a player start holds after a case. The reset despawns
/// the first three, and a setup system spawns them again. An entity that
/// survives the reset and matches no kept row fails
/// `every_resource_and_entity_kind_in_a_player_start_is_listed`.
const ENTITY_KINDS: &[EntityKind] = &[
    EntityKind {
        matches: has::<Node>,
        fate: EntityFate::Despawn,
    },
    EntityKind {
        matches: has::<Sprite>,
        fate: EntityFate::Despawn,
    },
    EntityKind {
        matches: has::<Camera>,
        fate: EntityFate::Despawn,
    },
    EntityKind {
        matches: has::<crate::presentation::stage::StageQuad>,
        fate: EntityFate::Despawn,
    },
    EntityKind {
        matches: has::<crate::presentation::stage::BackgroundVignette>,
        fate: EntityFate::Despawn,
    },
    EntityKind {
        matches: has::<StageFxLayer>,
        fate: EntityFate::Despawn,
    },
    EntityKind {
        matches: has::<crate::presentation::play::AmbientOverlay>,
        fate: EntityFate::Despawn,
    },
    EntityKind {
        matches: has::<crate::presentation::play::IdlePlayback>,
        fate: EntityFate::Despawn,
    },
    EntityKind {
        matches: has::<Observer>,
        fate: EntityFate::Keep("registered once, when the player starts"),
    },
    EntityKind {
        matches: has::<Window>,
        fate: EntityFate::Keep(
            "the headless player's window; a rendered take despawns its stand-in window when it ends",
        ),
    },
    EntityKind {
        matches: has::<PointerId>,
        fate: EntityFate::Keep(
            "Bevy's one pointer; Keiko moves it only over a rendered take's stand-in window, which ends with the take",
        ),
    },
    EntityKind {
        matches: is_gizmo_renderer,
        fate: EntityFate::Keep("the renderer's line pipelines, spawned once"),
    },
];

fn reset_resource<R: Resource + FromWorld>(world: &mut World) {
    world.remove_resource::<R>();
    world.init_resource::<R>();
}

fn reset_if_present<R: Resource + FromWorld>(world: &mut World) {
    if world.contains_resource::<R>() {
        reset_resource::<R>(world);
    }
}

fn remove_resource<R: Resource>(world: &mut World) {
    world.remove_resource::<R>();
}

fn despawn_state_entities(world: &mut World) {
    let entities: Vec<Entity> = world
        .iter_entities()
        .filter(|entity| {
            ENTITY_KINDS
                .iter()
                .any(|kind| matches!(kind.fate, EntityFate::Despawn) && (kind.matches)(entity))
        })
        .map(|entity| entity.id())
        .collect();
    for entity in entities {
        if world.get_entity(entity).is_ok() {
            world.despawn(entity);
        }
    }
}

fn reload_changed_assets(app: &mut App, old: &AssetFaults, new: &AssetFaults) {
    let mut changed: BTreeSet<String> = BTreeSet::new();
    for path in old.missing.symmetric_difference(&new.missing) {
        changed.insert(path.clone());
    }
    for path in old.corrupt.symmetric_difference(&new.corrupt) {
        changed.insert(path.clone());
    }
    if changed.is_empty() {
        return;
    }
    let Some(server) = app.world().get_resource::<AssetServer>().cloned() else {
        return;
    };
    for path in changed {
        server.reload(path);
    }
}

fn reset_core_resources(world: &mut World) {
    for rule in RESOURCES {
        if let Fate::Act(act) = rule.fate {
            act(world);
        }
    }
}

pub(super) fn reset_app(
    live: &mut LiveApp,
    sandbox: &Sandbox,
    request: &TakeRequest,
    resolver: Arc<crate::keiko::decide::KeikoResolver>,
    session_log: crate::failure::SessionLogResult,
    key_check: crate::KeyCheckChannel,
    asset_faults: SharedAssetFaults,
) -> Option<Rendered> {
    let new_faults = asset_faults.read().unwrap().clone();
    reload_changed_assets(&mut live.app, &live.faults, &new_faults);
    live.faults = new_faults;

    despawn_state_entities(live.app.world_mut());
    reset_core_resources(live.app.world_mut());
    if let Some(sample) = &request.stage_positions {
        live.app.world_mut().insert_resource(StagePositionsPreview {
            npc_id: sample.npc_id.clone(),
            pose: sample.pose.clone(),
        });
    }

    let config = super::runtime_config(sandbox, request, resolver);
    live.app.world_mut().insert_resource(config);
    match session_log {
        crate::failure::SessionLogResult::Opened(log) => {
            live.app.world_mut().insert_resource(log);
        }
        crate::failure::SessionLogResult::Unwritable(error) => {
            live.app.world_mut().insert_resource(error);
        }
        crate::failure::SessionLogResult::NotAttempted => {}
    }
    let launch = super::launch_credentials(sandbox, request);
    live.app
        .world_mut()
        .insert_resource(crate::credentials::StartupCredentials {
            state: launch.state,
            warning: launch.warning,
        });
    live.app.world_mut().insert_resource(key_check);
    live.app
        .world_mut()
        .insert_resource(crate::DecisionFactory { builder: None });
    live.app
        .world_mut()
        .insert_resource(crate::credentials::ClipboardPort::Memory(None));

    let world = live.app.world_mut();
    world
        .run_system_once(crate::core::setup_pack)
        .expect("setup_pack runs");
    world
        .run_system_once(crate::settings::setup_settings)
        .expect("setup_settings runs");
    world
        .run_system_once(crate::credentials::setup_credentials)
        .expect("setup_credentials runs");
    world
        .run_system_once(crate::failure::report_plugin_failure)
        .expect("report_plugin_failure runs");
    world
        .run_system_once(crate::failure::report_log_open_error)
        .expect("report_log_open_error runs");
    world
        .run_system_once(crate::failure::report_audio_setup_failure)
        .expect("report_audio_setup_failure runs");
    world
        .run_system_once(crate::presentation::play::setup_ui)
        .expect("setup_ui runs");
    if request.layout {
        crate::composition::layout_camera(&mut live.app);
    }

    let expected = live
        .app
        .world()
        .get_resource::<PackPlugin>()
        .map(|pack| pack.0.clone());
    let has_look = live.app.world().contains_resource::<UiLook>();
    if expected != live.look_outcome || has_look != expected.is_some() {
        live.app.world_mut().remove_resource::<UiLook>();
    }
    live.look_outcome = expected;
    if request.layout {
        None
    } else if live.rendered {
        let _build = crate::keiko::render::build_lock();
        Some(super::new_rendered(&mut live.app, request))
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
