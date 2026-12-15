//! One take: a sandbox, a fresh windowless app, a manual clock, the settle rule
//! and a panic boundary (spec §4).
//!
//! A take executes one case from its first line to its last. It never touches
//! the original pack, the user's sidecars or a credential file outside its own
//! sandbox.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use unmei_engine::keiko::{Case, Expect, Fault, Step};

use super::assert::evaluate;
use super::decide::KeikoResolver;
use super::finding::{rules, Finding, Location};
use super::observe::{observe, LogLine, Observation};
use super::sandbox::Sandbox;
use super::steps::{apply, Applied, FRAME};
use crate::failure::{SessionLog, SessionLogResult};
use crate::{Runtime, RuntimeConfig};

mod settle;
mod support;
use settle::settle;
use support::*;

/// A live run's client, built from the environment key only.
#[derive(Clone)]
pub struct Live {
    pub key: String,
    pub endpoint: String,
}

pub(crate) use request::{TakeRequest, TakeResult};
mod request;

/// Run one take.
pub fn run(request: TakeRequest) -> TakeResult {
    run_with(
        request,
        #[cfg(test)]
        Vec::<NoExtraPlugin>::new(),
    )
}

/// The take's one body. A test build adds extra plugins to the composed app
/// before its first frame, which is how a lib test reaches the rules a shipping
/// take cannot install (spec §15 rules 23 and 24). The parameter does not exist
/// in a non-test build, so the player and `unmei-play` gain no fault hook.
fn run_with(request: TakeRequest, #[cfg(test)] plugins: Vec<impl Plugin>) -> TakeResult {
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
                observation: super::observe::empty(),
                records: Vec::new(),
                log: Vec::new(),
                kept: None,
                live: false,
                surfaces: Vec::new(),
            }
        }
    };

    let setup = prepare(&sandbox, request.case, request.original_pack);
    if let Err(finding) = setup {
        let kept = sandbox.finish(request.keep);
        return TakeResult {
            outcome: Err(finding),
            observation: super::observe::empty(),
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
    let key_check_release = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let key_check = crate::KeyCheckChannel {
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
    let asset_faults = Arc::new(super::assets::AssetFaults::of(faults.iter()));
    let mut state = TakeState {
        observation: super::observe::empty(),
        records: Vec::new(),
        log_cursor: 0,
        all_log: Vec::new(),
        clock,
        timed: Arc::new(AtomicU64::new(0)),
        live: live_marked.clone(),
        resolver,
        key_check_release,
        render: None,
        revealed: None,
    };

    // The app owns the open session-log file, and Kira's backend (in every app
    // that has one) holds the audio device. Both must be gone before the
    // sandbox is deleted, or Windows refuses to remove a folder whose file is
    // still open. A take installs no audio backend at all (spec §4.1).
    // Only a case that draws pays for the renderer, and only a machine with a
    // fallback adapter can build one at all (spec §13).
    let rendered = !request.layout
        && (request.draw || super::render::draws(request.case))
        && super::render::available();
    let mut surfaces: Vec<crate::layout::snapshot::LaidOut> = Vec::new();
    let outcome = 'run: {
        let built = catch_unwind(AssertUnwindSafe(|| {
            let _build = rendered.then(super::render::build_lock);
            // The launch credential read is the read-only seam `main` uses, pointed at
            // the take's own config dir: an `env-key` fixture wins, then a `credential`
            // fixture, and an absent file is the offline posture (spec §7.1).
            let launch = crate::credentials::resolve_launch(
                Some(&sandbox.credential_dir()),
                sandbox.env_key().as_deref(),
                |key| {
                    let endpoint = request
                        .live
                        .as_ref()
                        .map(|live| live.endpoint.clone())
                        .unwrap_or_else(|| unmei_engine::DEFAULT_ENDPOINT.to_string());
                    super::decide::live_client(&endpoint, key)
                },
            );
            let config = RuntimeConfig::new(
                sandbox.pack_root().to_path_buf(),
                Some(state.resolver.clone() as Arc<dyn unmei_engine::DecisionResolver>),
            )
            .with_dev_mode(request.case.dev())
            .with_asset_root(sandbox.asset_root().to_path_buf())
            .with_reference_look(request.reference_look);
            let mut app = if request.layout {
                crate::composition::keiko_app_layout(
                    config,
                    session_log,
                    crate::credentials::ClipboardPort::Memory(None),
                    key_check,
                    crate::DecisionFactory { builder: None },
                    asset_faults,
                )
            } else if rendered {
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
            // The launch read is preloaded, so the sandbox's credential fixture and
            // the `env-key` fixture are what the app sees (spec §7.1).
            app.insert_resource(crate::credentials::StartupCredentials {
                state: launch.state,
                warning: launch.warning,
            });
            #[cfg(test)]
            for plugin in plugins {
                app.add_plugins(plugin);
            }
            #[cfg(test)]
            support::apply_test_hook(&mut app);
            if rendered {
                // A rendered app's plugins are finished before its first frame, as
                // `App::run` does: the renderer's resources are unpacked there.
                app.finish();
                // Frames land beside the real pack unless the caller chose a folder,
                // so they outlive the take without `--keep` (spec §13).
                let (frames, naming) = match &request.frames {
                    Some(dir) => (dir.clone(), super::render::Naming::Exact),
                    None => (
                        super::render::frames_beside(request.original_pack, &request.case_file),
                        super::render::Naming::Ordinal,
                    ),
                };
                state.render = Some(super::render::Rendered::new(&mut app, frames, naming));
            }
            app
        }))
        .map_err(|payload| panic_finding(payload, &request));
        let mut app = match built {
            Ok(app) => app,
            Err(finding) => break 'run Err(finding),
        };
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            boot(&mut app, &mut state, &request)?;
            check_focus(&mut app, &mut state, &request, Location::File)?;
            for step in &request.case.steps {
                step_once(&mut app, &mut state, &request, &step.step, step.line)?;
                check_focus(&mut app, &mut state, &request, Location::Line(step.line))?;
            }
            // A key still held when the take ends is released.
            release_held(&mut app);
            Ok::<(), Finding>(())
        }))
        .unwrap_or_else(|payload| Err(panic_finding(payload, &request)));
        state.observation = observe(&mut app, Vec::new(), state.live.load(Ordering::Relaxed));
        if request.layout {
            let owned: std::collections::BTreeSet<String> = app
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
            surfaces = crate::layout::snapshot::take(app.world_mut(), |id| owned.contains(id));
        }
        let _teardown = rendered.then(super::render::build_lock);
        if rendered {
            if let Some(device) = app
                .world()
                .get_resource::<bevy::render::renderer::RenderDevice>()
            {
                let _ = device.poll(bevy::render::render_resource::PollType::wait_indefinitely());
            }
        }
        drop(app);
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

pub(super) struct TakeState {
    observation: Observation,
    records: Vec<Observation>,
    log_cursor: usize,
    all_log: Vec<LogLine>,
    clock: Arc<AtomicU64>,
    timed: Arc<AtomicU64>,
    live: Arc<std::sync::atomic::AtomicBool>,
    resolver: Arc<KeikoResolver>,
    key_check_release: Arc<std::sync::atomic::AtomicBool>,
    /// The rendered composition, when the case asks for a frame or a click and
    /// the machine has a software rasterizer (spec §13).
    render: Option<super::render::Rendered>,
    /// The focus a `click <control>` or rect assertion left after its reveal
    /// scrolled the view. While the focus stays there the view is Keiko's, not
    /// the player's, so the check's visibility half waits (spec §4.3).
    revealed: Option<crate::menu::MenuFocus>,
}

/// Boot the app and settle on the first surface (spec §4.3), then honour a
/// `start` header by reaching the scene top through the Timeline's own restart
/// seam (spec §12).
fn boot(app: &mut App, state: &mut TakeState, request: &TakeRequest) -> Result<(), Finding> {
    frame(app, &state.timed, &state.clock, Duration::ZERO);
    settle(app, state, request)?;
    if request.case.start_scene().is_some() {
        start_at_scene(app, state, request)?;
        settle(app, state, request)?;
    }
    Ok(())
}

/// The focus check after boot and after every step (spec §4.3). A take that
/// draws also checks that the focus is in view.
fn check_focus(
    app: &mut App,
    state: &mut TakeState,
    request: &TakeRequest,
    path: Location,
) -> Result<(), Finding> {
    let hidden = super::controls::hidden_focus(app.world()).or_else(|| {
        state.render.as_ref()?;
        let focus = focus_of(app);
        if state.revealed.is_some() && state.revealed == focus {
            return None;
        }
        state.revealed = None;
        super::render::offscreen_focus(app.world_mut())
    });
    match hidden {
        None => Ok(()),
        Some(message) => Err(Finding::new(
            request.case_file.clone(),
            path,
            rules::FOCUS_HIDDEN,
            message,
        )),
    }
}

/// `start <scene>` with the `state` overrides: enter play, then replace the
/// position through the one restart recipe the Timeline uses.
fn start_at_scene(
    app: &mut App,
    state: &mut TakeState,
    request: &TakeRequest,
) -> Result<(), Finding> {
    let fail = |message: String| {
        Finding::new(
            request.case_file.clone(),
            Location::File,
            rules::CASE_REFERENCE,
            message,
        )
    };
    let scene = request
        .case
        .start_scene()
        .expect("a start header")
        .to_string();

    if let Some(why) = support::missing_title(app.world()) {
        return Err(fail(format!("boot settled without the title: {why}")));
    }
    // Enter play through the title's own New Game, so the live session the menu
    // keeps is real.
    let mut frame_run = |app: &mut App| frame(app, &state.timed, &state.clock, Duration::ZERO);
    super::steps::apply(app, &Step::NewGame, &mut frame_run, &state.resolver, None)
        .map_err(|finding| fail(finding.message))?;
    settle(app, state, request)?;

    let mut start_state = request.pack.state.clone();
    for (key, value) in request.case.state_overrides() {
        let parsed = unmei_engine::keiko::parse_state_value(value)
            .ok_or_else(|| fail(format!("`{value}` is not a state value for `{key}`")))?;
        start_state.insert(key.to_string(), parsed);
    }
    let scene_for_start = scene.clone();
    let outcome =
        app.world_mut()
            .run_system_once(move |mut session: crate::session::SessionInput| {
                let mut transitions = session.transitions();
                matches!(
                    transitions.restart_scene_with_state(&scene_for_start, start_state.clone()),
                    crate::session::RestartOutcome::Restarted
                )
            });
    match outcome {
        Ok(true) => Ok(()),
        _ => Err(fail(format!("scene `{scene}` could not be started"))),
    }
}

/// Apply one step, settle where the spec says to, and evaluate an assertion.
fn step_once(
    app: &mut App,
    state: &mut TakeState,
    request: &TakeRequest,
    step: &Step,
    line: usize,
) -> Result<(), Finding> {
    // The two fault-step releases act on the take's own fault state before the
    // step is applied like any other.
    match step {
        Step::ReleaseKeyCheck => state.key_check_release.store(true, Ordering::Relaxed),
        Step::Unblock(target) => {
            let pack_root = app
                .world()
                .get_resource::<Runtime>()
                .map(|runtime| runtime.pack_root.clone());
            if let Some(pack_root) = pack_root {
                let path = write_target_path_root(&pack_root, *target);
                let _ = std::fs::remove_dir_all(blocked_write_temp(path, *target));
            }
        }
        _ => {}
    }
    let resolver = state.resolver.clone();
    let mut frame_run = |app: &mut App| frame(app, &state.timed, &state.clock, Duration::ZERO);
    let applied =
        apply(app, step, &mut frame_run, &resolver, state.render.as_mut()).map_err(|finding| {
            let mut finding = finding;
            finding.file = request.case_file.clone();
            finding.path = Location::Line(line);
            finding
        })?;
    match applied {
        Applied::Input => settle_with_step(app, state, request, line)?,
        Applied::Wait(duration) => {
            for _ in 0..frames_for(duration) {
                frame(app, &state.timed, &state.clock, FRAME);
            }
            settle_with_step(app, state, request, line)?;
        }
        Applied::Assert(expect) => {
            observe_step(app, state);
            let drawn = state.render.is_some();
            evaluate(&expect, &state.observation, &state.all_log, app, drawn).map_err(
                |finding| {
                    let mut finding = finding;
                    finding.file = request.case_file.clone();
                    finding.path = Location::Line(line);
                    finding
                },
            )?;
        }
    }
    let reveals = matches!(
        step,
        Step::Click(unmei_engine::keiko::Click::Control(_))
            | Step::Expect(Expect::ControlRect { .. })
    );
    if reveals && state.render.is_some() {
        state.revealed = focus_of(app);
    }
    Ok(())
}

fn focus_of(app: &App) -> Option<crate::menu::MenuFocus> {
    app.world()
        .get_resource::<crate::menu::MenuState>()
        .map(|menu| menu.focus)
}

/// One frame of the take's clock. Only this function moves time.
fn frame(app: &mut App, timed: &AtomicU64, clock: &AtomicU64, delta: Duration) {
    let delta = if delta.is_zero() {
        Duration::ZERO
    } else {
        // 1/60 s is not a whole number of nanoseconds, so the frame's length
        // alternates by one nanosecond: frame n ends at exactly `n * 1e9 / 60`
        // ns, which keeps both the take's clock and Bevy's own `Time` exact.
        // Summing a truncated 16,666,666 ns delta would leave `wait 2s` a
        // nanosecond short of the auto dwell (spec §3.4, §4.3).
        let frames = timed.fetch_add(1, Ordering::Relaxed) + 1;
        let total = frames * NANOS_PER_FRAME / 60;
        let previous = (frames - 1) * NANOS_PER_FRAME / 60;
        clock.store(total, Ordering::Relaxed);
        Duration::from_nanos(total - previous)
    };
    app.insert_resource(TimeUpdateStrategy::ManualDuration(delta));
    app.update();
}

/// One frame of the take's clock in nanoseconds, as `n * 1e9 / 60`.
const NANOS_PER_FRAME: u64 = 1_000_000_000;

/// One step's expectation, exposed for the take's tests.
pub fn expects(case: &Case) -> Vec<&Expect> {
    case.steps
        .iter()
        .filter_map(|line| match &line.step {
            Step::Expect(expect) => Some(expect),
            _ => None,
        })
        .collect()
}

/// The plugin `run`'s shipping call site stands in with: none. A test passes
/// its own to `run_with` instead.
#[cfg(test)]
struct NoExtraPlugin;

#[cfg(test)]
impl Plugin for NoExtraPlugin {
    fn build(&self, _app: &mut App) {}
}

#[cfg(test)]
pub(crate) use support::with_test_hook;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod walk_tests;

#[cfg(test)]
mod onscreen_tests;
