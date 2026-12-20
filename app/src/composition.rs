//! Shared shipping plugin selection for the binary and strict schedule gate.
//!
//! Both constructors return fresh, unrun apps. One private `DefaultPlugins`-
//! derived owner preserves upstream order and owns the production overrides and
//! coverage-preserving headless delta. Process inputs and resource construction
//! remain caller-owned; neither constructor runs frames or decides `AppExit`.

use std::path::Path;

use bevy::app::PluginGroup;
use bevy::asset::AssetPlugin;
use bevy::image::TextureAtlasPlugin;
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::ui::IsDefaultUiCamera;
use bevy::window::WindowPlugin;

use crate::failure::{app_fmt_layer, app_log_layer, SessionLogResult};
use crate::{RuntimeConfig, UnmeiPlugin};

struct Selection {
    group: bevy::app::PluginGroupBuilder,
}

impl Selection {
    fn upstream() -> Self {
        Self {
            group: DefaultPlugins.build(),
        }
    }

    fn shipping_overrides(self, window: Window, asset_root: &Path) -> Self {
        Self {
            group: self
                .group
                .set(LogPlugin {
                    custom_layer: app_log_layer,
                    fmt_layer: app_fmt_layer,
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: asset_root.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(window),
                    ..default()
                }),
        }
    }

    // Supported Windows/Linux features guarantee these slots in the locked
    // upstream group. `disable` preserves their ordering positions.
    //
    // Exclude extras the curated gate never installed: in particular Light
    // registers gizmo systems even without GizmoPlugin's required assets.
    // Sprite/Animation must stay excluded to keep the private upstream
    // IgnoreAmbiguitiesPlugin's acceptance branches inactive. Audit its source
    // and the slot/feature census on dependency upgrades.
    fn headless_subtraction(self) -> Self {
        Self {
            group: self
                .group
                .disable::<LogPlugin>()
                .disable::<bevy::app::PanicHandlerPlugin>()
                .disable::<bevy::app::TerminalCtrlCHandlerPlugin>()
                .disable::<bevy::a11y::AccessibilityPlugin>()
                .disable::<bevy::transform::TransformPlugin>()
                .disable::<bevy::diagnostic::DiagnosticsPlugin>()
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::render::RenderPlugin>()
                .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>()
                .disable::<bevy::core_pipeline::CorePipelinePlugin>()
                .disable::<bevy::post_process::PostProcessPlugin>()
                .disable::<bevy::anti_alias::AntiAliasPlugin>()
                .disable::<bevy::sprite::SpritePlugin>()
                .disable::<bevy::sprite_render::SpriteRenderPlugin>()
                .disable::<bevy::ui_render::UiRenderPlugin>()
                .disable::<bevy::gltf::GltfPlugin>()
                .disable::<bevy::pbr::PbrPlugin>()
                .disable::<bevy::gilrs::GilrsPlugin>()
                .disable::<bevy::animation::AnimationPlugin>()
                .disable::<bevy::gizmos::GizmoPlugin>()
                .disable::<bevy::gizmos_render::GizmoRenderPlugin>()
                // Text re-adds ClipboardPlugin when absent, retaining the
                // curated gate's relative order and upstream prerequisites.
                .disable::<bevy::clipboard::ClipboardPlugin>()
                .disable::<bevy::mesh::MeshPlugin>()
                .disable::<bevy::camera::CameraPlugin>()
                .disable::<bevy::light::LightPlugin>()
                .disable::<bevy::world_serialization::WorldSerializationPlugin>()
                .disable::<bevy::scene::ScenePlugin>()
                .disable::<bevy::state::app::StatesPlugin>(),
        }
    }

