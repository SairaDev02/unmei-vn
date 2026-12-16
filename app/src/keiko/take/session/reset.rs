//! The world, resource and entity reset between cases in one player start.

use std::collections::BTreeSet;
use std::sync::Arc;

use bevy::ecs::query::Or;
use bevy::ecs::system::RunSystemOnce;
use bevy::ecs::world::FromWorld;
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
    AppliedAudio, AppliedUi, AppliedVisuals, AppliedVolume, Bgm, PlayFrame, Sfx, TextReveal,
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

fn reset_resource<R: Resource + FromWorld>(world: &mut World) {
    world.remove_resource::<R>();
    world.init_resource::<R>();
}

fn reset_if_present<R: Resource + FromWorld>(world: &mut World) {
    if world.contains_resource::<R>() {
        reset_resource::<R>(world);
    }
}

fn despawn_state_entities(world: &mut World) {
    let entities: Vec<Entity> = world
        .query_filtered::<Entity, Or<(With<Node>, With<Sprite>, With<Camera>)>>()
        .iter(world)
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
    reset_resource::<crate::failure::Notice>(world);
    reset_resource::<crate::failure::DefensiveHold>(world);
    reset_resource::<crate::failure::TapLog>(world);
    reset_resource::<crate::core::PendingDecision>(world);
    reset_resource::<crate::core::HeldDecision>(world);
    reset_resource::<crate::core::PendingKeyCheck>(world);
    reset_resource::<crate::core::AutoDwell>(world);
    reset_resource::<crate::core::SkipState>(world);
    reset_resource::<MenuState>(world);
    reset_resource::<MenuBuilt>(world);
    reset_resource::<ReadLogState>(world);
    reset_resource::<crate::slots::PendingAutosave>(world);
    reset_resource::<crate::input::ChoicePresses>(world);
    reset_resource::<crate::input::InputOwnership>(world);
    reset_resource::<crate::credentials::CredentialsState>(world);
    reset_resource::<crate::credentials::CopyPathLabel>(world);
    reset_resource::<crate::credentials::ClipboardPort>(world);
    reset_resource::<crate::core::DecisionFactory>(world);
    reset_resource::<crate::core::KeyCheckChannel>(world);
    reset_if_present::<crate::input::InputQuarantine>(world);
    reset_if_present::<crate::drawer::MonitorPanel>(world);
    reset_if_present::<crate::drawer::MonitorProjection>(world);
    reset_if_present::<crate::drawer::MonitorWork>(world);
    reset_if_present::<crate::drawer::MonitorScrollbarDrag>(world);
    reset_if_present::<crate::drawer::MonitorPageRepeat>(world);
    reset_if_present::<crate::monitor::MonitorHistory>(world);
    reset_resource::<crate::menu::SettingsOpenSeen>(world);
    reset_resource::<crate::presentation::timeline::TimelineLastFocus>(world);
    reset_resource::<crate::presentation::gallery::GalleryLastFocus>(world);
    reset_resource::<crate::presentation::settings_view::SettingsLastFocus>(world);
    reset_if_present::<crate::drawer::MonitorOpenSeen>(world);
    reset_if_present::<crate::drawer::MonitorFocusSeen>(world);
    reset_resource::<AppliedAudio>(world);
    reset_resource::<AppliedVolume>(world);
    reset_resource::<AppliedVisuals>(world);
    reset_resource::<AppliedUi>(world);
    reset_resource::<PlayFrame>(world);
    reset_resource::<TextReveal>(world);
    reset_resource::<SettingsDrag>(world);
    reset_resource::<SurfaceTrees>(world);
    reset_resource::<AssetWatch>(world);
    reset_resource::<AudioChannel<Bgm>>(world);
    reset_resource::<AudioChannel<Sfx>>(world);
    reset_resource::<Time>(world);
    reset_resource::<Time<Real>>(world);
    reset_resource::<Time<Virtual>>(world);
    reset_resource::<Time<Fixed>>(world);
    reset_resource::<TimeUpdateStrategy>(world);
    reset_resource::<ButtonInput<KeyCode>>(world);
    reset_resource::<ButtonInput<MouseButton>>(world);
    reset_resource::<bevy::input_focus::InputFocus>(world);
    reset_resource::<bevy::input_focus::InputFocusVisible>(world);

    let _ = world.remove_resource::<Runtime>();
    let _ = world.remove_resource::<PackPlugin>();
    let _ = world.remove_resource::<crate::core::DecisionChannel>();
    let _ = world.remove_resource::<crate::failure::StartupFailure>();
    let _ = world.remove_resource::<crate::failure::PluginFailure>();
    let _ = world.remove_resource::<crate::failure::SessionLog>();
    let _ = world.remove_resource::<crate::failure::LogOpenError>();
    let _ = world.remove_resource::<crate::failure::AudioSetupFailure>();
    let _ = world.remove_resource::<crate::credentials::StartupCredentials>();
    let _ = world.remove_resource::<SettingsState>();
    let _ = world.remove_resource::<StartupSettings>();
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
