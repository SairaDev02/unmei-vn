//! Seeded deterministic interleavings over a headless app for the live-session
//! decision lifecycle (ADR 0008, ADR 0009, ADR 0012).
//!
//! Fixed seeds drive random schedules of real input and real slot files over a
//! small fixture pack: advancing a say-line to the decision park, opening and
//! closing the Esc overlay before or after the fake [`DecisionResolver`]
//! answers, loading through the overlay's Load cards (`LoadOrigin::Menu`) and
//! the F9 developer shortcut (`LoadOrigin::DevShortcut`) with a valid, missing
//! or corrupt slot, and restarting the scene from the Timeline while a request
//! is in flight or an answer is held.
//!
//! Every step asserts the observable invariants:
//!
//! - a completed answer that arrives while the overlay is open is held and not
//!   applied, and no answer is ever applied while the overlay stays open;
//! - any accepted replacement (a loaded slot or a restarted scene) leaks no
//!   in-flight (`PendingDecision`) or held (`HeldDecision`) state, and a
//!   restored decision park re-fires exactly one fresh request;
//! - a refused or missing load leaves the active session, the in-flight
//!   request, the held answer and the autosave file exactly as they were;
//! - the autosave is written only by a model answer, never by the author
//!   fallback and never while an answer is held, and it matches the parked
//!   position it captured.
//!
//! The schedules also race the overlay's cached slot status against the file
//! on disk (`OverlayRace`): the overlay opens on a readable card and the file
//! is then corrupted or removed underneath it, so the menu-origin refusal path
//! is exercised alongside the valid one.
//!
//! The harness drives the app's real systems: `RuntimeCorePlugin` over
//! `MinimalPlugins`, `ButtonInput` key presses, the real overlay focus/action
//! path and the real slot read/restore recipes. The simulation uses fixed
//! seeds, no wall-clock sleeps (frame pumping yields the scheduler between
//! frames and the fake resolver is released by the schedule) and no
//! regressions files. A failing step replays its seed, step index and command
//! in the panic output.
//!
//! Visibility limitation: the app's skip and auto comfort clocks, the pending
//! autosave flag and the read-log flush request are crate-private resources
//! that an integration test cannot read. This suite observes them only through
//! public effects (the runner's park, `PendingDecision`, `HeldDecision`, the
//! overlay state and the autosave file); the reset-on-replacement rules for
//! the private clocks are modelled in `formal/SessionTransitionOwnership.tla`
//! and pinned by the in-crate session tests.

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use bevy::input::ButtonInput;
use bevy::prelude::*;
use tempfile::TempDir;
use unmei_app::menu::{live_session, MenuFocus, MenuMode, MenuState, MenuView};
use unmei_app::read_log::ReadLogState;
use unmei_app::{HeldDecision, PendingDecision, Runtime, RuntimeConfig, RuntimeCorePlugin};
use unmei_engine::save::{
    list_slots, read_slot, save_path_for, write_slot, SaveFile, Slot, SlotStatus, StagingState,
    SAVE_VERSION,
};
use unmei_engine::{
    DecisionConfig, DecisionError, DecisionResolver, Pack, ResolvedDecision, ScriptRunner,
    StateValue, Wait,
};

const PACK_RON: &str = r#"(
    name: "dst session decisions",
    entry: "start",
    scenes: ["start"],
)"#;

const STATE_RON: &str = r#"(
    met_ace: false,
)"#;

const NPC_RON: &str = r#"(
    id: "ace",
    name: "Ace",
    model: "fixture/model",
    decisions: {
        "greet": (
            instructions: "How does Ace greet the player?",
            state_keys: ["met_ace"],
            criteria: {
                "warm": "A warm greeting.",
                "cold": "A cold greeting.",
            },
            fallback: "cold",
        ),
    },
)"#;

const START_SCENE: &str = r#"# scenes/start.unmei
Narrator: The gate is shut.
decide ace.greet -> reply

label reply.warm
set met_ace = true
Ace: Warm landing.
jump start

label reply.cold
Ace: Cold landing.
jump start
"#;

const SEEDS: [u64; 8] = [
    0x7365_7373_696f_6e01,
    0x7365_7373_696f_6e02,
    0x00c0_ffee_0000_0011,
    0x5eed_5eed_5eed_5eed,
    0xdead_beef_cafe_f00d,
    0x0f0f_0f0f_0f0f_0f0f,
    0x0123_4567_89ab_cdef,
    0xface_feed_beef_0001,
];