    /// The slice-2 render selection (spec §13): the shipping plugin group with
    /// no window backend, the renderer pinned to the fallback (software)
    /// adapter, and rendering unpipelined so a readback belongs to the frame the
    /// take asked for. A take supplies its own image target and never presents.
    fn rendered(self) -> Self {
        Self {
            group: self
                .group
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>()
                .disable::<bevy::gilrs::GilrsPlugin>()
                // As in the windowless take, the global logger stays out, so
                // the renderer's console lines never reach stderr. A take's
                // `<pack>.log` holds its version header only; its log
                // assertions read the app's own funnel recorder (spec §4.1).
                .disable::<LogPlugin>()
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    close_when_requested: false,
                    ..default()
                })
                .set(bevy::render::RenderPlugin {
                    render_creation: bevy::render::settings::RenderCreation::Automatic(Box::new(
                        take_render_settings(),
                    )),
                    synchronous_pipeline_compilation: true,
                    ..default()
                }),
        }
    }

    /// A take opens no audio device (spec §4.1). Bevy's own audio plugin
    /// opens the default output when it builds, and on a machine without one
    /// ALSA prints straight to stderr. The player's audio is Kira's, which a
    /// take leaves out too, so nothing in the player needs this plugin.
    fn without_audio_device(self) -> Self {
        Self {
            group: self.group.disable::<bevy::audio::AudioPlugin>(),
        }
    }

    fn with_atlas(self) -> Self {
        Self {
            // Sprite normally nests atlas support. Supply it at the upstream
            // slot before Text rather than silently dropping gate coverage.
            group: self
                .group
                .add_before::<bevy::text::TextPlugin>(TextureAtlasPlugin),
        }
    }

    fn with_headless_asset_root(self, asset_root: &Path) -> Self {
        Self {
            group: self.group.set(AssetPlugin {
                file_path: asset_root.to_string_lossy().into_owned(),
                ..default()
            }),
        }
    }

    fn finish(self, app: &mut App) {
        app.add_plugins(self.group);
    }
}

/// Build a fresh, unrun shipping app with the supplied configuration/log result,
/// configured upstream plugins, kira audio, startup insertions and UnmeiPlugin.
///
/// The caller resolves all process/environment/secret inputs and opens the log.
/// `install_startup` must only insert already-constructed resources: no I/O,
/// plugin installation or RuntimeConfig replacement. This is a documented
/// caller contract, not type-enforced closure policing.
pub fn shipping_app(
    config: RuntimeConfig,
    window: Window,
    session_log: SessionLogResult,
    install_startup: impl FnOnce(&mut App),
) -> App {
    let asset_root = config.asset_root.clone();
    let mut app = App::new();
    app.insert_resource(config);
    match session_log {
        SessionLogResult::Opened(log) => {
            app.insert_resource(log);
        }
        SessionLogResult::Unwritable(error) => {
            app.insert_resource(error);
        }
        SessionLogResult::NotAttempted => {}
    }
    Selection::upstream()
        .shipping_overrides(window, &asset_root)
        .finish(&mut app);
    app.add_plugins(bevy_kira_audio::AudioPlugin);
    install_startup(&mut app);
    app.add_plugins(UnmeiPlugin);
    app
}

/// Build a fresh, unrun Keiko take app (spec §4.1): the headless selection plus
/// the take's own session log, sandbox config, clipboard, key check, resolver
/// factory and manual clock. It has no audio device: `UnmeiPlugin` registers the
/// play surface's channel resources and the track decoder without
/// `bevy_kira_audio`'s plugin, so the mix and staging bookkeeping run and
/// nothing sounds.
///
/// It installs no global log subscriber, like [`schedule_app`]: `<pack>.log`
/// holds the version header only, and the take's log assertions read the app's
/// own funnel recorder (spec §4.1).
///
/// It is deliberately not a wrapper around [`schedule_app`]: a take needs its
/// own asset source and ports (see `take_app`), no audio device, and the real
/// image loader that a windowless app otherwise never registers (`ImagePlugin`
/// only preregisters it, and a renderer supplies the real one in play).
pub fn keiko_app(
    config: RuntimeConfig,
    session_log: SessionLogResult,
    clipboard: crate::credentials::ClipboardPort,
    key_check: crate::KeyCheckChannel,
    decision_factory: crate::DecisionFactory,
    asset_faults: crate::keiko::assets::SharedAssetFaults,
) -> App {
    let mut app = take_app(
        config,
        session_log,
        clipboard,
        key_check,
        decision_factory,
        asset_faults,
    );
    let asset_root = app.world().resource::<RuntimeConfig>().asset_root.clone();
    Selection::upstream()
        .headless_subtraction()
        .without_audio_device()
        .with_atlas()
        .with_headless_asset_root(&asset_root)
        .finish(&mut app);
    // A windowless app never registers the real image loader (`ImagePlugin`
    // only preregisters it, and a renderer supplies it in play).
    app.register_asset_loader(bevy::image::ImageLoader::new(
        bevy::image::CompressedImageFormats::NONE,
    ));
    app.add_plugins(UnmeiPlugin);
    app
}

