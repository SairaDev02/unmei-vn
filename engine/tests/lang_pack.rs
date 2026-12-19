use std::fs;
use std::path::Path;

use unmei_engine::finding::Severity;
use unmei_engine::lang::{self, LangOutcome, LanguageTag};
use unmei_engine::load_pack;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("a parent")).unwrap();
    fs::write(path, text).unwrap();
}

fn base_pack(root: &Path, pack_ron: &str) {
    write(root, "pack.ron", pack_ron);
    write(root, "state.ron", "(mood: \"cold\", met_ace: false,)");
    write(
        root,
        "scenes/main.unmei",
        "Ace: Hello {mood}.\nchoice\n  \"Stay silent\" -> done\n  \"Answer honestly\" -> done\nend\nlabel done\nNarrator: The rain stops.\n",
    );
    write(
        root,
        "npcs/ace.ron",
        "(id: \"ace\", name: \"Ace\", decisions: {})",
    );
}

const JA_LANG: &str = r#"(
    format_version: 1,
    name: "日本語",
    pack_name: "運命",
    tagline: "短い物語",
    speakers: {
        "ace": "エース",
    },
    values: {
        "mood": {
            "cold": "冷たい",
        },
    },
    copy: {
        "play.deciding": "{npc}は返事を考えている…",
    },
)"#;

const JA_SCENE: &str = r#"(
    say: {
        ("Ace", "Hello {mood}."): "こんにちは、{mood}。",
        ("Narrator", "The rain stops."): "雨が止んだ。",
    },
    choices: {
        "Stay silent": "黙っている",
        "Answer honestly": "正直に答える",
    },
)"#;

#[test]
fn language_tags_follow_the_restricted_bcp47_grammar() {
    for valid in [
        "ja",
        "es",
        "en-US",
        "pt-BR",
        "zh-Hans",
        "zh-Hant",
        "zh-Hans-CN",
    ] {
        let tag = LanguageTag::parse(valid).unwrap_or_else(|| panic!("`{valid}` is a valid tag"));
        assert_eq!(tag.as_str(), valid);
    }
    for invalid in [
        "",
        "e",
        "eng",
        "EN",
        "En-US",
        "en-us",
        "en_US",
        "zh-hans",
        "zh-Hans-cn",
        "zh-Hans-CN-x",
        "en-US-extra",
        "zh-Han",
        "zh-Hanss",
        "en-USA",
        "en-12",
    ] {
        assert_eq!(LanguageTag::parse(invalid), None, "`{invalid}` is invalid");
    }
}

#[test]
fn a_pack_without_language_defaults_to_en_us_and_no_lang_folder_is_absent() {
    let dir = tempfile::tempdir().unwrap();
    base_pack(
        dir.path(),
        "(name: \"lang pack\", entry: \"main\", tagline: \"A tagline\")",
    );
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(loaded.pack.manifest.language, "en-US");
    assert_eq!(loaded.lang, LangOutcome::Absent);
    assert_eq!(loaded.lang.findings(), []);
}

#[test]
fn an_invalid_language_tag_in_pack_ron_is_pack_manifest() {
    let dir = tempfile::tempdir().unwrap();
    base_pack(
        dir.path(),
        "(name: \"lang pack\", entry: \"main\", language: \"english\")",
    );
    let errors = load_pack(dir.path()).expect_err("the tag is invalid");
    let rules: Vec<&str> = errors.iter().map(|f| f.rule.as_str()).collect();
    assert!(rules.contains(&"pack.manifest"), "{errors:?}");
    assert!(errors.iter().any(|f| f.file == "pack.ron"));
}