const STEPS: usize = 120;

const PUMP_LIMIT: usize = 200_000;

const MAX_HELD_ANSWER_FRAMES: usize = 4;

/// SplitMix64: a seed fully determines the schedule.
struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        Rng { state: seed }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}

#[derive(Clone, Copy, Debug)]
enum SeedKind {
    ValidSay,
    ValidDecision,
    CorruptRon,
    ForeignScene,
    VersionZero,
    VersionFuture,
    Absent,
}

const SEED_KINDS: [SeedKind; 7] = [
    SeedKind::ValidSay,
    SeedKind::ValidDecision,
    SeedKind::CorruptRon,
    SeedKind::ForeignScene,
    SeedKind::VersionZero,
    SeedKind::VersionFuture,
    SeedKind::Absent,
];

#[derive(Clone, Copy, Debug)]
enum Answer {
    ModelWarm,
    FallbackCold,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Advance,
    Escape,
    DevLoad,
    MenuLoad(usize),
    OverlayRace(usize, SeedKind),
    RestartScene,
    Seed(usize, SeedKind),
    Release(Answer),
}

const RACE_KINDS: [SeedKind; 5] = [
    SeedKind::CorruptRon,
    SeedKind::Absent,
    SeedKind::ForeignScene,
    SeedKind::VersionZero,
    SeedKind::VersionFuture,
];

fn next_step(rng: &mut Rng) -> Step {
    match rng.below(30) {
        0..=3 => Step::Seed(rng.below(3) as usize, SEED_KINDS[rng.below(7) as usize]),
        4..=7 => Step::Escape,
        8..=12 => Step::Advance,
        13..=17 => Step::Release(if rng.below(2) == 0 {
            Answer::ModelWarm
        } else {
            Answer::FallbackCold
        }),
        18..=20 => Step::DevLoad,
        21..=23 => Step::MenuLoad(rng.below(4) as usize),
        24..=26 => Step::OverlayRace(rng.below(3) as usize, RACE_KINDS[rng.below(5) as usize]),
        27..=28 => Step::RestartScene,
        _ => Step::Seed(rng.below(3) as usize, SEED_KINDS[rng.below(7) as usize]),
    }
}

#[derive(Default)]
struct FakeState {
    released: AtomicBool,
    answer: Mutex<Option<ResolvedDecision>>,
    waker: Mutex<Option<Waker>>,
    calls: AtomicUsize,
    dropped: AtomicUsize,
}

/// A jointly-controllable, network-free [`DecisionResolver`]: the app spawns it
/// exactly as it spawns the concrete client and the schedule decides when and
/// with what answer it resolves.
#[derive(Clone, Default)]
struct FakeResolver {
    state: Arc<FakeState>,
}

impl FakeResolver {
    fn new() -> Self {
        Self::default()
    }

    fn release(&self, answer: ResolvedDecision) {
        *self.state.answer.lock().expect("the fake answer lock") = Some(answer);
        self.state.released.store(true, Ordering::SeqCst);
        if let Some(waker) = self.state.waker.lock().expect("the fake waker lock").take() {
            waker.wake();
        }
    }

    fn rearm(&self) {
        self.state.released.store(false, Ordering::SeqCst);
        *self.state.answer.lock().expect("the fake answer lock") = None;
    }

    fn calls(&self) -> usize {
        self.state.calls.load(Ordering::SeqCst)
    }
}

struct FakeFuture {
    state: Arc<FakeState>,
    answered: bool,
}

impl Future for FakeFuture {
    type Output = ResolvedDecision;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<ResolvedDecision> {
        if self.state.released.load(Ordering::SeqCst) {
            self.answered = true;
            let answer = self
                .state
                .answer
                .lock()
                .expect("the fake answer lock")
                .take()
                .expect("a released request carries its answer");
            return Poll::Ready(answer);
        }
        *self.state.waker.lock().expect("the fake waker lock") = Some(cx.waker().clone());
        if self.state.released.load(Ordering::SeqCst) {
            self.answered = true;
            let answer = self
                .state
                .answer
                .lock()
                .expect("the fake answer lock")
                .take()
                .expect("a released request carries its answer");
            return Poll::Ready(answer);
        }
        Poll::Pending
    }
}