/// Build the renderer-free app the layout rules judge (ui-plugin spec §9, §10):
/// [`keiko_app`] with a 1280×720 layout target, so every rect the rules read is
/// in the reference pixels the frame is measured in.
///
/// Without a camera the layout target is 0×0 and every root collapses silently
/// to nothing, which a rules pass would read as "every control is empty". The
/// camera carries no renderer: `UiPlugin` reads its viewport for the target, and
/// this app has no `CameraPlugin`, no window and no GPU.
pub fn keiko_app_layout(
    config: RuntimeConfig,
    session_log: SessionLogResult,
    clipboard: crate::credentials::ClipboardPort,
    key_check: crate::KeyCheckChannel,
    decision_factory: crate::DecisionFactory,
    asset_faults: crate::keiko::assets::SharedAssetFaults,
) -> App {
    let mut app = keiko_app(
        config,
        session_log,
        clipboard,
        key_check,
        decision_factory,
        asset_faults,
    );
    layout_camera(&mut app);
    app
}

pub(crate) fn layout_camera(app: &mut App) {
    app.world_mut().spawn((
        Camera {
            viewport: Some(bevy::camera::Viewport {
                physical_position: UVec2::ZERO,
                physical_size: UVec2::new(
                    crate::layout::snapshot::FRAME.x as u32,
                    crate::layout::snapshot::FRAME.y as u32,
                ),
                ..default()
            }),
            ..default()
        },
        IsDefaultUiCamera,
    ));
}

/// Build a take app that draws (spec §13): the player's full plugin selection,
/// minus the window backend, with the renderer pinned to the software
/// rasterizer and rendering itself unpipelined, so a readback belongs to the
/// frame the take asked for.
///
/// The caller checks [`crate::keiko::render::available`] first: without a
/// fallback adapter Bevy's renderer panics, so a take that cannot draw keeps
/// today's windowless app and fails its `frame` and `click` steps instead.
pub fn keiko_app_rendered(
    config: RuntimeConfig,
    session_log: SessionLogResult,
    clipboard: crate::credentials::ClipboardPort,
    key_check: crate::KeyCheckChannel,
    decision_factory: crate::DecisionFactory,
    asset_faults: crate::keiko::assets::SharedAssetFaults,
) -> App {
    let mut app = take_app(
        config,
        session_log,
        clipboard,
        key_check,
        decision_factory,
        asset_faults,
    );
    let asset_root = app.world().resource::<RuntimeConfig>().asset_root.clone();
    Selection::upstream()
        .rendered()
        .without_audio_device()
        .with_headless_asset_root(&asset_root)
        .finish(&mut app);
    app.add_plugins(UnmeiPlugin);
    app
}

/// The parts every take app shares: the sandbox asset source, the config, the
/// session log and the take's own ports, all inserted before the selection so
/// the asset plugin sees the reader that carries the fault inventory.
fn take_app(
    config: RuntimeConfig,
    session_log: SessionLogResult,
    clipboard: crate::credentials::ClipboardPort,
    key_check: crate::KeyCheckChannel,
    decision_factory: crate::DecisionFactory,
    asset_faults: crate::keiko::assets::SharedAssetFaults,
) -> App {
    let asset_root = config.asset_root.clone();
    let mut app = App::new();
    // The Keiko asset reader replaces the default source, so the two asset
    // faults act where the player reads its files and nowhere else.
    let mut sources = bevy::asset::io::AssetSourceBuilders::default();
    let reader_root = asset_root.clone();
    sources.insert(
        bevy::asset::io::AssetSourceId::Default,
        bevy::asset::io::AssetSourceBuilder::new(move || {
            Box::new(crate::keiko::assets::KeikoAssetReader::new(
                reader_root.clone(),
                asset_faults.clone(),
            ))
        }),
    );
    app.insert_resource(sources);
    app.insert_resource(config);
    match session_log {
        SessionLogResult::Opened(log) => {
            app.insert_resource(log);
        }
        SessionLogResult::Unwritable(error) => {
            app.insert_resource(error);
        }
        SessionLogResult::NotAttempted => {}
    }
    app.insert_resource(clipboard)
        .insert_resource(key_check)
        .insert_resource(decision_factory)
        // The take's own funnel recorder: only this app's failure lines land
        // in it, whatever else runs in the process.
        .init_resource::<crate::failure::TapLog>();
    app
}