#[test]
fn a_valid_language_folder_loads_with_completeness_and_no_findings() {
    let dir = tempfile::tempdir().unwrap();
    base_pack(
        dir.path(),
        "(name: \"lang pack\", entry: \"main\", tagline: \"A tagline\")",
    );
    write(dir.path(), "lang/ja/lang.ron", JA_LANG);
    write(dir.path(), "lang/ja/scenes/main.ron", JA_SCENE);
    write(
        dir.path(),
        "ui/plugin.ron",
        "(format_version: 1, name: \"Test\")",
    );

    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(loaded.lang.findings(), [], "{:?}", loaded.lang);
    let present = loaded.lang.present().expect("lang/ is present");
    assert_eq!(
        present
            .languages
            .keys()
            .map(LanguageTag::as_str)
            .collect::<Vec<_>>(),
        ["ja"]
    );
    let ja = &present.languages["ja"];
    assert_eq!(ja.name, "日本語");
    assert_eq!(ja.pack_name.as_deref(), Some("運命"));
    assert_eq!(ja.tagline.as_deref(), Some("短い物語"));
    assert_eq!(ja.speakers.get("ace").map(String::as_str), Some("エース"));
    assert_eq!(
        ja.values
            .get("mood")
            .and_then(|values| values.get("cold"))
            .map(String::as_str),
        Some("冷たい")
    );
    assert_eq!(
        ja.copy.get("play.deciding").map(String::as_str),
        Some("{npc}は返事を考えている…")
    );
    assert_eq!(
        ja.say("main", "Ace", "Hello {mood}."),
        Some("こんにちは、{mood}。")
    );
    assert_eq!(ja.choice("main", "Stay silent"), Some("黙っている"));
    assert_eq!(ja.completeness.translated, 7);
    assert_eq!(ja.completeness.total, 7);
    assert_eq!(ja.completeness.percent, 100);
    assert!(ja.completeness.is_complete());
    assert_eq!(
        loaded.plugin.plugin().map(|p| p.manifest.name.as_str()),
        Some("Test")
    );
}

#[test]
fn a_broken_language_is_dropped_alone_while_a_valid_sibling_loads() {
    let dir = tempfile::tempdir().unwrap();
    base_pack(
        dir.path(),
        "(name: \"lang pack\", entry: \"main\", tagline: \"A tagline\")",
    );
    write(dir.path(), "lang/ja/lang.ron", JA_LANG);
    write(dir.path(), "lang/ja/scenes/main.ron", JA_SCENE);
    write(
        dir.path(),
        "lang/de/lang.ron",
        "(format_version: 2, name: \"Deutsch\")",
    );
    write(
        dir.path(),
        "ui/plugin.ron",
        "(format_version: 1, name: \"Test\")",
    );

    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(
        loaded
            .lang
            .findings()
            .iter()
            .map(|f| (f.file.as_str(), f.rule.as_str()))
            .collect::<Vec<_>>(),
        [("lang/de/lang.ron", "lang.version")]
    );
    let present = loaded.lang.present().expect("lang/ is present");
    assert_eq!(
        present
            .languages
            .keys()
            .map(LanguageTag::as_str)
            .collect::<Vec<_>>(),
        ["ja"]
    );
    assert!(loaded.plugin.plugin().is_some());
    assert_eq!(loaded.pack.manifest.language, "en-US");
}

fn errors_of(outcome: &LangOutcome) -> Vec<(&str, &str)> {
    outcome
        .findings()
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .map(|finding| (finding.file.as_str(), finding.rule.as_str()))
        .collect()
}

fn rules_of(outcome: &LangOutcome) -> Vec<&str> {
    outcome
        .findings()
        .iter()
        .map(|finding| finding.rule.as_str())
        .collect()
}

fn simple_pack(root: &Path) {
    write(root, "pack.ron", "(name: \"p\", entry: \"main\")");
    write(root, "state.ron", "(mood: \"cold\",)");
    write(root, "scenes/main.unmei", "Ace: Hello {mood}.\n");
    write(
        root,
        "npcs/ace.ron",
        "(id: \"ace\", name: \"Ace\", decisions: {})",
    );
}