impl Drop for FakeFuture {
    fn drop(&mut self) {
        if !self.answered {
            self.state.dropped.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl DecisionResolver for FakeResolver {
    fn resolve<'a>(
        &'a self,
        _model: &'a str,
        _question_id: &'a str,
        _config: &'a DecisionConfig,
        _state: &'a HashMap<String, StateValue>,
    ) -> Pin<Box<dyn Future<Output = ResolvedDecision> + Send + 'a>> {
        self.state.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(FakeFuture {
            state: self.state.clone(),
            answered: false,
        })
    }
}

fn model_answer(action: &str) -> ResolvedDecision {
    ResolvedDecision {
        action: action.to_string(),
        model: Some("fixture/model".to_string()),
        confidence: Some(0.9),
        fallback_reason: None,
    }
}

fn fallback_answer(action: &str) -> ResolvedDecision {
    ResolvedDecision {
        action: action.to_string(),
        model: None,
        confidence: None,
        fallback_reason: Some(DecisionError::Http),
    }
}

fn write_fixture(root: &Path) {
    let files = [
        ("pack.ron", PACK_RON),
        ("state.ron", STATE_RON),
        ("npcs/ace.ron", NPC_RON),
        ("scenes/start.unmei", START_SCENE),
    ];
    for (relative, content) in files {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().expect("nested fixture path"))
            .expect("create fixture directory");
        std::fs::write(path, content).expect("write fixture file");
    }
}

/// The observable script position the reference checks compare.
#[derive(Clone, Debug, PartialEq)]
struct Park {
    scene: String,
    pc: usize,
    wait: Option<Wait>,
    state: HashMap<String, StateValue>,
}

fn park(app: &App) -> Park {
    let runtime = app.world().resource::<Runtime>();
    Park {
        scene: runtime.runner.scene_id().to_string(),
        pc: runtime.runner.pc(),
        wait: runtime.runner.wait().cloned(),
        state: runtime.runner.state().clone(),
    }
}

fn save_park(save: &SaveFile) -> Park {
    Park {
        scene: save.scene_id.clone(),
        pc: save.pc,
        wait: save.wait.clone(),
        state: save.state.clone(),
    }
}

fn pack(app: &App) -> &Pack {
    app.world().resource::<Runtime>().runner.pack()
}

fn pending(app: &App) -> bool {
    app.world().resource::<PendingDecision>().0.is_some()
}

fn held(app: &App) -> bool {
    app.world().resource::<HeldDecision>().0.is_some()
}

fn menu(app: &App) -> &MenuState {
    app.world().resource::<MenuState>()
}

fn menu_mut(app: &mut App) -> Mut<'_, MenuState> {
    app.world_mut().resource_mut::<MenuState>()
}

fn notice_showing(app: &App) -> bool {
    app.world()
        .resource::<unmei_app::failure::Notice>()
        .is_showing()
}

fn autosave_path(app: &App) -> std::path::PathBuf {
    save_path_for(pack(app), Slot::Autosave)
}

fn autosave_bytes(app: &App) -> Option<Vec<u8>> {
    std::fs::read(autosave_path(app)).ok()
}

fn actual_statuses(app: &App) -> Vec<SlotStatus> {
    list_slots(pack(app))
        .into_iter()
        .map(|info| info.status)
        .collect()
}

fn slot_status(app: &App, slot: Slot) -> SlotStatus {
    list_slots(pack(app))
        .into_iter()
        .find(|info| info.slot == slot)
        .expect("slot is in Slot::ALL")
        .status
}

fn press(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
}

/// Pump frames, yielding the CPU between them, until `condition` holds. No
/// wall-clock sleep or deadline is involved: the bound is an iteration count so
/// the schedule stays deterministic.
fn pump_until(app: &mut App, condition: impl Fn(&App) -> bool) -> bool {
    for _ in 0..PUMP_LIMIT {
        app.update();
        if condition(app) {
            return true;
        }
        std::thread::yield_now();
    }
    false
}

