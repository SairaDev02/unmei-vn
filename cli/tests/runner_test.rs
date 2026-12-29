//! Direct tests of the real command runner: injected chat and terminal
//! I/O over the real sessions, driver, complete attempts, staging, loader and
//! atomic writer — no attempt or driver fakes.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use unmei::draft;
use unmei::provider::{
    AuthorChat, Message, ProviderError, ShapeProblem, StructuredOutput, TransportFailure,
};
use unmei::runner::{self, DraftCommand, NpcCommand, RunnerError, RunnerOutcome, Terminal};
use unmei::target::CheckedPack;
#[cfg(windows)]
use unmei::target::{FileKind, FilenameFault, TargetError};
use unmei_engine::{Pack, QuestionType};

#[path = "common/pack.rs"]
mod pack;

use pack::pack_bytes;

/// A scripted chat: one queue for free-text replies and one for structured
/// replies, with every request batch recorded so prompt content stays visible.
struct Chat {
    free: Mutex<VecDeque<Result<String, ProviderError>>>,
    structured: Mutex<VecDeque<Result<String, ProviderError>>>,
    free_calls: Mutex<Vec<Vec<Message>>>,
    structured_calls: Mutex<Vec<Vec<Message>>>,
}

impl Chat {
    fn free(replies: Vec<Result<String, ProviderError>>) -> Self {
        Chat {
            free: Mutex::new(replies.into()),
            structured: Mutex::new(VecDeque::new()),
            free_calls: Mutex::new(Vec::new()),
            structured_calls: Mutex::new(Vec::new()),
        }
    }

    fn structured(replies: Vec<Result<String, ProviderError>>) -> Self {
        Chat {
            free: Mutex::new(VecDeque::new()),
            structured: Mutex::new(replies.into()),
            free_calls: Mutex::new(Vec::new()),
            structured_calls: Mutex::new(Vec::new()),
        }
    }

    fn free_prompts(&self) -> Vec<String> {
        self.free_calls
            .lock()
            .unwrap()
            .iter()
            .map(|batch| rendered(batch))
            .collect()
    }

    fn structured_prompts(&self) -> Vec<String> {
        self.structured_calls
            .lock()
            .unwrap()
            .iter()
            .map(|batch| rendered(batch))
            .collect()
    }
}

fn rendered(batch: &[Message]) -> String {
    batch
        .iter()
        .map(|message| format!("[{}] {}", message.role, message.content))
        .collect::<Vec<_>>()
        .join("\n")
}

impl AuthorChat for Chat {
    async fn complete(&self, _model: &str, messages: &[Message]) -> Result<String, ProviderError> {
        self.free_calls.lock().unwrap().push(messages.to_vec());
        self.free
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Err(ProviderError::Shape(ShapeProblem::NotJson)))
    }

    async fn complete_structured(
        &self,
        _model: &str,
        messages: &[Message],
        _structured: &StructuredOutput,
    ) -> Result<String, ProviderError> {
        self.structured_calls
            .lock()
            .unwrap()
            .push(messages.to_vec());
        self.structured
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Err(ProviderError::Shape(ShapeProblem::NotJson)))
    }
}

/// The fixture pack has no `ui/` plugin, so its copy table is empty.
static NO_COPIES: BTreeMap<String, String> = BTreeMap::new();

/// The demo pack's scenes; a test's extra id reuses `first_meeting`'s text.
const DEMO_SCENES: [&str; 3] = ["first_meeting", "reunion", "epilogue"];

/// A private copy of the demo pack plus the resolved run the draft commands
/// address, so a test's accepted write lands in its own temp directory.
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    scene_id: String,
    scene_path: PathBuf,
    pack: Pack,
    scene_text: String,
    run: draft::Run,
    allowed: HashSet<String>,
}

fn fixture() -> Fixture {
    fixture_for("first_meeting")
}

/// The fixture with the demo's `first_meeting` content on disk under
/// `scenes/<scene_id>.unmei`, so the host filesystem carries that exact native
/// name for the loader, the staging validation and the writer.
fn fixture_for(scene_id: &str) -> Fixture {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/demo-pack");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("pack");
    std::fs::create_dir_all(root.join("scenes")).unwrap();
    std::fs::create_dir_all(root.join("npcs")).unwrap();
    for file in ["pack.ron", "state.ron", "pack.glossary.md"] {
        std::fs::copy(demo.join(file), root.join(file)).unwrap();
    }
    for scene in DEMO_SCENES {
        std::fs::copy(
            demo.join(format!("scenes/{scene}.unmei")),
            root.join(format!("scenes/{scene}.unmei")),
        )
        .unwrap();
    }
    std::fs::copy(demo.join("npcs/ace.ron"), root.join("npcs/ace.ron")).unwrap();
    let scene_path = root.join("scenes").join(format!("{scene_id}.unmei"));
    if !DEMO_SCENES.contains(&scene_id) {
        std::fs::copy(demo.join("scenes/first_meeting.unmei"), &scene_path).unwrap();
    }

    let loaded = unmei_engine::load_pack(&root).unwrap();
    let scene = loaded.pack.scenes.get(scene_id).unwrap().clone();
    let scene_text = std::fs::read_to_string(&scene_path).unwrap();
    let runs = draft::runs(&scene);
    let run = draft::resolve(&runs, scene_id, "start").unwrap().clone();
    let allowed = draft::allowed_speakers(&scene, &loaded.pack);

    Fixture {
        _dir: dir,
        root,
        scene_id: scene_id.to_string(),
        scene_path,
        pack: loaded.pack,
        scene_text,
        run,
        allowed,
    }
}

/// Owned terminal buffers the runner borrows for one call.
struct Io {
    input: Cursor<Vec<u8>>,
    out: Vec<u8>,
    err: Vec<u8>,
}

impl Io {
    fn new(input: &str) -> Self {
        Io {
            input: Cursor::new(input.as_bytes().to_vec()),
            out: Vec::new(),
            err: Vec::new(),
        }
    }

    fn terminal(&mut self) -> Terminal<'_> {
        Terminal {
            input: &mut self.input,
            out: &mut self.out,
            err: &mut self.err,
        }
    }

    fn out(&self) -> String {
        String::from_utf8_lossy(&self.out).into_owned()
    }

    fn err(&self) -> String {
        String::from_utf8_lossy(&self.err).into_owned()
    }
}

