//! Reuse one player start across cases of one mode, resetting its world to each
//! case's start between them.

#[cfg(test)]
mod language_tests;
mod reset;

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use bevy::prelude::*;
use unmei_engine::keiko::Fault;
use unmei_engine::ui::PluginOutcome;

#[cfg(test)]
use super::support::apply_test_hook;
use super::support::{build_resolver, prepare, KeikoKeyCheck};
use super::{
    boot, check_focus, panic_finding, release_held, step_once, TakeRequest, TakeResult, TakeState,
};
use crate::core::PackPlugin;
use crate::failure::{SessionLog, SessionLogResult};
use crate::keiko::assets::{AssetFaults, SharedAssetFaults};
use crate::keiko::decide::KeikoResolver;
use crate::keiko::finding::{rules, Finding, Location};
use crate::keiko::render;
use crate::keiko::sandbox::Sandbox;
use crate::KeyCheckChannel;
use crate::RuntimeConfig;

#[derive(Clone, PartialEq, Eq, Hash)]
struct AppKey {
    layout: bool,
    rendered: bool,
    dev: bool,
    reference_look: bool,
    original_pack: PathBuf,
}

pub(super) struct LiveApp {
    pub(super) app: App,
    pub(super) rendered: bool,
    pub(super) look_outcome: Option<PluginOutcome>,
    pub(super) faults: AssetFaults,
}

type Setup = Box<dyn FnOnce(&mut App)>;

pub struct Session {
    apps: HashMap<AppKey, LiveApp>,
    asset_faults: SharedAssetFaults,
    setup: Option<Setup>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            apps: HashMap::new(),
            asset_faults: Arc::new(RwLock::new(AssetFaults::default())),
            setup: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_setup(setup: impl FnOnce(&mut App) + 'static) -> Self {
        Self {
            apps: HashMap::new(),
            asset_faults: Arc::new(RwLock::new(AssetFaults::default())),
            setup: Some(Box::new(setup)),
        }
    }

