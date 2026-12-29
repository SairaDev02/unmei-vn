use std::collections::BTreeMap;
use std::path::Path;

use unmei::translate::gate::{validate_meta, validate_scene};
use unmei::translate::plan::{plan_meta, plan_scene, scene_entries, DraftEntry};
use unmei::translate::status::render_status;
use unmei_engine::author;
use unmei_engine::{load_pack, Pack};

fn write_file(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn fixture() -> (tempfile::TempDir, Pack) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_file(
        &root.join("pack.ron"),
        "(name: \"Test Pack\", entry: \"main\", tagline: \"A short tagline\")",
    );
    write_file(&root.join("state.ron"), "(player: \"friend\", trust: 1,)");
    write_file(
        &root.join("npcs/ace.ron"),
        "(id: \"ace\", name: \"Ace\", decisions: {})",
    );
    write_file(
        &root.join("scenes/main.unmei"),
        "Narrator: Hello {player}.\n\
         Ace: Trust me.\n\
         choice\n\
         \x20 \"Ask\" -> next\n\
         \x20 \"Leave\" -> next\n\
         end\n\
         label next\n\
         Narrator: Done.\n",
    );
    write_file(
        &root.join("author/profile.ron"),
        "(\n\
             format_version: 1,\n\
             style_guide: \"style.md\",\n\
             voices: { \"ace\": (text: \"Clipped.\", samples: [\"Done.\"]) },\n\
             translations: {\n\
                 \"ja\": (\n\
                     text: \"Use polite Japanese.\",\n\
                     glossary: { \"Ace\": \"エース\" },\n\
                     rules: [\n\
                         (kind: \"max_length\", max: 12, in_check: false),\n\
                         (kind: \"banned\", words: [\"NG\"]),\n\
                     ],\n\
                 ),\n\
             },\n\
         )",
    );
    write_file(&root.join("author/style.md"), "Short lines.");
    let pack = load_pack(root).unwrap().pack;
    (dir, pack)
}

fn profile(root: &Path, pack: &Pack) -> author::AuthorProfile {
    author::load(root, Some(pack))
        .profile()
        .cloned()
        .expect("profile loads")
}

#[test]
fn scene_gate_enforces_placeholders_lint_and_source_keys() {
    let (dir, pack) = fixture();
    let profile = profile(dir.path(), &pack);
    let entries = scene_entries(pack.scenes.get("main").unwrap());
    let good = "(\n\
        say: {\n\
            (\"Narrator\", \"Hello {player}.\"): \"やあ {player}\",\n\
            (\"Ace\", \"Trust me.\"): \"信じて。\",\n\
            (\"Narrator\", \"Done.\"): \"終わり。\",\n\
        },\n\
        choices: {\n\
            \"Ask\": \"聞く\",\n\
            \"Leave\": \"去る\",\n\
        },\n\
    )";
    let accepted = validate_scene(good, &pack, Some(&profile), "ja", "main", &entries).unwrap();
    assert_eq!(
        accepted.entries.get(&DraftEntry::Say {
            speaker: "Ace".into(),
            source: "Trust me.".into(),
        }),
        Some(&"信じて。".to_string())
    );

    let bad = "(\n\
        say: {\n\
            (\"Narrator\", \"Hello {player}.\"): \"こんにちは。\",\n\
            (\"Ace\", \"Trust me.\"): \"This line is too long and NG.\",\n\
            (\"Narrator\", \"Done.\"): \"終わり。\",\n\
        },\n\
        choices: {\n\
            \"Ask\": \"聞く\",\n\
            \"Leave\": \"去る\",\n\
        },\n\
    )";
    let errors = validate_scene(bad, &pack, Some(&profile), "ja", "main", &entries).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.contains("drops the placeholder `{player}`")),
        "{errors:?}"
    );
    assert!(
        errors.iter().any(|e| e.contains("author.lint.length")),
        "{errors:?}"
    );
    assert!(
        errors.iter().any(|e| e.contains("author.lint.banned")),
        "{errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|e| e.contains("say (\"Ace\", \"Trust me.\")")),
        "{errors:?}"
    );

    let extra = "(\n\
        say: {\n\
            (\"Narrator\", \"Hello {player}.\"): \"やあ {player}\",\n\
            (\"Ace\", \"Trust me.\"): \"信じて。\",\n\
            (\"Narrator\", \"Done.\"): \"終わり。\",\n\
            (\"Ace\", \"Not in the scene.\"): \"余分\",\n\
        },\n\
        choices: {\n\
            \"Ask\": \"聞く\",\n\
            \"Leave\": \"去る\",\n\
        },\n\
    )";
    let errors = validate_scene(extra, &pack, Some(&profile), "ja", "main", &entries).unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("Not in the scene.")),
        "{errors:?}"
    );
}