/// Write an `author/` folder into the fixture pack, with the profile's own entry
/// point as its only reader: the loader never sees it, so the pack stays the one
/// `fixture` loaded.
fn write_profile(root: &Path, files: &[(&str, &str)]) {
    for (relative, text) in files {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn valid_npc_reply() -> String {
    serde_json::json!({
        "GEN": {
            "instructions": "How does Ace greet, given trust?",
            "state_keys": ["affinity_level", "met_ace"],
            "criteria": { "warm": "affectionate" },
            "fallback": "warm"
        }
    })
    .to_string()
}

fn valid_draft_reply() -> String {
    r#"{"LINES":[{"speaker":"Ace","text":"Who goes there?"}]}"#.to_string()
}

fn bad_draft_reply() -> String {
    r#"{"LINES":[{"speaker":"Bob","text":"hi"}]}"#.to_string()
}

fn npc_command<'a>(fx: &'a Fixture, chat: &'a Chat) -> NpcCommand<'a, Chat> {
    NpcCommand {
        pack: &fx.pack,
        checked: CheckedPack::new(&fx.pack).unwrap(),
        pack_root: &fx.root,
        npc_id: "ace",
        question: "greet",
        question_type: QuestionType::Choice,
        create: false,
        brief: Some("warm greeting"),
        interactive: true,
        dry_run: false,
        client: chat,
        model: "author/m1",
        decision_pin: None,
    }
}

fn draft_command<'a>(fx: &'a Fixture, chat: &'a Chat, dry_run: bool) -> DraftCommand<'a, Chat> {
    DraftCommand {
        pack: &fx.pack,
        checked: CheckedPack::new(&fx.pack).unwrap(),
        pack_root: &fx.root,
        scene_id: &fx.scene_id,
        run: &fx.run,
        scene_text: &fx.scene_text,
        scene_path: &fx.scene_path,
        allowed_speakers: &fx.allowed,
        brief: Some("keep it short"),
        interactive: true,
        dry_run,
        client: chat,
        model: "author/m1",
    }
}

/// The same command in one-shot mode: no brief or feedback prompts, so the
/// accepted write is the only observable step after the attempt.
fn draft_once<'a>(fx: &'a Fixture, chat: &'a Chat) -> DraftCommand<'a, Chat> {
    DraftCommand {
        interactive: false,
        ..draft_command(fx, chat, false)
    }
}

/// A scene edited after the run was resolved: the draft writes nothing,
/// reports the change and fails, in both the one-shot and the `accept` path.
#[tokio::test]
async fn draft_refuses_to_write_over_a_scene_that_changed() {
    for interactive in [false, true] {
        let fx = fixture();
        let edited = format!("{}\nNarrator: added meanwhile\n", fx.scene_text);
        std::fs::write(&fx.scene_path, &edited).unwrap();
        let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
        let mut io = Io::new("\naccept\n");
        let command = if interactive {
            draft_command(&fx, &chat, false)
        } else {
            draft_once(&fx, &chat)
        };

        let err = runner::run_draft(command, &mut io.terminal())
            .await
            .expect_err("a changed scene must not be overwritten");

        assert!(
            err.to_string().contains("changed while drafting"),
            "interactive={interactive}: {err}"
        );
        assert_eq!(
            std::fs::read_to_string(&fx.scene_path).unwrap(),
            edited,
            "interactive={interactive}: nothing was written"
        );
    }
}

/// Input that deletes a file when the `accept` line is read, the moment an
/// author could remove the scene while the session waits at its prompt.
struct DeletesOnAccept {
    inner: Cursor<Vec<u8>>,
    file: PathBuf,
}

impl std::io::Read for DeletesOnAccept {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

impl std::io::BufRead for DeletesOnAccept {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        self.inner.fill_buf()
    }

    fn consume(&mut self, amt: usize) {
        self.inner.consume(amt);
    }

    fn read_line(&mut self, buf: &mut String) -> std::io::Result<usize> {
        let read = self.inner.read_line(buf)?;
        if buf.trim().eq_ignore_ascii_case("accept") {
            std::fs::remove_file(&self.file).unwrap();
        }
        Ok(read)
    }
}

/// A scene deleted while the session waits at its prompt is never recreated.
#[tokio::test]
async fn draft_does_not_recreate_a_scene_deleted_before_accept() {
    let fx = fixture();
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    let mut input = DeletesOnAccept {
        inner: Cursor::new(b"\naccept\n".to_vec()),
        file: fx.scene_path.clone(),
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut terminal = Terminal {
        input: &mut input,
        out: &mut out,
        err: &mut err,
    };

    let error = runner::run_draft(draft_command(&fx, &chat, false), &mut terminal)
        .await
        .expect_err("a deleted scene must not be recreated");

    assert!(
        error.to_string().contains("changed while drafting"),
        "{error}"
    );
    assert!(!fx.scene_path.exists(), "the scene stayed deleted");
}

/// Exhaustion → feedback → validated preview → accept: every exhausted error
/// reaches the next regeneration's first prompt, the feedback rides along, and
/// success clears the corrections before the next feedback turn.
#[tokio::test]
async fn npc_exhaustion_feedback_then_accept_carries_and_clears_corrections() {
    let fx = fixture();
    let chat = Chat::free(vec![
        Ok("raw one".into()),
        Ok("raw two".into()),
        Ok("raw three".into()),
        Ok(valid_npc_reply()),
        Ok(valid_npc_reply()),
    ]);
    let mut io = Io::new("use a warmer greeting\nshorter\naccept\n");

    let outcome = runner::run_npc(npc_command(&fx, &chat), &mut io.terminal())
        .await
        .unwrap();

    assert_eq!(outcome, RunnerOutcome::Completed);
    let err = io.err();
    assert!(
        err.contains("✖ all attempts failed validation:"),
        "the exhaustion block: {err}"
    );
    assert!(
        !err.contains("best model output"),
        "NPC interactive omits the raw replies: {err}"
    );
    let out = io.out();
    assert!(
        out.contains("--- preview (decisions[\"greet\"], not yet written) ---"),
        "{out}"
    );
    assert!(out.contains("Wrote npcs/ace.ron"), "{out}");

    let prompts = chat.free_prompts();
    assert_eq!(prompts.len(), 5, "three attempts, then two feedback rounds");
    assert!(
        prompts[1].contains("raw one") && !prompts[1].contains("raw two"),
        "attempt 2 sees the latest rejection: {}",
        prompts[1]
    );
    assert!(
        prompts[2].contains("raw two") && !prompts[2].contains("raw one"),
        "attempt 3 sees the latest rejection only: {}",
        prompts[2]
    );
    assert!(
        prompts[3].contains("raw one")
            && prompts[3].contains("raw two")
            && prompts[3].contains("raw three")
            && prompts[3].contains("use a warmer greeting"),
        "the post-exhaustion regeneration carries every error and the feedback: {}",
        prompts[3]
    );
    assert!(
        prompts[4].contains("shorter") && !prompts[4].contains("raw one"),
        "success cleared the stale corrections: {}",
        prompts[4]
    );

    let written = std::fs::read_to_string(fx.root.join("npcs/ace.ron")).unwrap();
    assert!(written.contains("warm"), "{written}");
}

/// A terminal provider error after a content rejection stops the runner before
/// any feedback prompt or write.
#[tokio::test]
async fn npc_provider_failure_after_rejection_stops_before_feedback_or_write() {
    let fx = fixture();
    let before = std::fs::read(fx.root.join("npcs/ace.ron")).unwrap();
    let chat = Chat::free(vec![
        Ok("raw one".into()),
        Err(ProviderError::Http(TransportFailure::Connect)),
    ]);
    let mut io = Io::new("this feedback must never be read\n");

    let error = runner::run_npc(npc_command(&fx, &chat), &mut io.terminal())
        .await
        .unwrap_err();

    assert!(
        matches!(
            error,
            RunnerError::Npc(unmei::gen::GenerationError::Provider(_))
        ),
        "{error:?}"
    );
    assert!(
        !io.err().contains("Give free-text feedback"),
        "no later feedback prompt: {}",
        io.err()
    );
    assert!(!io.out().contains("Type 'accept'"), "{}", io.out());
    assert_eq!(
        std::fs::read(fx.root.join("npcs/ace.ron")).unwrap(),
        before,
        "a provider failure writes nothing"
    );
    assert_eq!(chat.free_prompts().len(), 2);
}

/// A terminal staged-preparation failure ends an interactive session before any
/// feedback prompt, consumes no input and writes nothing.
#[tokio::test]
async fn npc_preparation_failure_ends_the_interactive_session_without_feedback() {
    let fx = fixture();
    let ace = fx.root.join("npcs/ace.ron");
    // The pack is loaded before `run_npc`; removing a source file afterwards
    // makes the staged transplant fail.
    std::fs::remove_file(&ace).unwrap();
    let chat = Chat::free(vec![Ok(valid_npc_reply())]);
    let mut io = Io::new("this feedback must never be read\n");

    let error = runner::run_npc(npc_command(&fx, &chat), &mut io.terminal())
        .await
        .unwrap_err();

    let display = error.to_string();
    assert!(
        display.contains("not installed or validated"),
        "the terminal error carries the context: {display}"
    );
    match error {
        RunnerError::Npc(unmei::gen::GenerationError::Preparation(message)) => {
            assert!(
                !message.is_empty(),
                "the verbatim underlying message is carried"
            );
        }
        other => panic!("expected a terminal preparation failure, got {other:?}"),
    }
    assert!(
        !io.err().contains("Give free-text feedback"),
        "no feedback prompt: {}",
        io.err()
    );
    assert!(!io.out().contains("Type 'accept'"), "{}", io.out());
    assert!(!io.out().contains("preview"), "no preview: {}", io.out());
    assert_eq!(
        io.input.position(),
        0,
        "the session's input is not consumed"
    );
    assert!(
        !ace.exists(),
        "the failure wrote nothing, so the removed file stays absent"
    );
    assert_eq!(chat.free_prompts().len(), 1, "no retry is spent");
}

/// Prose accept-after-exhaustion is refused until a validated draft exists;
/// `discard` then leaves the scene untouched.
#[tokio::test]
async fn draft_accept_after_exhaustion_is_refused_then_discard_writes_nothing() {
    let fx = fixture();
    let before = std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap();
    let chat = Chat::structured(vec![
        Ok(bad_draft_reply()),
        Ok(bad_draft_reply()),
        Ok(bad_draft_reply()),
    ]);
    let mut io = Io::new("\naccept\ndiscard\n");

    let outcome = runner::run_draft(draft_command(&fx, &chat, false), &mut io.terminal())
        .await
        .unwrap();

    assert_eq!(outcome, RunnerOutcome::Discarded);
    let err = io.err();
    assert!(err.contains("--- best model output ---"), "{err}");
    assert!(
        err.contains("nothing has passed validation to accept"),
        "{err}"
    );
    assert!(
        io.out().contains("Discarded — nothing written."),
        "{}",
        io.out()
    );
    assert_eq!(
        std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap(),
        before,
        "nothing is written"
    );
    assert_eq!(chat.structured_prompts().len(), 3);
}

/// Exhaustion → feedback → accepted preview → accept: the regeneration's first
/// prompt carries the exhausted error and the note, the second feedback round
/// proves success cleared the stale corrections, and the write changes only the
/// addressed run's bytes.
#[tokio::test]
async fn draft_exhaustion_feedback_then_accept_writes_only_the_run() {
    let fx = fixture();
    let before = std::fs::read_to_string(fx.root.join("scenes/first_meeting.unmei")).unwrap();
    let first_good = r#"{"LINES":[{"speaker":"Ace","text":"Who goes there?"}]}"#.to_string();
    let second_good =
        r#"{"LINES":[{"speaker":"Ace","text":"Who goes there? Keep it short."}]}"#.to_string();
    let chat = Chat::structured(vec![
        Ok(bad_draft_reply()),
        Ok(bad_draft_reply()),
        Ok(bad_draft_reply()),
        Ok(first_good),
        Ok(second_good),
    ]);
    // The brief prompt takes a keep-line first.
    let mut io = Io::new("\nuse Ace instead\nshorter\naccept\n");

    let outcome = runner::run_draft(draft_command(&fx, &chat, false), &mut io.terminal())
        .await
        .unwrap();

    assert_eq!(outcome, RunnerOutcome::Completed);
    let prompts = chat.structured_prompts();
    assert_eq!(prompts.len(), 5);
    assert!(
        prompts[3].contains("use Ace instead")
            && prompts[3].contains("speaker `Bob` is not allowed"),
        "the landed regeneration carries the exhausted error and the note: {}",
        prompts[3]
    );
    assert!(
        prompts[4].contains("shorter")
            && prompts[4].contains("Who goes there?")
            && !prompts[4].contains("speaker `Bob` is not allowed"),
        "success cleared the stale corrections before the next feedback turn: {}",
        prompts[4]
    );
    assert!(
        io.out()
            .contains("✔ Generated and validated: first_meeting `start` (attempt 1)"),
        "{}",
        io.out()
    );

    let after = std::fs::read_to_string(fx.root.join("scenes/first_meeting.unmei")).unwrap();
    let expected = before.replace(
        "Narrator: Morning light. A folded letter on the ground, half under a shoe.",
        "Ace: Who goes there? Keep it short.",
    );
    assert_eq!(after, expected, "only the run region changed");
}

/// Blank input at the prose preview prompt re-prompts, and EOF (or discard)
/// writes nothing with the existing acknowledgement.
#[tokio::test]
async fn draft_blank_then_eof_writes_nothing() {
    let fx = fixture();
    let before = std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap();
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    // The brief prompt consumes the leading blank; a second blank re-prompts at
    // the preview, and the empty input then reads EOF.
    let mut io = Io::new("\n\n");

    let outcome = runner::run_draft(draft_command(&fx, &chat, false), &mut io.terminal())
        .await
        .unwrap();

    assert_eq!(outcome, RunnerOutcome::Discarded);
    assert!(
        io.out().contains("Input ended — nothing written."),
        "{}",
        io.out()
    );
    assert_eq!(
        std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap(),
        before,
        "EOF writes nothing"
    );
}

/// `accept` under `--dry-run` prints the dry-run line and writes nothing.
#[tokio::test]
async fn draft_dry_run_accept_writes_nothing() {
    let fx = fixture();
    let before = std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap();
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    let mut io = Io::new("\naccept\n");

    let outcome = runner::run_draft(draft_command(&fx, &chat, true), &mut io.terminal())
        .await
        .unwrap();

    assert_eq!(outcome, RunnerOutcome::Completed);
    assert!(
        io.out().ends_with("--dry-run: nothing written\n"),
        "{}",
        io.out()
    );
    assert_eq!(
        std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap(),
        before,
        "--dry-run writes nothing"
    );
}

/// Rule 14: a profile with an error finding prints its findings in the check's
/// text form, writes nothing and asks the provider for nothing.
#[tokio::test]
async fn an_invalid_profile_stops_the_draft_before_any_provider_call() {
    let fx = fixture();
    let before = std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap();
    write_profile(
        &fx.root,
        &[(
            "author/profile.ron",
            "(format_version: 2, voices: { \"ace\": (text: \"Dry.\") })",
        )],
    );
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    let mut io = Io::new("");

    let err = runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .expect_err("an invalid profile stops the command");

    assert_eq!(
        io.err(),
        "error: author/profile.ron: format_version: format_version is 2; this build reads version 1 [author.version]\n",
        "the finding prints as the check displays it"
    );
    assert!(err.to_string().contains("authoring profile"), "{err}");
    assert!(
        chat.structured_prompts().is_empty() && chat.free_prompts().is_empty(),
        "no provider request was made"
    );
    assert_eq!(
        std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap(),
        before,
        "nothing was written"
    );
}

/// The duplicate-key rule reaches the draft's own gate: two voice keys naming one
/// speaker are `author.parse`, so the command stops as any invalid profile does
/// (spec §2, §11 rule 14).
#[tokio::test]
async fn two_voice_keys_naming_one_speaker_stop_the_draft_before_any_provider_call() {
    let fx = fixture();
    let before = std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap();
    write_profile(
        &fx.root,
        &[(
            "author/profile.ron",
            "(format_version: 1, voices: { \"ace\": (text: \"Dry.\"), \"Ace\": (text: \"Dry and clipped.\") })",
        )],
    );
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    let mut io = Io::new("");

    runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .expect_err("two keys naming one speaker stop the command");

    assert_eq!(
        io.err(),
        "error: author/profile.ron: voices.ace: the voice keys `Ace` and `ace` name the same speaker [author.parse]\n"
    );
    assert!(
        chat.structured_prompts().is_empty() && chat.free_prompts().is_empty(),
        "no provider request was made"
    );
    assert_eq!(
        std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap(),
        before,
        "nothing was written"
    );
}

/// Rule 11, voices half: the drafting context carries the style guide, every
/// voice and that voice's samples, and the provider receives them.
#[tokio::test]
async fn the_draft_prompt_carries_the_style_guide_and_every_voice() {
    let fx = fixture();
    write_profile(
        &fx.root,
        &[
            (
                "author/profile.ron",
                "(format_version: 1, style_guide: \"style.md\", voices: { \
                 \"ace\": (file: \"voices/ace.md\", samples: [\"...Fine. Don't talk.\"]), \
                 \"Narrator\": (text: \"Plain, present tense, no asides.\") })",
            ),
            ("author/style.md", "Short sentences. Never a semicolon."),
            ("author/voices/ace.md", "Clipped and guarded."),
        ],
    );
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    let mut io = Io::new("\naccept\n");

    runner::run_draft(draft_command(&fx, &chat, false), &mut io.terminal())
        .await
        .unwrap();

    let prompts = chat.structured_prompts();
    let prompt = &prompts[0];
    assert!(
        prompt.contains("Short sentences. Never a semicolon."),
        "the style guide: {prompt}"
    );
    assert!(
        prompt.contains("--- voice `ace` ---") && prompt.contains("Clipped and guarded."),
        "the file voice: {prompt}"
    );
    assert!(
        prompt.contains("...Fine. Don't talk."),
        "the voice's samples: {prompt}"
    );
    assert!(
        prompt.contains("--- voice `Narrator` ---")
            && prompt.contains("Plain, present tense, no asides."),
        "the inline voice: {prompt}"
    );
}

/// The run `start` of the demo scene, and the accepted replacement that must be
/// the only byte change in the written file.
const DEMO_RUN: &str = "Narrator: Morning light. A folded letter on the ground, half under a shoe.";
const DRAFTED_RUN: &str = "Ace: Who goes there?";

/// One structured reply carrying a single say-line.
fn lines_reply(speaker: &str, text: &str) -> String {
    serde_json::json!({ "LINES": [{ "speaker": speaker, "text": text }] }).to_string()
}

/// Rule 12: a drafted line that breaks a rule is one correction naming the rule
/// id, the say-line's number in the reply and the rule's message, and it spends
/// one attempt; the prompt states the rule up front.
#[tokio::test]
async fn a_rule_breaking_drafted_line_spends_an_attempt_and_names_the_rule() {
    const LONG: &str = "Who goes there, stranger?";
    const SHORT: &str = "Who?";
    let fx = fixture();
    write_profile(
        &fx.root,
        &[(
            "author/profile.ron",
            "(format_version: 1, rules: [(kind: \"max_length\", max: 10)])",
        )],
    );
    let chat = Chat::structured(vec![
        Ok(lines_reply("Narrator", LONG)),
        Ok(lines_reply("Narrator", SHORT)),
    ]);
    let mut io = Io::new("");

    let outcome = runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .expect("the second draft passes the gate");

    assert_eq!(outcome, RunnerOutcome::Completed, "{}", io.err());
    let prompts = chat.structured_prompts();
    assert_eq!(
        prompts.len(),
        2,
        "the lint rejection spends one attempt and the next one lands"
    );
    assert!(
        prompts[0].contains("Keep every line to at most 10 characters."),
        "the prompt restates the rule before the gate catches a break: {}",
        prompts[0]
    );
    let count = LONG.chars().count();
    assert!(
        prompts[1].contains(&format!(
            "1. say-line 1 of your reply breaks `author.lint.length` — \
             the line holds {count} Unicode scalar values; the rule allows 10"
        )),
        "the correction names the rule, the line and the message: {}",
        prompts[1]
    );
    assert_eq!(
        std::fs::read_to_string(&fx.scene_path).unwrap(),
        fx.scene_text
            .replace(DEMO_RUN, &format!("Narrator: {SHORT}")),
        "the accepted run is the only change"
    );
}

/// Rule 12, second half: a hand-written line outside the run never blocks a
/// draft, however many rules it breaks. Every other say-line in the demo scene is
/// longer than this rule's 20 characters; the drafted run fits.
#[tokio::test]
async fn a_hand_written_break_outside_the_run_does_not_block_the_draft() {
    let fx = fixture();
    write_profile(
        &fx.root,
        &[(
            "author/profile.ron",
            "(format_version: 1, rules: [(kind: \"max_length\", max: 20)])",
        )],
    );
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    let mut io = Io::new("");

    let outcome = runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .expect("the scene's own long lines are not the drafted run's");

    assert_eq!(outcome, RunnerOutcome::Completed, "{}", io.err());
    assert_eq!(
        chat.structured_prompts().len(),
        1,
        "no attempt was spent on a line the model did not write"
    );
    assert!(
        io.err().is_empty(),
        "no correction was printed: {}",
        io.err()
    );
    assert_eq!(
        std::fs::read_to_string(&fx.scene_path).unwrap(),
        fx.scene_text.replace(DEMO_RUN, DRAFTED_RUN)
    );
}

/// Rule 13: a `speakers` rule rejects a speaker drafting's own latitude allows,
/// because it is a say-line already in the scene and an NPC id.
#[tokio::test]
async fn a_speakers_rule_rejects_a_drafted_speaker_the_scene_allows() {
    let fx = fixture();
    write_profile(
        &fx.root,
        &[(
            "author/profile.ron",
            "(format_version: 1, rules: [(kind: \"speakers\", allowed: [\"Narrator\"])])",
        )],
    );
    let chat = Chat::structured(vec![
        Ok(lines_reply("Ace", "Who goes there?")),
        Ok(lines_reply("Narrator", "Who goes there?")),
    ]);
    let mut io = Io::new("");

    let outcome = runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .expect("the narrator line passes both the latitude and the rule");

    assert_eq!(outcome, RunnerOutcome::Completed, "{}", io.err());
    let prompts = chat.structured_prompts();
    assert_eq!(prompts.len(), 2, "the rule's break is one correction");
    assert!(
        prompts[1].contains("breaks `author.lint.speaker` — the line is spoken by `Ace`; the rule allows `Narrator`"),
        "the rule narrows the latitude layer 1 allows: {}",
        prompts[1]
    );
}

/// Rule 7: a rule set `in_check: false` shapes drafts only, so it is restated in
/// the prompt and still rejects a drafted line.
#[tokio::test]
async fn an_out_of_check_rule_still_rejects_a_drafted_line_and_is_restated() {
    let fx = fixture();
    write_profile(
        &fx.root,
        &[(
            "author/profile.ron",
            "(format_version: 1, rules: [(kind: \"banned\", words: [\"okay\"], in_check: false)])",
        )],
    );
    let chat = Chat::structured(vec![
        Ok(lines_reply("Narrator", "Okay then.")),
        Ok(lines_reply("Narrator", "Fine then.")),
    ]);
    let mut io = Io::new("");

    let outcome = runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .expect("the second line is inside the rule");

    assert_eq!(outcome, RunnerOutcome::Completed, "{}", io.err());
    let prompts = chat.structured_prompts();
    assert_eq!(prompts.len(), 2, "an out-of-check rule still rejects");
    assert!(
        prompts[0].contains("Never use any of these banned entries: `okay`."),
        "the prompt restates a rule the check ignores: {}",
        prompts[0]
    );
    assert!(
        prompts[1]
            .contains("breaks `author.lint.banned` — the line contains the banned entry `okay`"),
        "the correction names the out-of-check rule: {}",
        prompts[1]
    );
}

/// Rule 11, rules half: the prompt carries the rules that apply to the target
/// scene, and not a rule whose `scenes` filter excludes it.
#[tokio::test]
async fn the_prompt_carries_the_rules_for_the_target_scene_only() {
    let fx = fixture();
    write_profile(
        &fx.root,
        &[(
            "author/profile.ron",
            "(format_version: 1, rules: [ \
             (kind: \"max_length\", max: 160), \
             (kind: \"banned\", words: [\"zyzzyva\"], scenes: [\"reunion\"])])",
        )],
    );
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    let mut io = Io::new("");

    runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .unwrap();

    let prompts = chat.structured_prompts();
    let prompt = &prompts[0];
    assert!(
        prompt.contains("Keep every line to at most 160 characters."),
        "the rule that applies to every scene: {prompt}"
    );
    assert!(
        !prompt.contains("zyzzyva"),
        "another scene's rule is not restated for this one: {prompt}"
    );
}

/// Rule 12 through exhaustion: three lint rejections print the last raw reply
/// and every correction, write nothing and fail, exactly as today's exhaustion
/// does.
#[tokio::test]
async fn three_lint_rejections_exhaust_the_attempts_and_write_nothing() {
    let fx = fixture();
    let before = std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap();
    write_profile(
        &fx.root,
        &[(
            "author/profile.ron",
            "(format_version: 1, rules: [(kind: \"max_length\", max: 5)])",
        )],
    );
    let raws = [
        lines_reply("Narrator", "First replay"),
        lines_reply("Narrator", "Second replay"),
        lines_reply("Narrator", "Third replay"),
    ];
    let chat = Chat::structured(raws.iter().map(|raw| Ok(raw.clone())).collect());
    let mut io = Io::new("");

    let error = runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .expect_err("three lint rejections exhaust the attempts");

    assert!(
        matches!(error, RunnerError::DraftExhausted),
        "the same exhaustion as a layer-1 or layer-2 rejection: {error:?}"
    );
    assert_eq!(chat.structured_prompts().len(), 3, "three attempts");
    let err = io.err();
    assert!(
        err.contains("--- best model output ---") && err.contains(raws[2].trim_end()),
        "the last raw reply prints: {err}"
    );
    assert_eq!(
        err.matches("breaks `author.lint.length`").count(),
        3,
        "every attempt's correction prints: {err}"
    );
    assert_eq!(
        std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap(),
        before,
        "nothing was written"
    );
}

/// Interactive mode runs the same gate on every regeneration: a rejected
/// regeneration spends its own attempts, and the accepted draft is the only one
/// the session can write.
#[tokio::test]
async fn interactive_regeneration_runs_the_lint_gate_again() {
    const LONG: &str = "Who goes there, stranger?";
    const SHORT: &str = "Who?";
    let fx = fixture();
    write_profile(
        &fx.root,
        &[(
            "author/profile.ron",
            "(format_version: 1, rules: [(kind: \"max_length\", max: 10)])",
        )],
    );
    let chat = Chat::structured(vec![
        Ok(lines_reply("Narrator", LONG)),
        Ok(lines_reply("Narrator", SHORT)),
        Ok(lines_reply("Narrator", LONG)),
        Ok(lines_reply("Narrator", SHORT)),
    ]);
    let mut io = Io::new("\nmake it punchier\naccept\n");

    runner::run_draft(draft_command(&fx, &chat, false), &mut io.terminal())
        .await
        .unwrap();

    let prompts = chat.structured_prompts();
    assert_eq!(prompts.len(), 4, "two rejections then two accepted drafts");
    assert!(
        prompts[1].contains("breaks `author.lint.length`"),
        "the first regeneration's second attempt saw the lint correction: {}",
        prompts[1]
    );
    assert!(
        !prompts[2].contains("Your reply was rejected") && prompts[2].contains("make it punchier"),
        "a landed draft clears the corrections before the feedback turn: {}",
        prompts[2]
    );
    assert!(
        prompts[3].contains("breaks `author.lint.length`"),
        "the feedback regeneration is gated again: {}",
        prompts[3]
    );
    assert_eq!(
        io.out()
            .matches("--- draft of `start` in first_meeting ---")
            .count(),
        2,
        "one preview per accepted draft: {}",
        io.out()
    );
    assert_eq!(
        std::fs::read_to_string(&fx.scene_path).unwrap(),
        fx.scene_text
            .replace(DEMO_RUN, &format!("Narrator: {SHORT}"))
    );
}

/// A rule the lint refuses is a profile error, so the command stops with its
/// findings before any provider call rather than drafting without rules.
#[tokio::test]
async fn an_invalid_rule_stops_the_draft_before_any_provider_call() {
    let fx = fixture();
    let before = std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap();
    write_profile(
        &fx.root,
        &[(
            "author/profile.ron",
            "(format_version: 1, rules: [(kind: \"max_length\", max: 0)])",
        )],
    );
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    let mut io = Io::new("");

    let error = runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .expect_err("an invalid rule stops the command");

    assert!(
        error.to_string().contains("authoring profile"),
        "the profile refusal: {error}"
    );
    assert!(
        io.err().contains("rules[0].max") && io.err().contains("[author.rule.invalid]"),
        "the finding prints as the check displays it: {}",
        io.err()
    );
    assert!(
        chat.structured_prompts().is_empty() && chat.free_prompts().is_empty(),
        "no provider request was made"
    );
    assert_eq!(
        std::fs::read(fx.root.join("scenes/first_meeting.unmei")).unwrap(),
        before,
        "nothing was written"
    );
}

/// One accepted one-shot draft for `scene_id` over the real attempt, staging,
/// loader and atomic writer: the exact `scenes/<id>.unmei` on this host's
/// filesystem receives the drafted run, the loader round-trips that stem to the
/// id, and every other pack byte is unchanged.
async fn assert_draft_writer_lands(scene_id: &str) {
    let fx = fixture_for(scene_id);
    let before = pack_bytes(&fx.root);
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    let mut io = Io::new("");

    let outcome = runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .unwrap_or_else(|e| panic!("{scene_id:?} should be an authorable Scene: {e}"));

    assert_eq!(outcome, RunnerOutcome::Completed, "{}", io.err());
    assert_eq!(
        fx.scene_path.file_stem().and_then(|stem| stem.to_str()),
        Some(scene_id),
        "the write lands on the exact native filename"
    );
    let written = std::fs::read_to_string(&fx.scene_path).unwrap();
    assert_eq!(
        written,
        fx.scene_text.replace(DEMO_RUN, DRAFTED_RUN),
        "the addressed run is the only change in the file"
    );

    let loaded = unmei_engine::load_pack(&fx.root).expect("the loader accepts the written file");
    assert!(
        loaded.pack.scenes.contains_key(scene_id),
        "the loader round-trips the exact stem; loaded: {:?}",
        loaded.pack.scenes.keys()
    );

    let mut expected = before;
    expected.insert(
        Path::new("scenes").join(format!("{scene_id}.unmei")),
        written.into_bytes(),
    );
    assert_eq!(
        pack_bytes(&fx.root),
        expected,
        "the drafted scene is the only pack change"
    );
}

/// Native witness: an ordinary-but-unusual stem (a dot) is authored
/// through the real runner and loader on this platform's own filesystem.
#[tokio::test]
async fn draft_writer_lands_an_ordinary_unusual_scene_stem() {
    assert_draft_writer_lands("act.one").await;
}

/// Native witness: `\` and `:` are ordinary Linux filename characters,
/// so the same real runner, staging validation and writer author
/// `scenes/back\slash.unmei` and `scenes/co:lon.unmei` exactly, while the
/// matching `#[cfg(windows)]` witness below records the opposite verdict.
#[cfg(unix)]
#[tokio::test]
async fn draft_writer_keeps_backslash_and_colon_scene_stems_ordinary_on_native_linux() {
    for scene_id in [r"back\slash", "co:lon"] {
        assert_draft_writer_lands(scene_id).await;
    }
}

/// Native witness: the same two constructions are one Windows separator
/// and one alternate-stream form, so the real runner refuses them before the
/// brief, any provider call or any write.
#[cfg(windows)]
#[tokio::test]
async fn draft_writer_refuses_backslash_and_colon_scene_stems_on_native_windows() {
    for (scene_id, expected) in [
        (r"back\slash", FilenameFault::Separator('\\')),
        ("co:lon", FilenameFault::AlternateStream),
    ] {
        let fx = fixture();
        let before = pack_bytes(&fx.root);
        let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
        let mut io = Io::new("");
        let command = DraftCommand {
            scene_id,
            ..draft_once(&fx, &chat)
        };

        match runner::run_draft(command, &mut io.terminal()).await {
            Err(RunnerError::Target(TargetError::UnsafeFilename {
                kind: FileKind::Scene,
                fault,
                ..
            })) => assert_eq!(fault, expected, "{scene_id:?}"),
            other => panic!("{scene_id:?} must be a terminal Scene target refusal: {other:?}"),
        }
        assert!(
            chat.structured_prompts().is_empty(),
            "no provider call was made"
        );
        assert_eq!(
            pack_bytes(&fx.root),
            before,
            "refusal changes no pack byte and leaves no temporary"
        );
    }
}

// The decision pin (N25) and the missing-pin note (N26)

const NOTE_ACE: &str = "note: npc `ace` has decision configs but no model pin, so its decision points always take the fallback";
const NOTE_ZED: &str = "note: npc `zed` has decision configs but no model pin, so its decision points always take the fallback";

fn create_reply() -> String {
    serde_json::json!({
        "GEN": {
            "instructions": "How does Nova greet, given trust?",
            "state_keys": ["affinity_level"],
            "criteria": { "warm": "warm", "cold": "cold", "none": "neither" },
            "fallback": "cold"
        },
        "NPC": { "id": "nova", "name": "Nova" }
    })
    .to_string()
}

fn create_command<'a>(
    fx: &'a Fixture,
    chat: &'a Chat,
    pin: Option<&'a str>,
) -> NpcCommand<'a, Chat> {
    NpcCommand {
        npc_id: "nova",
        create: true,
        interactive: false,
        decision_pin: pin,
        ..npc_command(fx, chat)
    }
}

/// Strip the demo NPC's pin and add a second unpinned NPC, `zed`, then reload
/// the fixture's pack, so the note has something to report (sorted by id).
fn unpin_pack(fx: &mut Fixture) {
    let ace = std::fs::read_to_string(fx.root.join("npcs/ace.ron")).unwrap();
    let unpinned = ace.replace(
        "    model: \"typesafe/jev-1.14\",
",
        "",
    );
    assert_ne!(ace, unpinned, "the demo pin line was removed");
    std::fs::write(fx.root.join("npcs/ace.ron"), &unpinned).unwrap();
    std::fs::write(
        fx.root.join("npcs/zed.ron"),
        unpinned.replace("id: \"ace\"", "id: \"zed\""),
    )
    .unwrap();
    fx.pack = unmei_engine::load_pack(&fx.root).unwrap().pack;
}

fn notes(io: &Io) -> Vec<String> {
    io.err()
        .lines()
        .filter(|line| line.starts_with("note: "))
        .map(str::to_string)
        .collect()
}

/// N25: `--create` writes the pin into the new NPC file; the pack loads with it.
#[tokio::test]
async fn create_writes_the_pin_into_the_new_npc_file() {
    let fx = fixture();
    let chat = Chat::free(vec![Ok(create_reply())]);
    let mut io = Io::new("");

    runner::run_npc(
        create_command(&fx, &chat, Some("pin/x")),
        &mut io.terminal(),
    )
    .await
    .unwrap();

    let written = std::fs::read_to_string(fx.root.join("npcs/nova.ron")).unwrap();
    assert!(written.contains("model: \"pin/x\""), "{written}");
    let loaded = unmei_engine::load_pack(&fx.root).unwrap();
    assert_eq!(loaded.pack.npcs["nova"].model.as_deref(), Some("pin/x"));
}

/// N25: a dry run shows the pin it would write, and writes nothing.
#[tokio::test]
async fn create_dry_run_shows_the_pin() {
    let fx = fixture();
    let before = pack_bytes(&fx.root);
    let chat = Chat::free(vec![Ok(create_reply())]);
    let mut io = Io::new("");
    let command = NpcCommand {
        dry_run: true,
        ..create_command(&fx, &chat, Some("pin/x"))
    };

    runner::run_npc(command, &mut io.terminal()).await.unwrap();

    assert!(io.out().contains("pin/x"), "{}", io.out());
    assert_eq!(pack_bytes(&fx.root), before);
}

/// `--create` on an NPC whose file exists refuses before any provider call and
/// before any dry-run output, with or without `--dry-run`.
#[tokio::test]
async fn create_on_an_existing_npc_refuses_before_any_provider_call() {
    for dry_run in [false, true] {
        let fx = fixture();
        let before = pack_bytes(&fx.root);
        let chat = Chat::free(vec![Ok(create_reply())]);
        let mut io = Io::new("");
        let command = NpcCommand {
            npc_id: "ace",
            dry_run,
            ..create_command(&fx, &chat, Some("pin/x"))
        };

        let err = runner::run_npc(command, &mut io.terminal())
            .await
            .expect_err("--create must refuse an NPC that already exists");

        assert!(
            err.to_string().contains("already exists"),
            "dry_run={dry_run}: {err}"
        );
        assert!(
            chat.free_prompts().is_empty(),
            "dry_run={dry_run}: no provider call"
        );
        assert_eq!(io.out(), "", "dry_run={dry_run}: no dry-run output");
        assert_eq!(pack_bytes(&fx.root), before);
    }
}

/// A scene with a leading BOM keeps it, once, after a draft.
#[tokio::test]
async fn draft_keeps_a_leading_bom() {
    let fx = fixture();
    std::fs::write(&fx.scene_path, format!("\u{feff}{}", fx.scene_text)).unwrap();
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    let mut io = Io::new("");

    runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .unwrap();

    let written = std::fs::read(&fx.scene_path).unwrap();
    let expected = format!("\u{feff}{}", fx.scene_text.replace(DEMO_RUN, DRAFTED_RUN));
    assert_eq!(String::from_utf8(written).unwrap(), expected);
}

/// An NPC file with a leading BOM keeps it, once, after a replace.
#[tokio::test]
async fn npc_replace_keeps_a_leading_bom() {
    let fx = fixture();
    let npc_path = fx.root.join("npcs/ace.ron");
    let plain = std::fs::read_to_string(&npc_path).unwrap();
    std::fs::write(&npc_path, format!("\u{feff}{plain}")).unwrap();
    let chat = Chat::free(vec![Ok(valid_npc_reply())]);
    let mut io = Io::new("");
    let command = NpcCommand {
        interactive: false,
        ..npc_command(&fx, &chat)
    };

    runner::run_npc(command, &mut io.terminal()).await.unwrap();

    let written = String::from_utf8(std::fs::read(&npc_path).unwrap()).unwrap();
    let body = written
        .strip_prefix('\u{feff}')
        .expect("the BOM is still the first character");
    assert!(!body.starts_with('\u{feff}'), "exactly one BOM");
    assert!(body.contains("greet"), "{body}");
    let loaded = unmei_engine::load_pack(&fx.root).unwrap();
    assert!(loaded.pack.npcs["ace"].decisions.contains_key("greet"));
}

/// N25: replace never adds, changes or removes a pin, whatever pin it is handed.
#[tokio::test]
async fn replace_leaves_the_pin_alone() {
    let fx = fixture();
    let chat = Chat::free(vec![Ok(valid_npc_reply())]);
    let mut io = Io::new("");
    let command = NpcCommand {
        interactive: false,
        decision_pin: Some("pin/other"),
        ..npc_command(&fx, &chat)
    };
    runner::run_npc(command, &mut io.terminal()).await.unwrap();
    let written = std::fs::read_to_string(fx.root.join("npcs/ace.ron")).unwrap();
    assert!(
        written.contains("model: \"typesafe/jev-1.14\""),
        "{written}"
    );
    assert!(!written.contains("pin/other"), "{written}");

    let mut fx = fixture();
    unpin_pack(&mut fx);
    let chat = Chat::free(vec![Ok(valid_npc_reply())]);
    let mut io = Io::new("");
    let command = NpcCommand {
        interactive: false,
        decision_pin: Some("pin/other"),
        ..npc_command(&fx, &chat)
    };
    runner::run_npc(command, &mut io.terminal()).await.unwrap();
    let written = std::fs::read_to_string(fx.root.join("npcs/ace.ron")).unwrap();
    assert!(!written.contains("model:"), "{written}");
}

/// N26: the gate of `author npc` notes each unpinned NPC with decision configs,
/// once per NPC sorted by id, once per command even across regenerations.
#[tokio::test]
async fn npc_gate_notes_each_unpinned_npc_once_sorted() {
    let mut fx = fixture();
    unpin_pack(&mut fx);
    let chat = Chat::free(vec![Ok(valid_npc_reply()), Ok(valid_npc_reply())]);
    let mut io = Io::new(
        "tighter
accept
",
    );

    runner::run_npc(npc_command(&fx, &chat), &mut io.terminal())
        .await
        .unwrap();

    assert_eq!(notes(&io), vec![NOTE_ACE.to_string(), NOTE_ZED.to_string()]);
    assert!(!io.out().contains("note:"), "notes go to stderr only");
}

/// N26: with a pinned pack there is no note; for `--create` the newly pinned
/// NPC is not reported but another unpinned NPC still is.
#[tokio::test]
async fn npc_gate_note_skips_pinned_and_the_created_npc() {
    let fx = fixture();
    let chat = Chat::free(vec![Ok(valid_npc_reply())]);
    let mut io = Io::new("");
    let command = NpcCommand {
        interactive: false,
        ..npc_command(&fx, &chat)
    };
    runner::run_npc(command, &mut io.terminal()).await.unwrap();
    assert!(notes(&io).is_empty(), "{}", io.err());

    let mut fx = fixture();
    unpin_pack(&mut fx);
    let chat = Chat::free(vec![Ok(create_reply())]);
    let mut io = Io::new("");
    runner::run_npc(
        create_command(&fx, &chat, Some("pin/x")),
        &mut io.terminal(),
    )
    .await
    .unwrap();
    assert_eq!(notes(&io), vec![NOTE_ACE.to_string(), NOTE_ZED.to_string()]);
    assert!(!io.err().contains("`nova`"), "{}", io.err());
}

/// N26: the gate of `author draft` carries the same note, once.
#[tokio::test]
async fn draft_gate_notes_each_unpinned_npc_once_sorted() {
    let mut fx = fixture();
    unpin_pack(&mut fx);
    let chat = Chat::structured(vec![Ok(valid_draft_reply())]);
    let mut io = Io::new("");

    runner::run_draft(draft_once(&fx, &chat), &mut io.terminal())
        .await
        .unwrap();

    assert_eq!(notes(&io), vec![NOTE_ACE.to_string(), NOTE_ZED.to_string()]);
    assert!(!io.out().contains("note:"), "notes go to stderr only");
}

fn translate_scene_command<'a>(
    fx: &'a Fixture,
    chat: &'a Chat,
    profile: Option<&'a unmei_engine::author::AuthorProfile>,
    tag: &'a str,
    all: bool,
    interactive: bool,
    dry_run: bool,
) -> runner::TranslateCommand<'a, Chat> {
    runner::TranslateCommand {
        pack: &fx.pack,
        copies: &NO_COPIES,
        pack_root: &fx.root,
        profile,
        tag,
        scene_id: Some(&fx.scene_id),
        all,
        brief: Some("keep it short"),
        interactive,
        dry_run,
        client: chat,
        model: "author/m1",
    }
}

