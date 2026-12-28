//! Seeded deterministic state-machine simulation of the four save slots and
//! the Decisions resolution seam (`docs/testing.md` § Test Design and
//! Maintenance; ADR 0006, ADR 0008, ADR 0009).
//!
//! A fixed set of seeds drives random command sequences over one fixture pack
//! and checks every step against a simple reference model: what each of the
//! four slots holds (Empty, a valid [`SaveFile`], or an unreadable file), what
//! `list_slots` must report for it, and that any `SlotStatus::Ok` slot restores
//! without losing valid state. The commands mix [`ScriptRunner`] steps with
//! `write_slot` / `read_slot` / `list_slots` across all four slots, injected
//! disk faults (corrupt RON, truncated bytes, version `0`, version
//! `SAVE_VERSION + 1`, a missing scene, a `pc` past the scene end), and
//! `resolve_or_fallback` with injected resolver faults (transport error,
//! status error, decode error, a valid action key, and an action key with no
//! authored label).
//!
//! The simulation is deterministic: fixed seeds, no wall-clock time, no
//! threads, and no `proptest-regressions/` files. A failing step prints its
//! seed, step index and command before re-raising, so a finding pins directly.

use std::path::Path;

use tempfile::TempDir;
use unmei_engine::save::{
    list_slots, read_slot, save_path_for, write_save, write_slot, SaveError, SaveFile, Slot,
    SlotStatus, SAVE_VERSION,
};
use unmei_engine::{
    load_pack, resolve_or_fallback, Decision, DecisionConfig, DecisionError, Pack, RunnerError,
    ScriptRunner, StagingState, StateValue, Wait,
};

const PACK_RON: &str = r#"(
    name: "dst save and decision",
    entry: "gate",
    scenes: ["gate", "hall"],
)"#;

const STATE_RON: &str = r#"(
    met: false,
    landed: "",
)"#;

const NPC_RON: &str = r#"(
    id: "ace",
    name: "Ace",
    model: "fixture/model",
    decisions: {
        "greet": (
            instructions: "How does Ace greet the player?",
            state_keys: ["met"],
            criteria: {
                "warm": "A warm greeting.",
                "cold": "A cold greeting.",
            },
            fallback: "cold",
        ),
    },
)"#;

const GATE_SCENE: &str = r#"# scenes/gate.unmei
bg gate_arch
sprite ace neutral
Narrator: The gate is shut.

choice
  "Open it" -> open_gate
  "Walk away" -> away
end

label open_gate
set met = true
Narrator: The gate opens.
jump hall

label away
set met = false
Narrator: You walk away.
jump hall
"#;

const HALL_SCENE: &str = r#"# scenes/hall.unmei
play hall_theme
decide ace.greet -> reply

label reply.warm
sprite ace happy
set landed = "warm"
Ace: Warm landing.

label reply.cold
sprite ace neutral
set landed = "cold"
Ace: Cold landing.
"#;

const SEEDS: [u64; 8] = [
    0x756e_6d65_6901,
    0x756e_6d65_6902,
    0x00c0_ffee_0000_0001,
    0x5eed_5eed_5eed_5eed,
    0xdead_beef_cafe_f00d,
    0x0123_4567_89ab_cdef,
    0xfeed_face_1234_5678,
    0x0f0f_0f0f_0f0f_0f0f,
];

const STEPS: usize = 80;

/// SplitMix64: a tiny deterministic generator so a seed fully determines the
/// command sequence.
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
enum Fault {
    CorruptRon,
    TruncatedRon,
    VersionZero,
    VersionFuture,
    MissingScene,
    PcPastEnd,
}

#[derive(Clone, Copy, Debug)]
enum ResolverFault {
    HttpError,
    Status503,
    DecodeError,
    ValidWarm,
    ValidCold,
    UnknownAction,
}

#[derive(Clone, Copy, Debug)]
enum Command {
    Run,
    AdvanceSay,
    Choose(u64),
    Save(usize),
    Read(usize),
    List,
    Restore(usize),
    Fault(usize, Fault),
    Resolve(ResolverFault),
}