/// Build a fresh, unrun headless schedule app from the shared selection.
///
/// Renderer/window backend/global logger and their dependants are excluded.
/// This app is update-only, without a runtime schedule runner; the caller sets
/// strict ScheduleBuildSettings, executes frames and owns assertions.
pub fn schedule_app(config: RuntimeConfig) -> App {
    let asset_root = config.asset_root.clone();
    let mut app = App::new();
    app.insert_resource(config);
    Selection::upstream()
        .with_headless_asset_root(&asset_root)
        .headless_subtraction()
        .with_atlas()
        .finish(&mut app);
    app.add_plugins(bevy_kira_audio::AudioPlugin);
    app.add_plugins(UnmeiPlugin);
    app
}

/// Build a fresh, unrun check app (check-and-preview spec §5): the pack's
/// referenced files load through the player's own image and audio loaders and
/// nothing else runs.
///
/// It has no window, no renderer and no audio device, and installs neither the
/// runtime core nor the play surface, so it reads no sidecar and draws nothing
/// (§1). Its asset server is rooted at the pack folder rather than play's
/// `<pack_root>/assets`, so the engine's pack-relative reference
/// (`assets/backgrounds/<id>.png`) is the asset path verbatim: the one owner of
/// that spelling hands the loader the file, and the check converts nothing.
/// Play roots its server one folder down and reads the same bytes.
pub fn check_app(pack_root: &Path) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin {
            file_path: pack_root.to_string_lossy().into_owned(),
            ..default()
        })
        .init_asset::<Image>()
        // A windowless app never registers the real image loader (`ImagePlugin`
        // only preregisters it, and a renderer supplies it in play).
        .register_asset_loader(bevy::image::ImageLoader::new(
            bevy::image::CompressedImageFormats::NONE,
        ))
        .init_resource::<crate::presentation::assets::AssetWatch>();
    crate::plugins::register_track_decoder(&mut app);
    app
}

/// A take's renderer settings: the fallback adapter on the backends
/// `WGPU_BACKEND` allows, with wgpu's `DEBUG` flag removed.
///
/// `DEBUG`, on by default in a debug build, enables `VK_EXT_debug_utils`, and
/// wgpu then names each labelled object through `vkSetDebugUtilsObjectNameEXT`.
/// The Vulkan loader serves that call by walking every instance's driver list,
/// while another thread enumerating adapters frees the drivers that report no
/// device from its own instance's list under a different mutex (Vulkan-Loader
/// v1.4.341, `loader_get_icd_and_device` against
/// `unload_drivers_without_physical_devices`). A running take names objects
/// outside [`crate::keiko::render::build_lock`], so with `DEBUG` on it read
/// freed memory whenever another take was building its renderer (#261).
fn take_render_settings() -> bevy::render::settings::WgpuSettings {
    let backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::all());
    let mut settings = bevy::render::settings::WgpuSettings {
        backends: Some(backends),
        force_fallback_adapter: true,
        ..default()
    };
    settings.instance_flags.remove(wgpu::InstanceFlags::DEBUG);
    settings
}

/// A render-only app for the stage-shader test: the shipping renderer with the
/// software fallback, no window, no audio device and no player systems, so a
/// plain sprite and the stage material can be captured side by side.
#[cfg(test)]
pub(crate) fn stage_render_app(asset_root: &Path) -> App {
    let mut app = App::new();
    Selection::upstream()
        .rendered()
        .without_audio_device()
        .with_headless_asset_root(asset_root)
        .finish(&mut app);
    crate::presentation::stage::register(&mut app);
    app.finish();
    app
}

#[cfg(test)]
mod tests {
    /// A take's renderer leaves `VK_EXT_debug_utils` off, so the objects a
    /// running take creates are never named through the Vulkan loader (#261).
    #[test]
    fn a_take_renderer_enables_no_debug_utils() {
        let flags = super::take_render_settings().instance_flags;
        assert!(!flags.contains(wgpu::InstanceFlags::DEBUG), "{flags:?}");
    }
}