fn translate_meta_command<'a>(
    fx: &'a Fixture,
    chat: &'a Chat,
    profile: Option<&'a unmei_engine::author::AuthorProfile>,
    tag: &'a str,
    all: bool,
    interactive: bool,
    dry_run: bool,
) -> runner::TranslateCommand<'a, Chat> {
    runner::TranslateCommand {
        pack: &fx.pack,
        copies: &NO_COPIES,
        pack_root: &fx.root,
        profile,
        tag,
        scene_id: None,
        all,
        brief: Some("keep it short"),
        interactive,
        dry_run,
        client: chat,
        model: "author/m1",
    }
}

fn full_scene_reply() -> String {
    "(\n\
        say: {\n\
            (\"Narrator\", \"Morning light. A folded letter on the ground, half under a shoe.\"): \"N1\",\n\
            (\"Ace\", \"You're not from around here, are you?\"): \"A1\",\n\
            (\"Ace\", \"A letter? Ah... you saw that.\"): \"A2\",\n\
            (\"Ace\", \"...Fine, don't talk. See if I care.\"): \"A3\",\n\
        },\n\
        choices: {\n\
            \"Ask about the letter\": \"C1\",\n\
            \"Stay silent\": \"C2\",\n\
        },\n\
    )"
    .to_string()
}