const DISK_FAULTS: [Fault; 6] = [
    Fault::CorruptRon,
    Fault::TruncatedRon,
    Fault::VersionZero,
    Fault::VersionFuture,
    Fault::MissingScene,
    Fault::PcPastEnd,
];

const RESOLVER_FAULTS: [ResolverFault; 6] = [
    ResolverFault::HttpError,
    ResolverFault::Status503,
    ResolverFault::DecodeError,
    ResolverFault::ValidWarm,
    ResolverFault::ValidCold,
    ResolverFault::UnknownAction,
];

fn next_command(rng: &mut Rng) -> Command {
    let slot = rng.below(Slot::ALL.len() as u64) as usize;
    match rng.below(20) {
        0..=2 => Command::Run,
        3..=5 => Command::AdvanceSay,
        6..=7 => Command::Choose(rng.below(3)),
        8..=10 => Command::Save(slot),
        11..=12 => Command::Read(slot),
        13 => Command::List,
        14..=15 => Command::Restore(slot),
        16..=17 => Command::Fault(slot, DISK_FAULTS[rng.below(6) as usize]),
        _ => Command::Resolve(RESOLVER_FAULTS[rng.below(6) as usize]),
    }
}

/// The reference model of one slot.
#[derive(Clone, Debug, PartialEq)]
enum Expected {
    Empty,
    Valid(Box<SaveFile>),
    Unreadable,
}

fn write_fixture(root: &Path) {
    let files = [
        ("pack.ron", PACK_RON),
        ("state.ron", STATE_RON),
        ("npcs/ace.ron", NPC_RON),
        ("scenes/gate.unmei", GATE_SCENE),
        ("scenes/hall.unmei", HALL_SCENE),
    ];
    for (relative, content) in files {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().expect("nested fixture path"))
            .expect("create fixture directory");
        std::fs::write(path, content).expect("write fixture file");
    }
}

struct Sim {
    pack: Pack,
    runner: ScriptRunner,
    staging: StagingState,
    expected: Vec<Expected>,
    saved_at: u64,
    _dir: TempDir,
}

impl Sim {
    fn new(pack: Pack, dir: TempDir) -> Self {
        let runner = ScriptRunner::new(pack.clone());
        let expected = vec![Expected::Empty; Slot::ALL.len()];
        Sim {
            pack,
            runner,
            staging: StagingState::default(),
            expected,
            saved_at: 1_700_000_000,
            _dir: dir,
        }
    }

    fn run_script(&mut self) -> unmei_engine::RunOutcome {
        let outcome = self
            .runner
            .run()
            .expect("the fixture script has no wait-free cycle");
        self.staging.apply_all(&outcome.staged);
        outcome
    }

    fn base_save(&self) -> SaveFile {
        let mut save = SaveFile::capture(&self.runner, &self.staging);
        save.saved_at = Some(self.saved_at);
        save
    }