    pub fn run(&mut self, request: TakeRequest) -> TakeResult {
        let sandbox = match Sandbox::create(request.original_pack, request.take_index) {
            Ok(sandbox) => sandbox,
            Err(error) => {
                return TakeResult {
                    outcome: Err(Finding::new(
                        request.case_file,
                        Location::File,
                        rules::CASE_REFERENCE,
                        format!("cannot create the take sandbox: {error}"),
                    )),
                    observation: crate::keiko::observe::empty(),
                    records: Vec::new(),
                    log: Vec::new(),
                    kept: None,
                    live: false,
                    surfaces: Vec::new(),
                }
            }
        };
        if let Err(finding) = prepare(&sandbox, request.case, request.original_pack) {
            let kept = sandbox.finish(request.keep);
            return TakeResult {
                outcome: Err(finding),
                observation: crate::keiko::observe::empty(),
                records: Vec::new(),
                log: Vec::new(),
                kept,
                live: false,
                surfaces: Vec::new(),
            };
        }

        let log = SessionLog::open(sandbox.session_log_path(), &crate::launch::version_text());
        let session_log = match log {
            Ok(log) => SessionLogResult::Opened(log),
            Err(error) => SessionLogResult::Unwritable(crate::failure::LogOpenError {
                path: sandbox.session_log_path(),
                message: error.to_string(),
            }),
        };
        let clock = Arc::new(AtomicU64::new(0));
        let resolver = build_resolver(&request, clock.clone());
        let live_marked = resolver.live_marked.clone();
        let key_check_release = Arc::new(AtomicBool::new(false));
        let key_check = KeyCheckChannel {
            checker: Some(Arc::new(KeikoKeyCheck::new(
                &request.case.headers,
                key_check_release.clone(),
            ))),
        };
        let faults: Vec<Fault> = request
            .case
            .headers
            .iter()
            .filter_map(|line| match &line.header {
                unmei_engine::keiko::Header::Fault { fault } => Some(fault.clone()),
                _ => None,
            })
            .collect();
        let current_faults = AssetFaults::of(faults.iter());
        *self.asset_faults.write().unwrap() = current_faults.clone();
        let asset_faults = self.asset_faults.clone();
        // Only a case that draws pays for the renderer; a machine with no
        // fallback adapter builds none (spec §13).
        let rendered =
            !request.layout && (request.draw || render::draws(request.case)) && render::available();
        let key = AppKey {
            layout: request.layout,
            rendered,
            dev: request.case.dev(),
            reference_look: request.reference_look,
            original_pack: request.original_pack.to_path_buf(),
        };
        let mut state = TakeState {
            observation: crate::keiko::observe::empty(),
            records: Vec::new(),
            log_cursor: 0,
            all_log: Vec::new(),
            clock,
            timed: Arc::new(AtomicU64::new(0)),
            live: live_marked,
            resolver: resolver.clone(),
            key_check_release,
            render: None,
            revealed: None,
        };
        let mut surfaces: Vec<crate::layout::snapshot::LaidOut> = Vec::new();
        let mut panicked = false;
        let mut build_failed: Option<Finding> = None;

        if !self.apps.contains_key(&key) {
            let setup = &mut self.setup;
            let build = catch_unwind(AssertUnwindSafe(|| {
                build_new_app(
                    &key,
                    &sandbox,
                    &request,
                    session_log,
                    key_check,
                    asset_faults,
                    resolver,
                    setup,
                )
            }));
            match build {
                Ok((app, render)) => {
                    state.render = render;
                    self.apps.insert(
                        key.clone(),
                        LiveApp {
                            app,
                            rendered,
                            look_outcome: None,
                            faults: current_faults,
                        },
                    );
                }
                Err(payload) => {
                    panicked = true;
                    build_failed = Some(panic_finding(payload, &request));
                }
            }
        } else {
            let live = self.apps.get_mut(&key).unwrap();
            let reset = catch_unwind(AssertUnwindSafe(|| {
                reset::reset_app(
                    live,
                    &sandbox,
                    &request,
                    resolver,
                    session_log,
                    key_check,
                    asset_faults,
                )
            }));
            match reset {
                Ok(render) => state.render = render,
                Err(payload) => {
                    panicked = true;
                    build_failed = Some(panic_finding(payload, &request));
                }
            }
            if panicked {
                let live = self.apps.remove(&key).unwrap();
                discard_live(live);
            }
        }

        let outcome = if let Some(finding) = build_failed {
            Err(finding)
        } else {
            let live = self.apps.get_mut(&key).unwrap();
            let stepped = catch_unwind(AssertUnwindSafe(|| {
                boot(&mut live.app, &mut state, &request)?;
                check_focus(&mut live.app, &mut state, &request, Location::File)?;
                for step in &request.case.steps {
                    step_once(&mut live.app, &mut state, &request, &step.step, step.line)?;
                    check_focus(
                        &mut live.app,
                        &mut state,
                        &request,
                        Location::Line(step.line),
                    )?;
                }
                release_held(&mut live.app);
                Ok::<(), Finding>(())
            }));
            let outcome = match stepped {
                Ok(outcome) => outcome,
                Err(payload) => {
                    panicked = true;
                    Err(panic_finding(payload, &request))
                }
            };
            state.observation = crate::keiko::observe::observe(
                &mut live.app,
                Vec::new(),
                state.live.load(Ordering::Relaxed),
            );
            if request.layout {
                let owned: std::collections::BTreeSet<String> = live
                    .app
                    .world()
                    .get_resource::<crate::presentation::render::UiLook>()
                    .map(|look| {
                        unmei_engine::ui::SURFACE_IDS
                            .iter()
                            .filter(|id| look.owned(id))
                            .map(|id| (*id).to_string())
                            .collect()
                    })
                    .unwrap_or_default();
                let sample = request.sample.is_some();
                surfaces = crate::layout::snapshot::take(live.app.world_mut(), |id| {
                    owned.contains(id) || (sample && id == "play")
                });
            }
            live.look_outcome = live
                .app
                .world()
                .get_resource::<PackPlugin>()
                .map(|pack| pack.0.clone());
            if panicked {
                state.render = None;
                let live = self.apps.remove(&key).unwrap();
                discard_live(live);
            } else {
                if live.rendered {
                    let _lock = render::build_lock();
                    render::wait_for_renderer_queue(&live.app);
                }
                if let Some(mut frame) = state.render.take() {
                    frame.clear(&mut live.app);
                }
                // The app owns the session-log file; close it before removing
                // the sandbox, or Windows refuses the folder.
                live.app
                    .world_mut()
                    .remove_resource::<crate::failure::SessionLog>();
                live.app
                    .world_mut()
                    .remove_resource::<crate::failure::LogOpenError>();
            }
            outcome
        };

        let kept = sandbox.finish(request.keep);
        TakeResult {
            outcome,
            observation: state.observation,
            records: state.records,
            log: state.all_log,
            kept,
            live: state.live.load(Ordering::Relaxed),
            surfaces,
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let apps = std::mem::take(&mut self.apps);
        for live in apps.into_values() {
            discard_live(live);
        }
    }
}

fn discard_live(live: LiveApp) {
    if live.rendered {
        let _lock = render::build_lock();
        render::wait_for_renderer_queue(&live.app);
    }
    drop(live.app);
}

pub(super) fn launch_credentials(
    sandbox: &Sandbox,
    request: &TakeRequest,
) -> crate::credentials::LaunchCredentials {
    crate::credentials::resolve_launch(
        Some(&sandbox.credential_dir()),
        sandbox.env_key().as_deref(),
        |key| {
            let endpoint = request
                .live
                .as_ref()
                .map(|live| live.endpoint.clone())
                .unwrap_or_else(|| unmei_engine::DEFAULT_ENDPOINT.to_string());
            crate::keiko::decide::live_client(&endpoint, key)
        },
    )
}

pub(super) fn runtime_config(
    sandbox: &Sandbox,
    request: &TakeRequest,
    resolver: Arc<KeikoResolver>,
) -> RuntimeConfig {
    RuntimeConfig::new(
        sandbox.pack_root().to_path_buf(),
        Some(resolver as Arc<dyn unmei_engine::DecisionResolver>),
    )
    .with_dev_mode(request.case.dev())
    .with_asset_root(sandbox.asset_root().to_path_buf())
    .with_reference_look(request.reference_look)
    .with_speaker_styles(!request.layout || request.sample.is_some())
}

pub(super) fn new_rendered(app: &mut App, request: &TakeRequest) -> render::Rendered {
    let (frames, naming) = match &request.frames {
        Some(dir) => (dir.clone(), render::Naming::Exact),
        None => (
            render::frames_beside(request.original_pack, &request.case_file),
            render::Naming::Ordinal,
        ),
    };
    render::Rendered::new(app, frames, naming)
}

#[allow(clippy::too_many_arguments)]
fn build_new_app(
    key: &AppKey,
    sandbox: &Sandbox,
    request: &TakeRequest,
    session_log: SessionLogResult,
    key_check: KeyCheckChannel,
    asset_faults: SharedAssetFaults,
    resolver: Arc<KeikoResolver>,
    setup: &mut Option<Setup>,
) -> (App, Option<render::Rendered>) {
    let _build = key.rendered.then(render::build_lock);
    let launch = launch_credentials(sandbox, request);
    let config = runtime_config(sandbox, request, resolver);
    let mut app = if key.layout {
        crate::composition::keiko_app_layout(
            config,
            session_log,
            crate::credentials::ClipboardPort::Memory(None),
            key_check,
            crate::DecisionFactory { builder: None },
            asset_faults,
        )
    } else if key.rendered {
        crate::composition::keiko_app_rendered(
            config,
            session_log,
            crate::credentials::ClipboardPort::Memory(None),
            key_check,
            crate::DecisionFactory { builder: None },
            asset_faults,
        )
    } else {
        crate::composition::keiko_app(
            config,
            session_log,
            crate::credentials::ClipboardPort::Memory(None),
            key_check,
            crate::DecisionFactory { builder: None },
            asset_faults,
        )
    };
    app.insert_resource(crate::credentials::StartupCredentials {
        state: launch.state,
        warning: launch.warning,
    });
    if let Some(sample) = &request.stage_positions {
        app.insert_resource(crate::presentation::play::StagePositionsPreview {
            npc_id: sample.npc_id.clone(),
            pose: sample.pose.clone(),
        });
    }
    if let Some(setup) = setup.take() {
        setup(&mut app);
    }
    #[cfg(test)]
    apply_test_hook(&mut app);
    let mut render = None;
    if key.rendered {
        app.finish();
        render = Some(new_rendered(&mut app, request));
    }
    (app, render)
}

pub fn run(request: TakeRequest) -> TakeResult {
    Session::new().run(request)
}

#[cfg(test)]
pub(crate) fn run_with(request: TakeRequest, plugins: Vec<impl Plugin>) -> TakeResult {
    Session::with_setup(move |app| {
        for plugin in plugins {
            app.add_plugins(plugin);
        }
    })
    .run(request)
}