fn partial_scene_reply() -> String {
    "(\n\
        say: {\n\
            (\"Ace\", \"You're not from around here, are you?\"): \"A1\",\n\
            (\"Ace\", \"A letter? Ah... you saw that.\"): \"A2\",\n\
            (\"Ace\", \"...Fine, don't talk. See if I care.\"): \"A3\",\n\
        },\n\
        choices: {\n\
            \"Ask about the letter\": \"C1\",\n\
            \"Stay silent\": \"C2\",\n\
        },\n\
    )"
    .to_string()
}

#[tokio::test]
async fn translate_scene_one_shot_writes_and_creates_minimal_lang_ron() {
    let fx = fixture();
    let chat = Chat::free(vec![Ok(full_scene_reply())]);
    let mut io = Io::new("");

    let outcome = runner::run_translate(
        translate_scene_command(&fx, &chat, None, "ja", false, false, false),
        &mut io.terminal(),
    )
    .await
    .unwrap();

    assert_eq!(outcome, RunnerOutcome::Completed);
    let lang_text = std::fs::read_to_string(fx.root.join("lang/ja/lang.ron")).unwrap();
    assert!(lang_text.contains("format_version: 1"), "{lang_text}");
    let loaded = unmei_engine::load_pack(&fx.root).unwrap();
    let outcome = unmei_engine::lang::load(&fx.root, Some(&loaded.pack));
    assert!(outcome.language("ja").is_some(), "{:?}", outcome.findings());
    let scene_text =
        std::fs::read_to_string(fx.root.join("lang/ja/scenes/first_meeting.ron")).unwrap();
    for value in ["N1", "A1", "A2", "A3", "C1", "C2"] {
        assert!(scene_text.contains(value), "missing {value}: {scene_text}");
    }
    let prompts = chat.free_prompts();
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].contains("Morning light."), "{}", prompts[0]);
    assert!(prompts[0].contains("The letter"), "{}", prompts[0]);
    assert!(
        io.out().contains("Wrote lang/ja/scenes/first_meeting.ron"),
        "{}",
        io.out()
    );
}