    fn config_for(&self, npc_id: &str, question: &str) -> DecisionConfig {
        self.pack
            .npcs
            .get(npc_id)
            .and_then(|npc| npc.decisions.get(question))
            .unwrap_or_else(|| panic!("the fixture declares `{npc_id}.{question}`"))
            .clone()
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Run => {
                let before = self.runner.wait().cloned();
                let outcome = self.run_script();
                if let Some(wait) = before {
                    assert_eq!(
                        outcome.wait.as_ref(),
                        Some(&wait),
                        "an already parked run returns the same wait"
                    );
                }
                assert_eq!(self.runner.wait(), outcome.wait.as_ref());
            }
            Command::AdvanceSay => self.apply_advance_say(),
            Command::Choose(index) => self.apply_choose(index),
            Command::Save(index) => self.apply_save(index),
            Command::Read(index) => self.apply_read(index),
            Command::List => self.check_all(),
            Command::Restore(index) => self.apply_restore(index),
            Command::Fault(index, fault) => self.apply_fault(index, fault),
            Command::Resolve(fault) => self.apply_resolve(fault),
        }
    }

    fn apply_advance_say(&mut self) {
        let before = self.runner.wait().cloned();
        let before_pc = self.runner.pc();
        match self.runner.advance_say() {
            Ok(()) => {
                assert!(
                    matches!(before.as_ref(), Some(Wait::Say { .. })),
                    "advance_say succeeds only on a say park, was {before:?}"
                );
                assert_eq!(self.runner.wait(), None);
                assert_eq!(self.runner.pc(), before_pc);
            }
            Err(RunnerError::NotWaiting) => {
                assert!(!matches!(before.as_ref(), Some(Wait::Say { .. })));
                assert_eq!(self.runner.wait(), before.as_ref());
                assert_eq!(self.runner.pc(), before_pc);
            }
            Err(other) => panic!("unexpected advance_say error: {other}"),
        }
    }

    fn apply_choose(&mut self, index: u64) {
        let before = self.runner.wait().cloned();
        let before_pc = self.runner.pc();
        let index = usize::try_from(index).expect("a small choice index");
        match self.runner.choose(index) {
            Ok(()) => {
                let Some(Wait::Choice { options }) = before else {
                    panic!("choose succeeded off a choice park");
                };
                assert!(index < options.len());
                assert_eq!(self.runner.wait(), None);
            }
            Err(RunnerError::NotWaiting) => {
                assert!(!matches!(before.as_ref(), Some(Wait::Choice { .. })));
                assert_eq!(self.runner.wait(), before.as_ref());
                assert_eq!(self.runner.pc(), before_pc);
            }
            Err(RunnerError::BadChoice { index: bad, len }) => {
                let Some(Wait::Choice { options }) = before.clone() else {
                    panic!("BadChoice off a choice park");
                };
                assert_eq!(bad, index);
                assert_eq!(len, options.len());
                assert!(index >= len);
                assert_eq!(self.runner.wait(), before.as_ref());
                assert_eq!(self.runner.pc(), before_pc);
            }
            Err(other) => panic!("unexpected choose error: {other}"),
        }
    }

    fn apply_save(&mut self, index: usize) {
        let slot = Slot::ALL[index];
        let mut save = SaveFile::capture(&self.runner, &self.staging);
        self.saved_at += 1;
        save.saved_at = Some(self.saved_at);
        write_slot(&self.pack, slot, &save).expect("the temp pack slot is writable");
        self.expected[index] = Expected::Valid(Box::new(save));
    }

    fn apply_read(&mut self, index: usize) {
        let slot = Slot::ALL[index];
        let read = read_slot(&self.pack, slot);
        match &self.expected[index] {
            Expected::Empty => {
                assert!(
                    matches!(read, Err(SaveError::Io { .. })),
                    "an empty slot is an IO read refusal, was {read:?}"
                );
            }
            Expected::Valid(save) => {
                let read = read.expect("a valid slot reads");
                assert_eq!(read, **save, "slot {slot:?} reads back the written save");
            }
            Expected::Unreadable => {
                assert!(
                    read.is_err(),
                    "slot {slot:?} holds an unreadable file, read {read:?}"
                );
            }
        }
    }

    fn apply_restore(&mut self, index: usize) {
        let slot = Slot::ALL[index];
        match &self.expected[index] {
            Expected::Valid(save) => {
                let mut fresh = ScriptRunner::new(self.pack.clone());
                let staging = save
                    .as_ref()
                    .clone()
                    .restore(&mut fresh)
                    .expect("an Ok slot restores without losing valid state");
                assert_eq!(staging, save.staging);
                assert_eq!(fresh.scene_id(), save.scene_id);
                assert_eq!(fresh.pc(), save.pc);
                assert_eq!(fresh.wait(), save.wait.as_ref());
                assert_eq!(fresh.state(), &save.state);
            }
            Expected::Empty | Expected::Unreadable => {
                assert!(
                    read_slot(&self.pack, slot).is_err(),
                    "an Empty or Unreadable slot never reaches restore"
                );
            }
        }
    }

    fn apply_fault(&mut self, index: usize, fault: Fault) {
        let slot = Slot::ALL[index];
        let base = match &self.expected[index] {
            Expected::Valid(save) => save.as_ref().clone(),
            Expected::Empty | Expected::Unreadable => self.base_save(),
        };
        let path = save_path_for(&self.pack, slot);
        match fault {
            Fault::CorruptRon => {
                std::fs::write(&path, b"this is not a save file {{{").expect("write garbage");
            }
            Fault::TruncatedRon => {
                let text = base.to_ron().expect("a valid save encodes");
                let cut = text.len() / 2;
                assert!(cut > 0, "the encoded save is long enough to truncate");
                std::fs::write(&path, &text.as_bytes()[..cut]).expect("write truncated bytes");
            }
            Fault::VersionZero => {
                let mut bad = base.clone();
                bad.version = 0;
                write_save(&path, &bad).expect("write a version-0 save");
            }
            Fault::VersionFuture => {
                let mut bad = base.clone();
                bad.version = SAVE_VERSION + 1;
                write_save(&path, &bad).expect("write a future-version save");
            }
            Fault::MissingScene => {
                let mut bad = base.clone();
                bad.scene_id = "no_such_scene".to_string();
                write_save(&path, &bad).expect("write a save naming a missing scene");
            }
            Fault::PcPastEnd => {
                let mut bad = base.clone();
                let lines = self
                    .pack
                    .scenes
                    .get(&bad.scene_id)
                    .map_or(0, |scene| scene.lines.len());
                bad.pc = lines + 1;
                bad.wait = None;
                write_save(&path, &bad).expect("write a save with pc past the scene end");
            }
        }
        self.expected[index] = Expected::Unreadable;
    }

    fn apply_resolve(&mut self, fault: ResolverFault) {
        let Some(Wait::Decision {
            npc_id, question, ..
        }) = self.runner.wait().cloned()
        else {
            return;
        };
        let before_pc = self.runner.pc();
        let before_landed = self.runner.state().get("landed").cloned();
        let config = self.config_for(&npc_id, &question);
        let model = |action: &str| Decision {
            action: action.to_string(),
            model: "fixture/model".to_string(),
            confidence: Some(0.9),
            cost_usd: None,
            score: None,
            legend: None,
        };
        let result = match fault {
            ResolverFault::HttpError => Err(DecisionError::Http),
            ResolverFault::Status503 => Err(DecisionError::Status { status: 503 }),
            ResolverFault::DecodeError => Err(DecisionError::Decode),
            ResolverFault::ValidWarm => Ok(model("warm")),
            ResolverFault::ValidCold => Ok(model("cold")),
            ResolverFault::UnknownAction => Ok(model("purple")),
        };
        let resolved = resolve_or_fallback(&config, result);
        match fault {
            ResolverFault::HttpError => {
                assert!(resolved.is_fallback());
                assert_eq!(resolved.action, "cold", "the authored fallback lands");
                assert_eq!(resolved.model, None);
                assert_eq!(resolved.confidence, None);
                assert_eq!(resolved.fallback_reason, Some(DecisionError::Http));
            }
            ResolverFault::Status503 => {
                assert!(resolved.is_fallback());
                assert_eq!(resolved.action, "cold");
                assert_eq!(
                    resolved.fallback_reason,
                    Some(DecisionError::Status { status: 503 })
                );
            }
            ResolverFault::DecodeError => {
                assert!(resolved.is_fallback());
                assert_eq!(resolved.action, "cold");
                assert_eq!(resolved.fallback_reason, Some(DecisionError::Decode));
            }
            ResolverFault::ValidWarm => {
                assert!(!resolved.is_fallback());
                assert_eq!(resolved.action, "warm");
                assert_eq!(resolved.model.as_deref(), Some("fixture/model"));
                assert_eq!(resolved.fallback_reason, None);
            }
            ResolverFault::ValidCold => {
                assert!(!resolved.is_fallback());
                assert_eq!(resolved.action, "cold");
                assert_eq!(resolved.fallback_reason, None);
            }
            ResolverFault::UnknownAction => {
                assert!(!resolved.is_fallback());
                assert_eq!(resolved.action, "purple");
            }
        }
        match self.runner.resolve_decision(&resolved.action) {
            Ok(()) => {
                assert!(
                    !matches!(fault, ResolverFault::UnknownAction),
                    "`purple` has no authored negative label"
                );
                let outcome = self.run_script();
                let expected_text = match resolved.action.as_str() {
                    "warm" => "Warm landing.",
                    "cold" => "Cold landing.",
                    other => panic!("no landing authored for `{other}`"),
                };
                assert_eq!(
                    self.runner.state().get("landed"),
                    Some(&StateValue::Str(resolved.action.clone())),
                    "the landed marker matches the chosen key"
                );
                match &outcome.wait {
                    Some(Wait::Say { speaker, text }) => {
                        assert_eq!(speaker, "Ace");
                        assert_eq!(text, expected_text);
                    }
                    other => panic!("expected the authored landing say, got {other:?}"),
                }
            }
            Err(RunnerError::UnknownActionLabel { action, .. }) => {
                assert!(
                    !matches!(
                        fault,
                        ResolverFault::HttpError
                            | ResolverFault::Status503
                            | ResolverFault::DecodeError
                            | ResolverFault::ValidWarm
                            | ResolverFault::ValidCold
                    ),
                    "every authored landing key has a label"
                );
                assert_eq!(action, resolved.action);
                assert_eq!(self.runner.pc(), before_pc);
                assert_eq!(self.runner.state().get("landed"), before_landed.as_ref());
                assert!(matches!(self.runner.wait(), Some(Wait::Decision { .. })));
                assert_eq!(
                    self.runner.wait().cloned(),
                    Some(Wait::Decision {
                        npc_id: npc_id.clone(),
                        question: question.clone(),
                        prefix: "reply".to_string(),
                    })
                );
            }
            Err(other) => panic!("unexpected resolve_decision error: {other}"),
        }
    }

    fn check_all(&self) {
        let listed = list_slots(&self.pack);
        assert_eq!(listed.len(), Slot::ALL.len());
        for (index, info) in listed.iter().enumerate() {
            assert_eq!(info.slot, Slot::ALL[index]);
            match &self.expected[index] {
                Expected::Empty => {
                    assert_eq!(info.status, SlotStatus::Empty, "{:?}", info.slot);
                    assert!(
                        matches!(read_slot(&self.pack, info.slot), Err(SaveError::Io { .. })),
                        "an empty slot is an IO read refusal"
                    );
                    assert!(!save_path_for(&self.pack, info.slot).exists());
                }
                Expected::Valid(save) => {
                    assert_eq!(
                        info.status,
                        SlotStatus::Ok {
                            scene_id: save.scene_id.clone(),
                            saved_at: save.saved_at,
                        },
                        "slot {:?} classifies Ok with its stored metadata",
                        info.slot
                    );
                    let read = read_slot(&self.pack, info.slot).expect("an Ok slot reads");
                    assert_eq!(
                        read, **save,
                        "slot {:?} reads back the written save",
                        info.slot
                    );
                    let mut fresh = ScriptRunner::new(self.pack.clone());
                    let staging = save
                        .as_ref()
                        .clone()
                        .restore(&mut fresh)
                        .expect("any SlotStatus::Ok slot restores without losing valid state");
                    assert_eq!(staging, save.staging);
                    assert_eq!(fresh.scene_id(), save.scene_id);
                    assert_eq!(fresh.pc(), save.pc);
                    assert_eq!(fresh.wait(), save.wait.as_ref());
                    assert_eq!(fresh.state(), &save.state);
                }
                Expected::Unreadable => match &info.status {
                    SlotStatus::Unreadable { reason } => {
                        assert!(!reason.is_empty(), "slot {:?} carries a reason", info.slot);
                        assert!(
                            read_slot(&self.pack, info.slot).is_err(),
                            "an Unreadable slot never reaches restore"
                        );
                    }
                    other => panic!("expected Unreadable for {:?}, got {other:?}", info.slot),
                },
            }
        }
    }
}

#[test]
fn seeded_save_and_decision_simulation_matches_the_reference_model() {
    for seed in SEEDS {
        let dir = tempfile::tempdir().expect("temp dir");
        let pack_root = dir.path().join("pack");
        write_fixture(&pack_root);
        let pack = load_pack(&pack_root).expect("the fixture pack loads").pack;
        let mut sim = Sim::new(pack, dir);
        let mut rng = Rng::new(seed);
        sim.check_all();
        for step in 0..STEPS {
            let command = next_command(&mut rng);
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                sim.apply(command);
                sim.check_all();
            }));
            if let Err(payload) = outcome {
                eprintln!("DST seed=0x{seed:016x} step={step} command={command:?}");
                std::panic::resume_unwind(payload);
            }
        }
    }
}