#[test]
fn lang_ron_parse_version_and_stray_files_report_their_rule() {
    let cases = [
        ("(", "lang.parse"),
        ("(format_version: 1, name: \"L\", extra: 1)", "lang.parse"),
        ("(format_version: 1, name: \"   \")", "lang.parse"),
        (
            "(format_version: 1, name: \"L\", pack_name: \"  \")",
            "lang.parse",
        ),
        ("(format_version: 2, name: \"L\", extra: 1)", "lang.version"),
    ];
    for (source, rule) in cases {
        let dir = tempfile::tempdir().unwrap();
        simple_pack(dir.path());
        write(dir.path(), "lang/ja/lang.ron", source);
        let loaded = load_pack(dir.path()).expect("the pack loads");
        assert_eq!(
            rules_of(&loaded.lang),
            [rule],
            "{source}: {:?}",
            loaded.lang
        );
        assert!(loaded.lang.language("ja").is_none());
    }
}

#[test]
fn non_utf8_lang_and_scene_files_are_lang_parse() {
    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    write(
        dir.path(),
        "lang/ja/lang.ron",
        "(format_version: 1, name: \"L\")",
    );
    let scenes = dir.path().join("lang/ja/scenes");
    fs::create_dir_all(&scenes).unwrap();
    fs::write(scenes.join("main.ron"), [0xffu8, 0xfe, 0xfd]).unwrap();
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(
        errors_of(&loaded.lang),
        [("lang/ja/scenes/main.ron", "lang.parse")]
    );

    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    let file = dir.path().join("lang/ja/lang.ron");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, [0xffu8, 0xfe, 0xfd]).unwrap();
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(
        errors_of(&loaded.lang),
        [("lang/ja/lang.ron", "lang.parse")]
    );
}

#[test]
fn missing_lang_ron_stray_files_and_scene_fields_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    write(
        dir.path(),
        "lang/ja/scenes/main.ron",
        "(say: {}, choices: {})",
    );
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(
        errors_of(&loaded.lang),
        [("lang/ja/lang.ron", "lang.file.read")]
    );

    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    write(
        dir.path(),
        "lang/ja/lang.ron",
        "(format_version: 1, name: \"L\")",
    );
    write(dir.path(), "lang/ja/notes.txt", "not a language file");
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(
        errors_of(&loaded.lang),
        [("lang/ja/notes.txt", "lang.parse")]
    );

    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    write(
        dir.path(),
        "lang/ja/lang.ron",
        "(format_version: 1, name: \"L\")",
    );
    write(
        dir.path(),
        "lang/ja/scenes/main.ron",
        "(say: {}, choices: {}, extra: 1)",
    );
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(
        errors_of(&loaded.lang),
        [("lang/ja/scenes/main.ron", "lang.parse")]
    );
}

#[test]
fn speakers_reject_the_narrator_and_colliding_keys() {
    for speakers in [
        "{\"Narrator\": \"N\"}",
        "{\"narrator\": \"N\"}",
        "{\"ace\": \"A\", \"Ace\": \"B\"}",
        "{\"Teacher\": \"T\", \"teacher\": \"t\"}",
    ] {
        let dir = tempfile::tempdir().unwrap();
        simple_pack(dir.path());
        write(
            dir.path(),
            "lang/ja/lang.ron",
            &format!("(format_version: 1, name: \"L\", speakers: {speakers})"),
        );
        let loaded = load_pack(dir.path()).expect("the pack loads");
        assert_eq!(
            errors_of(&loaded.lang),
            [("lang/ja/lang.ron", "lang.parse")],
            "{speakers}"
        );
    }
}

#[test]
fn copy_overrides_check_keys_caps_and_placeholders() {
    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    write(
        dir.path(),
        "lang/ja/lang.ron",
        r#"(format_version: 1, name: "L", copy: {
            "no.such.key": "x",
            "title.continue.autosave": "{scene}",
            "play.deciding": "{npc",
            "settings.heading": "muted {extra}",
        })"#,
    );
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(
        errors_of(&loaded.lang),
        [
            ("lang/ja/lang.ron", "lang.copy.unknown"),
            ("lang/ja/lang.ron", "lang.placeholder"),
            ("lang/ja/lang.ron", "lang.placeholder"),
            ("lang/ja/lang.ron", "lang.placeholder"),
        ],
        "{:?}",
        loaded.lang
    );

    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    write(
        dir.path(),
        "lang/ja/lang.ron",
        r#"(format_version: 1, name: "L", copy: {
            "title.continue.autosave": "{saved_at} {scene}",
        })"#,
    );
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(errors_of(&loaded.lang), []);
    assert!(loaded.lang.language("ja").is_some());
}