#[tokio::test]
async fn translate_scene_prompt_carries_profile_guidance_glossary_and_rules() {
    let fx = fixture();
    write_profile(
        &fx.root,
        &[
            (
                "author/profile.ron",
                "(format_version: 1, style_guide: \"style.md\", \
                 voices: { \"ace\": (text: \"Clipped.\", samples: [\"Sample line\"]) }, \
                 translations: { \"ja\": (text: \"Japanese guidance\", \
                     glossary: { \"Ace\": \"エース\" }, \
                     rules: [(kind: \"max_length\", max: 20, in_check: false)]) })",
            ),
            ("author/style.md", "Short sentences."),
        ],
    );
    let profile = unmei_engine::author::load(&fx.root, Some(&fx.pack))
        .profile()
        .cloned()
        .unwrap();
    let chat = Chat::free(vec![Ok(full_scene_reply())]);
    let mut io = Io::new("");

    runner::run_translate(
        translate_scene_command(&fx, &chat, Some(&profile), "ja", false, false, true),
        &mut io.terminal(),
    )
    .await
    .unwrap();

    let prompts = chat.free_prompts();
    let prompt = &prompts[0];
    for needle in [
        "Short sentences.",
        "Clipped.",
        "Sample line",
        "Japanese guidance",
        "Ace => エース",
        "Keep every line to at most 20 characters.",
        "The letter",
        "Morning light.",
    ] {
        assert!(prompt.contains(needle), "prompt missing {needle}: {prompt}");
    }
    assert!(
        io.out().contains("--dry-run: nothing written"),
        "{}",
        io.out()
    );
    assert!(
        !fx.root.join("lang").exists(),
        "--dry-run wrote a lang folder"
    );
}

