//! `INV-09` of spec #391: a command prepares its inputs once. The status report
//! renders the pack load's own `lang/` outcome and reads no `ui/` plugin; an
//! authoring command builds one checked Pack-key inventory and reads its prompt
//! inputs from disk once across the retry loop.

use std::collections::VecDeque;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::*;
use crate::loads::{self, Counts};
use crate::provider::{AuthorChat, Message, ProviderError, ShapeProblem, StructuredOutput};

const DEMO_SCENES: [&str; 3] = ["first_meeting", "reunion", "epilogue"];
const GLOSSARY_TERM: &str = "a guarded student";
const SCENE_BLOCK: &str =
    "The whole target scene (source language; translate only the listed entries):";

/// A private copy of the demo pack, so a test's poisoning stays in its own
/// temp directory.
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn fixture() -> Fixture {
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
    Fixture { _dir: dir, root }
}

fn write_file(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn with_languages(fx: &Fixture) {
    write_file(
        &fx.root.join("lang/ja/lang.ron"),
        "(format_version: 1, name: \"日本語\")",
    );
    write_file(
        &fx.root.join("lang/fr/lang.ron"),
        "(format_version: 1, name: \"Français\")",
    );
}

struct ChatInner {
    replies: Mutex<VecDeque<Result<String, ProviderError>>>,
    calls: Mutex<Vec<Vec<Message>>>,
    /// A file removed once the command's first request has arrived, so a second
    /// disk read of a prompt input would find it gone.
    remove_on_first_call: Mutex<Option<PathBuf>>,
}

/// A scripted chat client: replies in order, records every request batch and
/// can remove one pack file as the first request lands.
#[derive(Clone)]
struct Chat {
    inner: Arc<ChatInner>,
}

impl Chat {
    fn new(replies: Vec<Result<String, ProviderError>>) -> Self {
        Chat {
            inner: Arc::new(ChatInner {
                replies: Mutex::new(replies.into()),
                calls: Mutex::new(Vec::new()),
                remove_on_first_call: Mutex::new(None),
            }),
        }
    }

    fn invalid_attempts(reply: &str) -> Self {
        Chat::new(vec![
            Ok(reply.to_string()),
            Ok(reply.to_string()),
            Ok(reply.to_string()),
        ])
    }

    fn remove_on_first_call(&self, path: &Path) {
        *self.inner.remove_on_first_call.lock().unwrap() = Some(path.to_path_buf());
    }

    fn prompts(&self) -> Vec<String> {
        self.inner
            .calls
            .lock()
            .unwrap()
            .iter()
            .map(|batch| {
                batch
                    .iter()
                    .map(|message| message.content.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect()
    }

    fn reply(&self, messages: &[Message]) -> Result<String, ProviderError> {
        self.inner.calls.lock().unwrap().push(messages.to_vec());
        if let Some(path) = self.inner.remove_on_first_call.lock().unwrap().take() {
            let _ = std::fs::remove_file(path);
        }
        self.inner
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Err(ProviderError::Shape(ShapeProblem::NotJson)))
    }
}

impl AuthorChat for Chat {
    async fn complete(&self, _model: &str, messages: &[Message]) -> Result<String, ProviderError> {
        self.reply(messages)
    }

    async fn complete_structured(
        &self,
        _model: &str,
        messages: &[Message],
        _structured: &StructuredOutput,
    ) -> Result<String, ProviderError> {
        self.reply(messages)
    }
}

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

/// The provider's environment key is the one setting the command reads from
/// the process; the scripted chat never reaches the network.
fn with_api_key() {
    if std::env::var_os("UNMEI_API_KEY").is_none() {
        std::env::set_var("UNMEI_API_KEY", "oracle-test-key");
    }
}

fn npc_args(root: &Path) -> NpcArgs {
    NpcArgs {
        npc_id: "ace".to_string(),
        question: "greet".to_string(),
        question_type: None,
        create: false,
        brief: Some("warm greeting".to_string()),
        brief_file: None,
        interactive: false,
        pack: Some(root.to_path_buf()),
        model: Some("author/m1".to_string()),
        decision_model: None,
        base_url: Some("http://127.0.0.1:1/api".to_string()),
        dry_run: true,
    }
}

fn draft_args(root: &Path) -> DraftArgs {
    DraftArgs {
        scene_id: "first_meeting".to_string(),
        from: Some("start#2".to_string()),
        list: false,
        brief: Some("keep it short".to_string()),
        brief_file: None,
        interactive: false,
        pack: Some(root.to_path_buf()),
        model: Some("author/m1".to_string()),
        base_url: Some("http://127.0.0.1:1/api".to_string()),
        dry_run: true,
    }
}

fn translate_args(root: &Path, scene_id: Option<&str>, meta: bool) -> TranslateArgs {
    TranslateArgs {
        scene_id: scene_id.map(str::to_string),
        lang: Some("ja".to_string()),
        meta,
        status: false,
        all: false,
        interactive: false,
        brief: Some("polite".to_string()),
        brief_file: None,
        pack: Some(root.to_path_buf()),
        model: Some("author/m1".to_string()),
        base_url: Some("http://127.0.0.1:1/api".to_string()),
        dry_run: true,
    }
}

/// `translate --status` reads the pack once: the pack load's own `lang/`
/// outcome is the one it renders, and no `ui/` plugin is loaded on the side.
#[test]
fn status_command_loads_the_pack_once_and_reads_neither_lang_nor_ui_again() {
    let fx = fixture();
    with_languages(&fx);
    let chat = Chat::new(Vec::new());
    let mut io = Io::new("");

    loads::reset();
    let args = TranslateArgs {
        scene_id: None,
        lang: None,
        meta: false,
        status: true,
        all: false,
        interactive: false,
        brief: None,
        brief_file: None,
        pack: Some(fx.root.clone()),
        model: None,
        base_url: None,
        dry_run: false,
    };
    let result = translate(args, |_| chat.clone(), &mut io.terminal());

    assert!(result.is_ok(), "{:?}\n{}", result.err(), io.err());
    assert_eq!(
        loads::counts(),
        Counts {
            packs: 1,
            languages: 0,
            plugins: 0,
            inventories: 0,
        },
        "one pack load, no second lang or ui read"
    );
    let printed = io.out();
    assert!(printed.contains("ja (日本語)"), "{printed}");
    assert!(printed.contains("fr (Français)"), "{printed}");
}

/// The status report compares the source's entries against `lang/` once, so a
/// `lang/` folder that is gone after the pack loaded still reports its
/// languages: the report reads nothing from disk.
#[test]
fn status_report_renders_the_languages_the_pack_load_already_has() {
    let fx = fixture();
    with_languages(&fx);
    let loaded = loads::pack(&fx.root).expect("the fixture pack loads");
    std::fs::remove_dir_all(fx.root.join("lang")).unwrap();

    let report = status_report(&loaded, None).expect("the report renders");

    assert!(report.contains("ja (日本語)"), "{report}");
    assert!(report.contains("fr (Français)"), "{report}");
    assert!(report.contains("missing:"), "{report}");
}

/// `author npc` builds one checked inventory for the whole command and reads
/// the glossary once: every retry carries the same prompt context.
#[test]
fn npc_command_builds_one_inventory_and_reads_its_prompt_once() {
    with_api_key();
    let fx = fixture();
    let chat = Chat::invalid_attempts("not json");
    chat.remove_on_first_call(&fx.root.join("pack.glossary.md"));
    let mut io = Io::new("");

    loads::reset();
    let result = npc(npc_args(&fx.root), |_| chat.clone(), &mut io.terminal());

    assert!(
        result.is_err(),
        "three invalid replies exhaust the attempts"
    );
    assert_eq!(
        loads::counts().inventories,
        1,
        "one checked Pack-key inventory for the whole command"
    );
    let prompts = chat.prompts();
    assert_eq!(prompts.len(), 3, "three attempts");
    assert!(prompts[0].contains(GLOSSARY_TERM), "{}", prompts[0]);
    assert!(
        prompts[1].contains(GLOSSARY_TERM),
        "the retry re-read no prompt input: {}",
        prompts[1]
    );
    assert!(prompts[2].contains(GLOSSARY_TERM), "{}", prompts[2]);
}

/// `author draft` builds one checked inventory for the whole command and reads
/// the cast and glossary once: every retry carries the same prompt context.
#[test]
fn draft_command_builds_one_inventory_and_reads_its_prompt_once() {
    with_api_key();
    let fx = fixture();
    let chat = Chat::invalid_attempts("not json");
    chat.remove_on_first_call(&fx.root.join("npcs/ace.ron"));
    let mut io = Io::new("");

    loads::reset();
    let result = draft(draft_args(&fx.root), |_| chat.clone(), &mut io.terminal());

    assert!(
        result.is_err(),
        "three invalid replies exhaust the attempts"
    );
    assert_eq!(
        loads::counts().inventories,
        1,
        "one checked Pack-key inventory for the whole command"
    );
    let prompts = chat.prompts();
    assert_eq!(prompts.len(), 3, "three attempts");
    assert!(prompts[0].contains("npcs/ace.ron"), "{}", prompts[0]);
    assert!(
        prompts[1].contains("npcs/ace.ron"),
        "the retry re-read no prompt input: {}",
        prompts[1]
    );
    assert!(prompts[2].contains("npcs/ace.ron"), "{}", prompts[2]);
}

/// `author translate` reads the target scene and the glossary once: every
/// retry carries the same prompt context.
#[test]
fn translate_command_reads_its_scene_and_glossary_once() {
    with_api_key();
    let fx = fixture();
    let chat = Chat::invalid_attempts("not ron");
    chat.remove_on_first_call(&fx.root.join("scenes/first_meeting.unmei"));
    let mut io = Io::new("");

    loads::reset();
    let result = translate(
        translate_args(&fx.root, Some("first_meeting"), false),
        |_| chat.clone(),
        &mut io.terminal(),
    );

    assert!(
        result.is_err(),
        "three invalid replies exhaust the attempts"
    );
    let prompts = chat.prompts();
    assert_eq!(prompts.len(), 3, "three attempts");
    assert!(prompts[0].contains(SCENE_BLOCK), "{}", prompts[0]);
    assert!(
        prompts[1].contains(SCENE_BLOCK),
        "the retry re-read no prompt input: {}",
        prompts[1]
    );
    assert!(prompts[2].contains(GLOSSARY_TERM), "{}", prompts[2]);
}

/// The metadata plan enumerates the copy table from the pack load's own `ui/`
/// outcome instead of loading the plugin a second time.
#[test]
fn translate_meta_plan_reuses_the_pack_loads_plugin() {
    with_api_key();
    let fx = fixture();
    let chat = Chat::invalid_attempts("not ron");
    let mut io = Io::new("");

    loads::reset();
    let result = translate(
        translate_args(&fx.root, None, true),
        |_| chat.clone(),
        &mut io.terminal(),
    );

    assert!(
        result.is_err(),
        "three invalid replies exhaust the attempts"
    );
    assert_eq!(
        loads::counts().plugins,
        0,
        "the plan reuses the pack load's ui/ outcome"
    );
    assert_eq!(loads::counts().packs, 1, "one pack load for the command");
}

/// The CLI's language-file schemas read exactly what the engine's `lang/`
/// loader reads, so the two schemas can be deduplicated without drift.
#[test]
fn translate_file_schemas_agree_with_the_engines_language_pack() {
    let fx = fixture();
    let lang_ron = fx.root.join("lang/ja/lang.ron");
    write_file(
        &lang_ron,
        "(format_version: 1, name: \"日本語\", pack_name: \"テスト\", tagline: \"短い\", speakers: { \"ace\": \"エース\" })",
    );
    let scene_ron = fx.root.join("lang/ja/scenes/first_meeting.ron");
    write_file(
        &scene_ron,
        "(\n    say: {\n        (\"Ace\", \"You're not from around here.\"): \"ここから来たわけじゃないのね。\",\n    },\n    choices: {},\n)",
    );

    let loaded = loads::pack(&fx.root).expect("the fixture pack loads");
    let language = loaded
        .lang
        .language("ja")
        .expect("the engine parses the language pack");
    let (meta, _) = crate::translate::files::read_meta_file(&lang_ron, "lang/ja/lang.ron")
        .expect("the CLI reads the language file")
        .expect("the language file exists");
    assert_eq!(meta.name, language.name);
    assert_eq!(meta.pack_name, language.pack_name);
    assert_eq!(meta.tagline, language.tagline);
    assert_eq!(meta.speakers, language.speakers);

    let (scene, _) =
        crate::translate::files::read_scene_file(&scene_ron, "lang/ja/scenes/main.ron")
            .expect("the CLI reads the scene file")
            .expect("the scene file exists");
    let translation = language
        .scenes
        .get("first_meeting")
        .expect("the engine parses the scene translation");
    assert_eq!(scene.say, translation.say);
    assert_eq!(scene.choices, translation.choices);
}
