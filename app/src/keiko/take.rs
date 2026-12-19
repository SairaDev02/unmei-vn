//! One take: a sandbox, a player app, a manual clock, the settle rule and a
//! panic boundary (spec §4). A [`Session`] keeps an app for a mode and resets
//! its world to each case's start; a single take builds and drops one.
//!
//! A take executes one case from its first line to its last. It never touches
//! the original pack, the user's sidecars or a credential file outside its own
//! sandbox.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use unmei_engine::keiko::{Case, Expect, Step};

use super::assert::evaluate;
use super::decide::KeikoResolver;
use super::finding::{rules, Finding, Location};
use super::observe::{LogLine, Observation};
use super::steps::{apply, Applied, FRAME};
use crate::Runtime;

mod sample;
mod session;
mod settle;
mod stage_sample;
mod support;
use settle::settle;
use support::*;

#[cfg(test)]
pub(crate) use session::run_with;
pub use session::{run, Session};

/// A live run's client, built from the environment key only.
#[derive(Clone)]
pub struct Live {
    pub key: String,
    pub endpoint: String,
}

pub(crate) use request::{TakeRequest, TakeResult};
mod request;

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
    if let Some(sample) = &request.sample {
        sample::hold(app, sample);
    }
    if let Some(sample) = &request.stage_background {
        stage_sample::hold(app, sample);
    }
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

#[cfg(test)]
pub(crate) use support::with_test_hook;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod walk_tests;

#[cfg(test)]
mod onscreen_tests;