#[tokio::test]
async fn translate_scene_default_skips_existing_and_prunes_stale() {
    let fx = fixture();
    let existing = "(\n\
        say: {\n\
            (\"Narrator\", \"Morning light. A folded letter on the ground, half under a shoe.\"): \"N existing\",\n\
            (\"Ace\", \"Old line.\"): \"stale\",\n\
        },\n\
        choices: {\n\
            \"Old choice\": \"stale\",\n\
        },\n\
    )";
    let path = fx.root.join("lang/ja/scenes/first_meeting.ron");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, existing).unwrap();
    let chat = Chat::free(vec![Ok(partial_scene_reply())]);
    let mut io = Io::new("");

    runner::run_translate(
        translate_scene_command(&fx, &chat, None, "ja", false, false, false),
        &mut io.terminal(),
    )
    .await
    .unwrap();

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("N existing"), "{after}");
    for value in ["A1", "A2", "A3", "C1", "C2"] {
        assert!(after.contains(value), "missing {value}: {after}");
    }
    assert!(!after.contains("Old line."), "stale say survived: {after}");
    assert!(
        !after.contains("Old choice"),
        "stale choice survived: {after}"
    );
}

#[tokio::test]
async fn translate_scene_all_redrafts_existing_entries() {
    let fx = fixture();
    let existing = "(\n\
        say: {\n\
            (\"Narrator\", \"Morning light. A folded letter on the ground, half under a shoe.\"): \"N old\",\n\
        },\n\
        choices: {},\n\
    )";
    let path = fx.root.join("lang/ja/scenes/first_meeting.ron");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, existing).unwrap();
    let chat = Chat::free(vec![Ok(full_scene_reply())]);
    let mut io = Io::new("");

    runner::run_translate(
        translate_scene_command(&fx, &chat, None, "ja", true, false, false),
        &mut io.terminal(),
    )
    .await
    .unwrap();

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("N1"), "all did not re-draft: {after}");
    assert!(!after.contains("N old"), "{after}");
}