fn valid_say_save(pack: &Pack) -> SaveFile {
    let mut runner = ScriptRunner::new(pack.clone());
    let outcome = runner.run().expect("the fixture entry parks on a say");
    let mut staging = StagingState::default();
    staging.apply_all(&outcome.staged);
    let mut save = SaveFile::capture(&runner, &staging);
    save.saved_at = Some(1_700_000_000);
    save
}

fn valid_decision_save(pack: &Pack) -> SaveFile {
    let mut runner = ScriptRunner::new(pack.clone());
    runner.run().expect("the fixture entry parks on a say");
    runner.advance_say().expect("the entry say advances");
    let outcome = runner.run().expect("the fixture parks on its decision");
    assert!(
        matches!(outcome.wait, Some(Wait::Decision { .. })),
        "the fixture's second park is the decision"
    );
    let mut staging = StagingState::default();
    staging.apply_all(&outcome.staged);
    let mut save = SaveFile::capture(&runner, &staging);
    save.saved_at = Some(1_700_000_001);
    save
}

struct Harness {
    app: App,
    fake: FakeResolver,
    cached: Vec<SlotStatus>,
    held_answer: Option<Answer>,
    _dir: TempDir,
}

impl Harness {
    fn boot(seed: u64) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let pack_root = dir.path().join("pack");
        write_fixture(&pack_root);
        let fake = FakeResolver::new();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::ZERO,
            ))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .insert_resource(
                RuntimeConfig::new(pack_root, Some(Arc::new(fake.clone()))).with_dev_mode(true),
            )
            .add_plugins(RuntimeCorePlugin);
        app.update();
        app.world_mut().resource_mut::<MenuState>().focus = MenuFocus::TitleNewGame;
        press(&mut app, KeyCode::Enter);
        assert!(
            !menu(&app).open,
            "New Game must close the title and enter play (seed 0x{seed:016x})"
        );
        assert!(
            live_session(menu(&app)),
            "play entry sets the live-session marker"
        );
        assert!(
            app.world().resource::<ReadLogState>().is_visited("start"),
            "the entry scene is visited once play enters"
        );
        let cached = actual_statuses(&app);
        Harness {
            app,
            fake,
            cached,
            held_answer: None,
            _dir: dir,
        }
    }

    fn check_invariants(&self) {
        let held_flag = held(&self.app);
        let pending_flag = pending(&self.app);
        let current = park(&self.app);
        if held_flag {
            assert!(
                menu(&self.app).open,
                "a held answer exists only while the overlay is open"
            );
            assert!(
                !pending_flag,
                "a completed held answer leaves no in-flight request"
            );
            assert!(
                matches!(current.wait, Some(Wait::Decision { .. })),
                "a held answer is unapplied: the runner stays parked on the decision, got {:?}",
                current.wait
            );
        }
        if pending_flag {
            assert!(
                matches!(current.wait, Some(Wait::Decision { .. })),
                "an in-flight request exists only on a decision park, got {:?}",
                current.wait
            );
        }
    }

    fn assert_autosave_matches_runner(&self) {
        let runtime = self.app.world().resource::<Runtime>();
        let save = read_slot(runtime.runner.pack(), Slot::Autosave)
            .expect("the autosave written by a model answer reads");
        assert_eq!(save.scene_id, runtime.runner.scene_id());
        assert_eq!(save.pc, runtime.runner.pc());
        assert_eq!(save.wait, runtime.runner.wait().cloned());
        assert_eq!(save.state, *runtime.runner.state());
        assert!(save.saved_at.is_some(), "the app stamps the autosave");
        assert_eq!(
            save.version, SAVE_VERSION,
            "the autosave carries the current save version"
        );
    }

    fn assert_landed(&self, expected_text: &str) {
        let current = park(&self.app);
        assert_eq!(current.scene, "start");
        match &current.wait {
            Some(Wait::Say { speaker, text }) => {
                assert_eq!(speaker, "Ace");
                assert_eq!(text, expected_text);
            }
            other => panic!("expected the authored landing say, got {other:?}"),
        }
    }

    fn apply(&mut self, step: Step) {
        match step {
            Step::Advance => self.advance(),
            Step::Escape => self.escape(),
            Step::DevLoad => self.dev_load(),
            Step::MenuLoad(index) => self.menu_load(index),
            Step::OverlayRace(index, kind) => self.overlay_race(index, kind),
            Step::RestartScene => self.restart_scene(),
            Step::Seed(index, kind) => self.seed(index, kind),
            Step::Release(answer) => self.release(answer),
        }
        self.check_invariants();
    }

    fn advance(&mut self) {
        if menu(&self.app).open {
            return;
        }
        let before = park(&self.app);
        let before_auto = autosave_bytes(&self.app);
        let was_say = matches!(before.wait, Some(Wait::Say { .. }));
        press(&mut self.app, KeyCode::Space);
        let after = park(&self.app);
        assert_eq!(
            autosave_bytes(&self.app),
            before_auto,
            "advancing a say-line never arms an autosave in this fixture"
        );
        if was_say {
            assert_ne!(after, before, "Space advances the parked say-line");
            assert_eq!(
                after.state, before.state,
                "this fixture sets no state between the entry say, the decision and the end"
            );
        } else {
            assert_eq!(
                after, before,
                "Space is inert off a say-park, was {:?}",
                before.wait
            );
        }
    }

    fn escape(&mut self) {
        let was_open = menu(&self.app).open;
        let before = park(&self.app);
        let before_pending = pending(&self.app);
        let before_held = held(&self.app);
        if was_open {
            assert_eq!(
                held(&self.app),
                self.held_answer.is_some(),
                "the model tracks every held answer"
            );
        }
        let before_auto = autosave_bytes(&self.app);
        press(&mut self.app, KeyCode::Escape);
        if !was_open {
            assert!(menu(&self.app).open, "Escape opens the overlay in play");
            assert_eq!(menu(&self.app).view, MenuView::Slots);
            assert_eq!(menu(&self.app).mode, MenuMode::Save);
            assert_eq!(
                park(&self.app),
                before,
                "opening the overlay touches no session state"
            );
            assert_eq!(pending(&self.app), before_pending);
            assert_eq!(held(&self.app), before_held);
            assert_eq!(autosave_bytes(&self.app), before_auto);
            self.cached = actual_statuses(&self.app);
            return;
        }
        assert!(
            !menu(&self.app).open,
            "Escape closes the overlay from the slots view"
        );
        match self.held_answer.take() {
            Some(Answer::ModelWarm) => {
                assert!(
                    !held(&self.app),
                    "resume applies and clears the held answer"
                );
                assert!(!pending(&self.app));
                self.assert_landed("Warm landing.");
                assert_eq!(
                    park(&self.app).state.get("met_ace"),
                    Some(&StateValue::Bool(true)),
                    "the warm label's state change is applied on resume"
                );
                self.assert_autosave_matches_runner();
            }
            Some(Answer::FallbackCold) => {
                assert!(
                    !held(&self.app),
                    "resume applies and clears the held fallback"
                );
                assert!(!pending(&self.app));
                self.assert_landed("Cold landing.");
                assert_eq!(
                    park(&self.app).state.get("met_ace"),
                    before.state.get("met_ace"),
                    "the cold label sets no state"
                );
                assert_eq!(
                    autosave_bytes(&self.app),
                    before_auto,
                    "a held fallback author answer writes no autosave"
                );
            }
            None => {
                assert_eq!(
                    park(&self.app),
                    before,
                    "closing the overlay with nothing held touches no position"
                );
                assert_eq!(autosave_bytes(&self.app), before_auto);
            }
        }
    }

    fn release(&mut self, answer: Answer) {
        if !pending(&self.app) {
            let before = park(&self.app);
            let before_held = held(&self.app);
            let before_auto = autosave_bytes(&self.app);
            let before_calls = self.fake.calls();
            self.app.update();
            assert_eq!(park(&self.app), before, "an idle frame moves nothing");
            assert_eq!(held(&self.app), before_held);
            assert_eq!(autosave_bytes(&self.app), before_auto);
            assert_eq!(
                self.fake.calls(),
                before_calls,
                "no request is spawned without a decision park"
            );
            return;
        }
        let before = park(&self.app);
        let before_auto = autosave_bytes(&self.app);
        let overlay_open = menu(&self.app).open;
        let resolved = match answer {
            Answer::ModelWarm => model_answer("warm"),
            Answer::FallbackCold => fallback_answer("cold"),
        };
        self.fake.release(resolved);
        let completed = pump_until(&mut self.app, |app| !pending(app));
        assert!(completed, "the released answer must complete");
        self.fake.rearm();

        if overlay_open {
            assert!(
                held(&self.app),
                "an answer completing under the open overlay is held"
            );
            assert_eq!(
                park(&self.app),
                before,
                "a held answer is not applied while the overlay stays open"
            );
            assert_eq!(
                autosave_bytes(&self.app),
                before_auto,
                "a held model answer writes no autosave yet"
            );
            self.held_answer = Some(answer);
        } else {
            assert!(!held(&self.app), "a closed overlay applies the answer");
            match answer {
                Answer::ModelWarm => {
                    self.assert_landed("Warm landing.");
                    assert_eq!(
                        park(&self.app).state.get("met_ace"),
                        Some(&StateValue::Bool(true)),
                        "the warm label's state change is applied"
                    );
                    self.assert_autosave_matches_runner();
                }
                Answer::FallbackCold => {
                    self.assert_landed("Cold landing.");
                    assert_eq!(
                        park(&self.app).state.get("met_ace"),
                        before.state.get("met_ace"),
                        "the cold label sets no state"
                    );
                    assert_eq!(
                        autosave_bytes(&self.app),
                        before_auto,
                        "the author fallback arms no autosave"
                    );
                }
            }
        }

        let settled_park = park(&self.app);
        let settled_held = held(&self.app);
        let settled_auto = autosave_bytes(&self.app);
        let calls_after = self.fake.calls();
        let mut frames = 0;
        while frames < MAX_HELD_ANSWER_FRAMES {
            self.app.update();
            assert!(!pending(&self.app), "a resolved decision is never retried");
            assert_eq!(park(&self.app), settled_park, "idle frames settle the park");
            assert_eq!(held(&self.app), settled_held);
            assert_eq!(
                autosave_bytes(&self.app),
                settled_auto,
                "the autosave is written at most once per model answer"
            );
            assert_eq!(
                self.fake.calls(),
                calls_after,
                "the resolved decision issues no further request"
            );
            frames += 1;
        }
    }

    fn dev_load(&mut self) {
        let overlay_open = menu(&self.app).open;
        let before = park(&self.app);
        let before_pending = pending(&self.app);
        let before_held = held(&self.app);
        let before_auto = autosave_bytes(&self.app);
        let before_notice = notice_showing(&self.app);
        let status = slot_status(&self.app, Slot::Manual(1));
        let save = match &status {
            SlotStatus::Ok { .. } => Some(read_slot(pack(&self.app), Slot::Manual(1)).expect("Ok")),
            SlotStatus::Empty | SlotStatus::Unreadable { .. } => None,
        };
        press(&mut self.app, KeyCode::F9);
        if overlay_open {
            assert!(menu(&self.app).open);
            assert_eq!(
                park(&self.app),
                before,
                "F9 is inert while the overlay is open"
            );
            assert_eq!(pending(&self.app), before_pending);
            assert_eq!(held(&self.app), before_held);
            assert_eq!(autosave_bytes(&self.app), before_auto);
            return;
        }
        match (&status, save) {
            (SlotStatus::Ok { .. }, Some(save)) => {
                assert_eq!(
                    park(&self.app),
                    save_park(&save),
                    "a valid DevShortcut load restores exactly the slot's position"
                );
                assert!(!held(&self.app), "a load discards a held answer");
                self.held_answer = None;
                assert_eq!(
                    pending(&self.app),
                    matches!(save.wait, Some(Wait::Decision { .. })),
                    "a restored decision park re-fires one fresh request, anything else leaves none"
                );
                assert_eq!(
                    autosave_bytes(&self.app),
                    before_auto,
                    "a load arms no autosave"
                );
            }
            (SlotStatus::Empty, None) => {
                assert_eq!(
                    park(&self.app),
                    before,
                    "a missing slot is a clean no-op for DevShortcut"
                );
                assert_eq!(pending(&self.app), before_pending);
                assert_eq!(held(&self.app), before_held);
                assert_eq!(autosave_bytes(&self.app), before_auto);
                assert_eq!(
                    notice_showing(&self.app),
                    before_notice,
                    "a missing DevShortcut slot reports no Notice"
                );
            }
            (SlotStatus::Unreadable { .. }, None) => {
                assert_eq!(
                    park(&self.app),
                    before,
                    "a refused DevShortcut load leaves the session untouched"
                );
                assert_eq!(
                    pending(&self.app),
                    before_pending,
                    "a refused load cancels no in-flight request"
                );
                assert_eq!(
                    held(&self.app),
                    before_held,
                    "a refused load discards no held answer"
                );
                assert_eq!(autosave_bytes(&self.app), before_auto);
            }
            _ => panic!("status and read disagreed"),
        }
    }

    fn menu_load(&mut self, index: usize) {
        if !menu(&self.app).open {
            press(&mut self.app, KeyCode::Escape);
            assert!(menu(&self.app).open, "Escape opens the overlay");
            self.cached = actual_statuses(&self.app);
        }
        self.activate_menu_load(index);
    }

    fn overlay_race(&mut self, index: usize, kind: SeedKind) {
        if menu(&self.app).open {
            self.escape();
            assert!(!menu(&self.app).open);
        }
        self.seed(index, SeedKind::ValidSay);
        press(&mut self.app, KeyCode::Escape);
        assert!(menu(&self.app).open, "Escape opens the overlay");
        self.cached = actual_statuses(&self.app);
        assert!(
            matches!(self.cached[index], SlotStatus::Ok { .. }),
            "the overlay cached the seeded slot as Ok"
        );
        self.seed(index, kind);
        assert!(
            !matches!(
                slot_status(&self.app, Slot::ALL[index]),
                SlotStatus::Ok { .. }
            ),
            "the seeded fault replaced the slot under the open overlay"
        );
        self.activate_menu_load(index);
    }

    fn activate_menu_load(&mut self, index: usize) {
        assert!(
            menu(&self.app).confirm.is_none(),
            "no schedule step leaves a confirmation pending"
        );
        if !matches!(self.cached[index], SlotStatus::Ok { .. }) {
            return;
        }
        let before = park(&self.app);
        let before_pending = pending(&self.app);
        let before_held = held(&self.app);
        let before_auto = autosave_bytes(&self.app);
        let slot = Slot::ALL[index];
        let actual = slot_status(&self.app, slot);
        let loaded = match &actual {
            SlotStatus::Ok { .. } => Some(read_slot(pack(&self.app), slot).expect("Ok")),
            SlotStatus::Empty | SlotStatus::Unreadable { .. } => None,
        };

        menu_mut(&mut self.app).focus = MenuFocus::LoadTab;
        press(&mut self.app, KeyCode::Enter);
        assert_eq!(menu(&self.app).mode, MenuMode::Load);
        menu_mut(&mut self.app).focus = MenuFocus::Card(index);
        press(&mut self.app, KeyCode::Enter);
        assert!(
            menu(&self.app).confirm.is_some(),
            "activating a cached Ok card asks for confirmation"
        );
        menu_mut(&mut self.app).focus = MenuFocus::ConfirmYes;
        press(&mut self.app, KeyCode::Enter);

        match loaded {
            Some(save) => {
                assert!(
                    !menu(&self.app).open,
                    "a successful overlay load closes the overlay"
                );
                assert_eq!(
                    park(&self.app),
                    save_park(&save),
                    "the loaded position is the exact saved position"
                );
                assert!(!held(&self.app), "a load discards a held answer");
                self.held_answer = None;
                assert_eq!(
                    pending(&self.app),
                    matches!(save.wait, Some(Wait::Decision { .. })),
                    "a restored decision park re-fires one fresh request"
                );
                assert_eq!(
                    autosave_bytes(&self.app),
                    before_auto,
                    "a load arms no autosave"
                );
            }
            None => {
                assert!(
                    menu(&self.app).open,
                    "a refused overlay load leaves the overlay up"
                );
                assert_eq!(
                    park(&self.app),
                    before,
                    "a refused overlay load leaves the session untouched"
                );
                assert_eq!(
                    pending(&self.app),
                    before_pending,
                    "a refused load cancels no in-flight request"
                );
                assert_eq!(
                    held(&self.app),
                    before_held,
                    "a refused load discards no held answer"
                );
                assert_eq!(autosave_bytes(&self.app), before_auto);
            }
        }
    }

    fn restart_scene(&mut self) {
        if !menu(&self.app).open {
            press(&mut self.app, KeyCode::Escape);
            assert!(menu(&self.app).open, "Escape opens the overlay");
            self.cached = actual_statuses(&self.app);
        }
        assert!(
            menu(&self.app).confirm.is_none(),
            "no schedule step leaves a confirmation pending"
        );
        assert!(
            self.app
                .world()
                .resource::<ReadLogState>()
                .is_visited("start"),
            "the Timeline entry is visited before a jump"
        );
        let before_auto = autosave_bytes(&self.app);
        let before_state = park(&self.app).state;

        menu_mut(&mut self.app).focus = MenuFocus::TimelineButton;
        press(&mut self.app, KeyCode::Enter);
        assert_eq!(menu(&self.app).view, MenuView::Timeline);
        menu_mut(&mut self.app).focus = MenuFocus::TimelineCard(0);
        press(&mut self.app, KeyCode::Enter);
        assert!(
            menu(&self.app).confirm.is_some(),
            "a visited Timeline card asks to confirm the jump"
        );
        menu_mut(&mut self.app).focus = MenuFocus::ConfirmYes;
        press(&mut self.app, KeyCode::Enter);

        assert!(
            !menu(&self.app).open,
            "an accepted restart closes the Timeline"
        );
        let after = park(&self.app);
        assert_eq!(after.scene, "start");
        assert_eq!(after.pc, 1, "the restart lands on the entry say-line");
        assert_eq!(
            after.state, before_state,
            "a restarted scene carries the current state over"
        );
        assert!(
            matches!(after.wait, Some(Wait::Say { .. })),
            "the restart parks on the entry say, got {:?}",
            after.wait
        );
        assert!(!held(&self.app), "a restart discards a held answer");
        self.held_answer = None;
        assert!(
            !pending(&self.app),
            "a restart cancels the in-flight request and parks on a say"
        );
        assert_eq!(
            autosave_bytes(&self.app),
            before_auto,
            "a restart arms no autosave and keeps the existing file"
        );
    }

    fn seed(&mut self, index: usize, kind: SeedKind) {
        assert!(index < 3, "seeding targets a manual slot only");
        let slot = Slot::ALL[index];
        let before_park = park(&self.app);
        let before_pending = pending(&self.app);
        let before_held = held(&self.app);
        let before_auto = autosave_bytes(&self.app);
        let path = save_path_for(pack(&self.app), slot);
        let pack = pack(&self.app).clone();
        match kind {
            SeedKind::Absent => {
                if path.exists() {
                    std::fs::remove_file(&path).expect("remove the manual slot file");
                }
            }
            SeedKind::CorruptRon => {
                std::fs::write(&path, b"this is not a save file {{{").expect("write garbage");
            }
            SeedKind::ForeignScene => {
                let mut save = valid_say_save(&pack);
                save.scene_id = "no_such_scene".to_string();
                write_slot(&pack, slot, &save).expect("write a foreign-scene save");
            }
            SeedKind::VersionZero => {
                let mut save = valid_say_save(&pack);
                save.version = 0;
                write_slot(&pack, slot, &save).expect("write a version-0 save");
            }
            SeedKind::VersionFuture => {
                let mut save = valid_say_save(&pack);
                save.version = SAVE_VERSION + 1;
                write_slot(&pack, slot, &save).expect("write a future-version save");
            }
            SeedKind::ValidSay => {
                write_slot(&pack, slot, &valid_say_save(&pack)).expect("write a valid say save");
            }
            SeedKind::ValidDecision => {
                write_slot(&pack, slot, &valid_decision_save(&pack))
                    .expect("write a valid decision save");
            }
        }
        assert_eq!(
            park(&self.app),
            before_park,
            "seeding touches no live state"
        );
        assert_eq!(pending(&self.app), before_pending);
        assert_eq!(held(&self.app), before_held);
        assert_eq!(autosave_bytes(&self.app), before_auto);
    }
}

#[test]
fn seeded_session_decision_interleavings_hold_the_invariants() {
    for seed in SEEDS {
        let mut harness = Harness::boot(seed);
        let mut rng = Rng::new(seed);
        harness.check_invariants();
        for step in 0..STEPS {
            let step_command = next_step(&mut rng);
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                harness.apply(step_command);
            }));
            if let Err(payload) = outcome {
                eprintln!("DST seed=0x{seed:016x} step={step} command={step_command:?}");
                std::panic::resume_unwind(payload);
            }
        }
    }
}