#[test]
fn translated_say_lines_preserve_the_source_placeholders() {
    for (translated, expected_errors) in [
        ("こんにちは。", 1),
        ("こんにちは {mood} {extra}。", 1),
        ("こんにちは {mood。", 1),
        ("{mood}こんにちは。", 0),
    ] {
        let dir = tempfile::tempdir().unwrap();
        simple_pack(dir.path());
        write(
            dir.path(),
            "lang/ja/lang.ron",
            "(format_version: 1, name: \"L\")",
        );
        write(
            dir.path(),
            "lang/ja/scenes/main.ron",
            &format!("(say: {{(\"Ace\", \"Hello {{mood}}.\"): \"{translated}\"}})"),
        );
        let loaded = load_pack(dir.path()).expect("the pack loads");
        assert_eq!(
            errors_of(&loaded.lang),
            if expected_errors == 0 {
                vec![]
            } else {
                vec![("lang/ja/scenes/main.ron", "lang.placeholder")]
            },
            "{translated}"
        );
    }
}

#[test]
fn partial_language_reports_floor_rounded_percentage_and_cap_at_99() {
    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    write(
        dir.path(),
        "lang/ja/lang.ron",
        "(format_version: 1, name: \"日本語\", pack_name: \"運命\")",
    );
    write(
        dir.path(),
        "lang/ja/scenes/main.ron",
        r#"(say: {("Ace", "Hello {mood}."): "こんにちは {mood}。"})"#,
    );
    let loaded = load_pack(dir.path()).expect("the pack loads");
    let findings = loaded.lang.findings();
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].rule, "lang.partial");
    assert_eq!(findings[0].severity, Severity::Warning);
    assert_eq!(findings[0].file, "lang/ja/lang.ron");
    assert!(
        findings[0].message.contains("2/3"),
        "{}",
        findings[0].message
    );
    assert!(
        findings[0].message.contains("66%"),
        "{}",
        findings[0].message
    );
    let ja = loaded.lang.language("ja").expect("ja loads");
    assert_eq!(ja.completeness.translated, 2);
    assert_eq!(ja.completeness.total, 3);
    assert_eq!(ja.completeness.percent, 66);
    assert!(ja.completeness.is_partial());

    assert_eq!(lang::percentage(0, 0), 100);
    assert_eq!(lang::percentage(5, 5), 100);
    assert_eq!(lang::percentage(1, 3), 33);
    assert_eq!(lang::percentage(2, 3), 66);
    assert_eq!(lang::percentage(199, 200), 99);
    assert_eq!(lang::percentage(999, 1000), 99);
}

#[test]
fn one_partial_summary_warns_per_partial_language() {
    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    for tag in ["ja", "es"] {
        write(
            dir.path(),
            &format!("lang/{tag}/lang.ron"),
            "(format_version: 1, name: \"Lang\")",
        );
    }
    let loaded = load_pack(dir.path()).expect("the pack loads");
    let partials: Vec<&str> = loaded
        .lang
        .findings()
        .iter()
        .filter(|finding| finding.rule == "lang.partial")
        .map(|finding| finding.file.as_str())
        .collect();
    assert_eq!(partials, ["lang/es/lang.ron", "lang/ja/lang.ron"]);
}