#[tokio::test]
async fn translate_scene_exhaustion_retries_three_times_and_writes_nothing() {
    let fx = fixture();
    let before = pack_bytes(&fx.root);
    let chat = Chat::free(vec![
        Ok("not ron".to_string()),
        Ok("not ron".to_string()),
        Ok("not ron".to_string()),
    ]);
    let mut io = Io::new("");

    let error = runner::run_translate(
        translate_scene_command(&fx, &chat, None, "ja", false, false, false),
        &mut io.terminal(),
    )
    .await
    .unwrap_err();

    assert!(matches!(error, RunnerError::TranslateExhausted), "{error}");
    let prompts = chat.free_prompts();
    assert_eq!(prompts.len(), 3);
    assert!(prompts[1].contains("not valid RON"), "{}", prompts[1]);
    assert!(io.err().contains("best model output"), "{}", io.err());
    assert!(io.err().contains("validation errors"), "{}", io.err());
    assert_eq!(pack_bytes(&fx.root), before);
}

#[tokio::test]
async fn translate_scene_interactive_accept_discard_feedback_and_accept_rest() {
    let fx = fixture();
    let fresh = "(say: { (\"Ace\", \"You're not from around here, are you?\"): \"A1 warm\" })";
    let chat = Chat::free(vec![Ok(full_scene_reply()), Ok(fresh.to_string())]);
    let mut io = Io::new("accept\nmake it warmer\naccept\ndiscard\naccept-rest\n");

    let outcome = runner::run_translate(
        translate_scene_command(&fx, &chat, None, "ja", false, true, false),
        &mut io.terminal(),
    )
    .await
    .unwrap();

    assert_eq!(outcome, RunnerOutcome::Completed);
    let prompts = chat.free_prompts();
    assert_eq!(prompts.len(), 2);
    assert!(prompts[1].contains("make it warmer"), "{}", prompts[1]);
    assert!(
        prompts[1].contains("Previous translation for this entry: A1"),
        "{}",
        prompts[1]
    );
    let after = std::fs::read_to_string(fx.root.join("lang/ja/scenes/first_meeting.ron")).unwrap();
    for value in ["N1", "A1 warm", "A2", "A3", "C2"] {
        assert!(after.contains(value), "missing {value}: {after}");
    }
    assert!(!after.contains(": \"A1\""), "old draft survived: {after}");
    assert!(
        !after.contains("Ask about the letter"),
        "discarded choice was written: {after}"
    );
}