#[test]
fn meta_gate_validates_copy_placeholders_caps_lint_and_records_extras() {
    let (dir, pack) = fixture();
    let profile = profile(dir.path(), &pack);

    let bad_placeholder = "(copy: { \"play.deciding\": \"{wrong} decides\" })";
    let errors = validate_meta(bad_placeholder, &pack, Some(&profile), "ja", &[]).unwrap_err();
    assert!(errors.iter().any(|e| e.contains("`{npc}`")), "{errors:?}");
    assert!(errors.iter().any(|e| e.contains("`{wrong}`")), "{errors:?}");

    let unknown = "(copy: { \"no.such.key\": \"text\" })";
    let errors = validate_meta(unknown, &pack, Some(&profile), "ja", &[]).unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("lang.copy.unknown")),
        "{errors:?}"
    );

    let long = format!(
        "(copy: {{ \"title.row.continue\": \"{}\" }})",
        "a".repeat(513)
    );
    let errors = validate_meta(&long, &pack, Some(&profile), "ja", &[]).unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("cap is 512")),
        "{errors:?}"
    );

    let entries = vec![DraftEntry::PackName {
        source: "Test Pack".into(),
    }];
    let lint = "(pack_name: \"NG\")";
    let errors = validate_meta(lint, &pack, Some(&profile), "ja", &entries).unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("author.lint.banned")),
        "{errors:?}"
    );

    let extra = "(\n\
        pack_name: \"テスト\",\n\
        copy: { \"play.deciding\": \"{npc}は考え中\" },\n\
    )";
    let accepted = validate_meta(extra, &pack, Some(&profile), "ja", &entries).unwrap();
    assert_eq!(
        accepted.entries.get(&DraftEntry::PackName {
            source: "Test Pack".into()
        }),
        Some(&"テスト".to_string())
    );
    assert!(accepted.entries.keys().any(|entry| matches!(
        entry,
        DraftEntry::Copy { id, .. } if id == "play.deciding"
    )));
}

#[test]
fn plans_target_missing_and_stale_and_status_reports_them() {
    let (dir, pack) = fixture();
    let root = dir.path();
    write_file(
        &root.join("lang/ja/lang.ron"),
        "(\n\
            format_version: 1,\n\
            name: \"日本語\",\n\
            tagline: \"短い\",\n\
            speakers: { \"ace\": \"エース\" },\n\
        )",
    );
    write_file(
        &root.join("lang/ja/scenes/main.ron"),
        "(\n\
            say: {\n\
                (\"Narrator\", \"Hello {player}.\"): \"やあ {player}\",\n\
                (\"Ace\", \"Old line.\"): \"古い\",\n\
            },\n\
            choices: {},\n\
        )",
    );

    let copies = BTreeMap::new();
    let scene_plan = plan_scene(&pack, "main", "ja", root, false).unwrap();
    assert_eq!(scene_plan.stale, 1);
    assert!(scene_plan.targets.iter().any(|entry| matches!(
        entry,
        DraftEntry::Say { source, .. } if source == "Trust me."
    )));
    assert!(!scene_plan.targets.iter().any(|entry| matches!(
        entry,
        DraftEntry::Say { source, .. } if source == "Hello {player}."
    )));

    let meta_plan = plan_meta(&pack, "ja", root, false, &copies).unwrap();
    assert!(meta_plan
        .targets
        .iter()
        .any(|entry| matches!(entry, DraftEntry::PackName { .. })));

    let lang = unmei_engine::lang::load(root, Some(&pack));
    let status = render_status(&pack, &lang, None).unwrap();
    assert!(status.contains("ja (日本語)"), "{status}");
    assert!(status.contains("missing:"), "{status}");
    assert!(status.contains("Trust me."), "{status}");
    assert!(status.contains("stale:"), "{status}");
    assert!(status.contains("Old line."), "{status}");

    let only = render_status(&pack, &lang, Some("ja")).unwrap();
    assert!(only.contains("ja (日本語)"), "{only}");
    let virtual_fr = render_status(&pack, &lang, Some("fr")).unwrap();
    assert!(virtual_fr.contains("fr: 0/"), "{virtual_fr}");
    assert!(virtual_fr.contains("missing:"), "{virtual_fr}");
}

#[test]
fn meta_plan_default_targets_completeness_metadata_and_skips_existing() {
    let (dir, pack) = fixture();
    let root = dir.path();
    let plan = plan_meta(&pack, "ja", root, false, &BTreeMap::new()).unwrap();
    let kinds: BTreeMap<String, usize> =
        plan.targets.iter().fold(BTreeMap::new(), |mut acc, entry| {
            let kind = match entry {
                DraftEntry::PackName { .. } => "pack_name",
                DraftEntry::Tagline { .. } => "tagline",
                DraftEntry::Speaker { .. } => "speaker",
                DraftEntry::Copy { .. } => "copy",
                DraftEntry::Value { .. } => "value",
                _ => "other",
            };
            *acc.entry(kind.to_string()).or_default() += 1;
            acc
        });
    assert_eq!(kinds.get("pack_name"), Some(&1));
    assert_eq!(kinds.get("tagline"), Some(&1));
    assert_eq!(kinds.get("speaker"), Some(&1));
    assert!(!kinds.contains_key("value"));
}

#[test]
fn writes_refuse_a_target_that_changed_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let scene_path = root.join("lang/ja/scenes/main.ron");
    std::fs::create_dir_all(scene_path.parent().unwrap()).unwrap();
    std::fs::write(&scene_path, "changed meanwhile").unwrap();
    let error = unmei::translate::files::write_scene_file(
        root,
        "ja",
        "main",
        &unmei::translate::SceneFile::default(),
        Some("original"),
        true,
    )
    .unwrap_err();
    assert!(error.contains("changed while drafting"), "{error}");
    assert_eq!(
        std::fs::read_to_string(&scene_path).unwrap(),
        "changed meanwhile"
    );
    assert!(!root.join("lang/ja/lang.ron").exists());

    let meta_path = root.join("lang/fr/lang.ron");
    std::fs::create_dir_all(meta_path.parent().unwrap()).unwrap();
    std::fs::write(&meta_path, "changed meanwhile").unwrap();
    let error = unmei::translate::files::write_meta_file(
        root,
        "fr",
        &unmei::translate::MetaFile::minimal("fr"),
        Some("original"),
    )
    .unwrap_err();
    assert!(error.contains("changed while drafting"), "{error}");
    assert_eq!(
        std::fs::read_to_string(&meta_path).unwrap(),
        "changed meanwhile"
    );
}