#[test]
fn stale_entries_warn_once_each_without_failing_a_complete_language() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "pack.ron", "(name: \"p\", entry: \"main\")");
    write(dir.path(), "state.ron", "(mood: \"cold\", met_ace: false)");
    write(
        dir.path(),
        "scenes/main.unmei",
        "Ace: Hello {mood}.\nchoice\n  \"Stay silent\" -> done\nend\nlabel done\nNarrator: Bye.\n",
    );
    write(
        dir.path(),
        "npcs/ace.ron",
        "(id: \"ace\", name: \"Ace\", decisions: {})",
    );
    write(
        dir.path(),
        "lang/ja/lang.ron",
        r#"(
            format_version: 1,
            name: "日本語",
            pack_name: "運命",
            tagline: "余分",
            speakers: {"ace": "エース", "Mira": "ミラ"},
            values: {
                "mood": {"cold": "冷たい"},
                "met_ace": {"true": "はい"},
                "ghost": {"a": "b"},
            },
        )"#,
    );
    write(
        dir.path(),
        "lang/ja/scenes/main.ron",
        r#"(
            say: {
                ("Ace", "Hello {mood}."): "こんにちは {mood}。",
                ("Narrator", "Bye."): "またね。",
                ("Ace", "Missing."): "ない。",
            },
            choices: {
                "Stay silent": "黙っている",
                "Gone": "なし",
            },
        )"#,
    );
    write(
        dir.path(),
        "lang/ja/scenes/ghost.ron",
        "(say: {(\"Ace\", \"Boo.\"): \"おばけ\"})",
    );
    let loaded = load_pack(dir.path()).expect("the pack loads");
    let findings = loaded.lang.findings();
    assert_eq!(findings.len(), 7, "{findings:?}");
    assert!(findings
        .iter()
        .all(|finding| finding.rule == "lang.stale" && finding.severity == Severity::Warning));
    let files: Vec<&str> = findings
        .iter()
        .map(|finding| finding.file.as_str())
        .collect();
    assert_eq!(
        files
            .iter()
            .filter(|file| **file == "lang/ja/lang.ron")
            .count(),
        4
    );
    assert_eq!(
        files
            .iter()
            .filter(|file| **file == "lang/ja/scenes/ghost.ron")
            .count(),
        1
    );
    assert_eq!(
        files
            .iter()
            .filter(|file| **file == "lang/ja/scenes/main.ron")
            .count(),
        2
    );
    let ja = loaded.lang.language("ja").expect("ja loads");
    assert_eq!(ja.completeness.translated, ja.completeness.total);
    assert_eq!(ja.completeness.percent, 100);
}

#[test]
fn invalid_tags_duplicate_source_and_stray_entries_drop_only_their_language() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "pack.ron",
        "(name: \"p\", entry: \"main\", language: \"fr\")",
    );
    write(dir.path(), "state.ron", "(met_ace: false)");
    write(dir.path(), "scenes/main.unmei", "Narrator: Hi.\n");
    write(
        dir.path(),
        "npcs/ace.ron",
        "(id: \"ace\", name: \"Ace\", decisions: {})",
    );
    write(
        dir.path(),
        "lang/es/lang.ron",
        "(format_version: 1, name: \"Español\", pack_name: \"P\")",
    );
    write(
        dir.path(),
        "lang/EN_us/lang.ron",
        "(format_version: 1, name: \"Bad tag\")",
    );
    write(
        dir.path(),
        "lang/fr/lang.ron",
        "(format_version: 1, name: \"Français\")",
    );
    write(dir.path(), "lang/notes.txt", "stray");
    write(
        dir.path(),
        "ui/plugin.ron",
        "(format_version: 1, name: \"UI\")",
    );
    let loaded = load_pack(dir.path()).expect("the pack loads");
    let errors = errors_of(&loaded.lang);
    assert_eq!(
        errors,
        [
            ("lang/EN_us/", "lang.tag.invalid"),
            ("lang/fr/", "lang.tag.duplicate-source"),
            ("lang/notes.txt", "lang.file.read"),
        ],
        "{errors:?}"
    );
    assert_eq!(
        loaded
            .lang
            .languages()
            .unwrap()
            .keys()
            .map(LanguageTag::as_str)
            .collect::<Vec<_>>(),
        ["es"]
    );
    assert_eq!(loaded.pack.manifest.language, "fr");
    assert!(loaded.plugin.plugin().is_some());
}