#[tokio::test]
async fn translate_meta_writes_metadata_and_copy_override() {
    let fx = fixture();
    let reply = "(name: \"日本語\", pack_name: \"テストパック\", tagline: \"短い\", \
                 speakers: { \"ace\": \"エース\" }, \
                 copy: { \"play.deciding\": \"{npc}は考え中\" })";
    let chat = Chat::free(vec![Ok(reply.to_string())]);
    let mut io = Io::new("");

    let outcome = runner::run_translate(
        translate_meta_command(&fx, &chat, None, "ja", false, false, false),
        &mut io.terminal(),
    )
    .await
    .unwrap();

    assert_eq!(outcome, RunnerOutcome::Completed);
    let text = std::fs::read_to_string(fx.root.join("lang/ja/lang.ron")).unwrap();
    for needle in ["日本語", "テストパック", "短い", "エース", "{npc}は考え中"] {
        assert!(text.contains(needle), "missing {needle}: {text}");
    }
    let loaded = unmei_engine::load_pack(&fx.root).unwrap();
    let outcome = unmei_engine::lang::load(&fx.root, Some(&loaded.pack));
    assert!(outcome.language("ja").is_some(), "{:?}", outcome.findings());
    assert!(io.out().contains("Wrote lang/ja/lang.ron"), "{}", io.out());
}
