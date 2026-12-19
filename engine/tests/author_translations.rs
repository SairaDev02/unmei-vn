//! Translation guidance, glossaries and per-language lint rules in
//! `author/profile.ron` (language-pack spec §11, §14 rule 13;
//! authoring-profile spec §1): the profile loads each `translations.<tag>`
//! entry, rejects the invalid shapes and caps, and lints only the translated
//! lines of valid `lang/<tag>/scenes/*.ron` files with the entry's rules.

use std::collections::HashMap;
use std::path::PathBuf;

use unmei_engine::author::{self, AuthorProfile, Linter, MemorySource};
use unmei_engine::finding::{rules, Severity};
use unmei_engine::lang::{self, LangOutcome};
use unmei_engine::{Line, Manifest, Npc, Pack, Scene};

mod support;

use support::reported;

fn loaded(ron: &str) -> AuthorProfile {
    let source = MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron)]);
    let outcome = author::load_from(&source, None);
    assert_eq!(outcome.findings(), [], "{outcome:?}");
    outcome.profile().expect("the profile loads").clone()
}

#[test]
fn the_profile_loads_translation_guidance_glossary_and_rules() {
    let profile = r#"(
        format_version: 1,
        translations: {
            "ja": (
                file: "translations/ja.md",
                glossary: {
                    "okay": "オーケー",
                },
                rules: [
                    (kind: "banned", words: ["オーケー"], whole_words: false),
                ],
            ),
            "es": (
                text: "Use neutral Spanish.",
                glossary: {
                    "okay": "vale",
                },
                rules: [
                    (kind: "max_length", max: 80),
                ],
            ),
        },
    )"#;
    let source = MemorySource::from_text(
        &author::FOLDER,
        &[
            ("profile.ron", profile),
            ("translations/ja.md", "Use polite Japanese.\n"),
        ],
    );
    let outcome = author::load_from(&source, None);
    assert_eq!(outcome.findings(), [], "{outcome:?}");
    let profile = outcome.profile().expect("the profile loads");

    let tags: Vec<&str> = profile.translations.keys().map(String::as_str).collect();
    assert_eq!(tags, ["es", "ja"]);

    let ja = &profile.translations["ja"];
    let ja_guidance = ja.guidance.as_ref().expect("ja has file guidance");
    assert_eq!(
        ja_guidance.file.as_deref(),
        Some("author/translations/ja.md")
    );
    assert_eq!(ja_guidance.text, "Use polite Japanese.\n");
    assert_eq!(
        ja.glossary.get("okay").map(String::as_str),
        Some("オーケー")
    );
    assert_eq!(ja.rules.len(), 1);
    assert_eq!(ja.rules[0].kind, "banned");
    assert_eq!(
        ja.rules[0].whole_words,
        Some(false),
        "the rule keeps its authored fields"
    );

    let es = &profile.translations["es"];
    let es_guidance = es.guidance.as_ref().expect("es has inline guidance");
    assert_eq!(es_guidance.file, None);
    assert_eq!(es_guidance.text, "Use neutral Spanish.");
    assert_eq!(es.glossary.get("okay").map(String::as_str), Some("vale"));
    assert_eq!(es.rules.len(), 1);
    assert_eq!(es.rules[0].max, Some(80));
}

#[test]
fn a_profile_without_translations_loads_with_an_empty_map() {
    let profile = loaded("(format_version: 1)");
    assert!(profile.translations.is_empty());
}

#[test]
fn an_invalid_translation_tag_is_a_parse_failure() {
    for tag in ["EN", "en_us", "zh-hans", "english"] {
        let ron =
            format!("(format_version: 1, translations: {{\"{tag}\": (text: \"Guidance.\")}})");
        let source = MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron.as_str())]);
        let outcome = author::load_from(&source, None);
        assert_eq!(
            reported(outcome.findings()),
            [(
                "author/profile.ron",
                format!("translations.{tag}"),
                rules::AUTHOR_PARSE
            )],
            "{tag}"
        );
        assert!(outcome.profile().is_none(), "{tag}: the profile fails");
    }
}

#[test]
fn a_translation_with_both_file_and_text_is_a_parse_failure() {
    let ron = r#"(
        format_version: 1,
        translations: {
            "ja": (file: "translations/ja.md", text: "Inline."),
        },
    )"#;
    let source = MemorySource::from_text(
        &author::FOLDER,
        &[
            ("profile.ron", ron),
            ("translations/ja.md", "Use polite Japanese.\n"),
        ],
    );
    let outcome = author::load_from(&source, None);
    assert_eq!(
        reported(outcome.findings()),
        [(
            "author/profile.ron",
            "translations.ja".to_string(),
            rules::AUTHOR_PARSE
        )]
    );
    assert!(outcome.profile().is_none());
}

#[test]
fn a_translation_with_neither_file_nor_text_still_loads() {
    let profile =
        loaded("(format_version: 1, translations: {\"ja\": (glossary: {\"okay\": \"オーケー\"})})");
    let ja = &profile.translations["ja"];
    assert!(ja.guidance.is_none());
    assert_eq!(
        ja.glossary.get("okay").map(String::as_str),
        Some("オーケー")
    );
}

#[test]
fn a_translation_file_that_leaves_the_folder_escapes_before_any_read() {
    for path in ["../ja.md", "/etc/ja.md", "notes/../../ja.md"] {
        let ron = format!("(format_version: 1, translations: {{\"ja\": (file: \"{path}\")}})");
        let source = MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron.as_str())]);
        let outcome = author::load_from(&source, None);
        assert_eq!(
            reported(outcome.findings()),
            [(
                "author/profile.ron",
                "translations.ja.file".to_string(),
                rules::AUTHOR_PATH_ESCAPE
            )],
            "`{path}` escapes"
        );
        assert!(outcome.profile().is_none());
    }
}

#[test]
fn a_translation_file_that_cannot_be_read_or_parsed_reports_its_rule() {
    let ron = "(format_version: 1, translations: {\"ja\": (file: \"translations/ja.md\")})";
    let missing = MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron)]);
    assert_eq!(
        reported(author::load_from(&missing, None).findings()),
        [(
            "author/translations/ja.md",
            String::new(),
            rules::AUTHOR_FILE_READ
        )]
    );

    let bytes = MemorySource::new(
        &author::FOLDER,
        vec![
            ("profile.ron".to_string(), ron.as_bytes().to_vec()),
            ("translations/ja.md".to_string(), vec![0xff, 0xfe]),
        ],
    );
    assert_eq!(
        reported(author::load_from(&bytes, None).findings()),
        [(
            "author/translations/ja.md",
            String::new(),
            rules::AUTHOR_PARSE
        )]
    );
}

#[test]
fn a_speakers_rule_inside_translations_is_invalid() {
    let ron = r#"(
        format_version: 1,
        translations: {
            "ja": (
                text: "Guidance.",
                rules: [
                    (kind: "speakers", allowed: ["ace"]),
                ],
            ),
        },
    )"#;
    let source = MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron)]);
    let outcome = author::load_from(&source, None);
    assert_eq!(
        reported(outcome.findings()),
        [(
            "author/profile.ron",
            "translations.ja.rules[0].kind".to_string(),
            rules::AUTHOR_RULE_INVALID
        )]
    );
    assert!(outcome.profile().is_none());
}

fn tag(index: usize) -> String {
    let first = b'a' + (index / 26) as u8;
    let second = b'a' + (index % 26) as u8;
    format!("{}{}", first as char, second as char)
}

fn translations_of(count: usize) -> String {
    let entries: Vec<String> = (0..count)
        .map(|index| format!("\"{}\": (text: \"Guidance.\")", tag(index)))
        .collect();
    format!(
        "(format_version: 1, translations: {{{}}})",
        entries.join(", ")
    )
}

fn glossary_of(count: usize) -> String {
    let entries: Vec<String> = (0..count)
        .map(|index| format!("\"term{index}\": \"term{index}\""))
        .collect();
    format!(
        "(format_version: 1, translations: {{\"ja\": (text: \"Guidance.\", glossary: {{{}}})}})",
        entries.join(", ")
    )
}

fn translation_rules_of(count: usize) -> String {
    let entries: Vec<&str> =
        std::iter::repeat_n("(kind: \"max_length\", max: 160)", count).collect();
    format!(
        "(format_version: 1, translations: {{\"ja\": (text: \"Guidance.\", rules: [{}])}})",
        entries.join(", ")
    )
}

fn translation_words(count: usize) -> String {
    let entries: Vec<String> = (0..count).map(|index| format!("\"w{index}\"")).collect();
    format!(
        "(format_version: 1, translations: {{\"ja\": (text: \"Guidance.\", rules: [(kind: \"banned\", words: [{}])])}})",
        entries.join(", ")
    )
}

#[test]
fn the_translation_caps_are_the_ones_the_profile_obeys() {
    let at_cap = MemorySource::from_text(
        &author::FOLDER,
        &[(
            "profile.ron",
            translations_of(author::MAX_TRANSLATIONS).as_str(),
        )],
    );
    assert_eq!(
        author::load_from(&at_cap, None).findings(),
        [],
        "64 translations is the cap"
    );
    let over = MemorySource::from_text(
        &author::FOLDER,
        &[(
            "profile.ron",
            translations_of(author::MAX_TRANSLATIONS + 1).as_str(),
        )],
    );
    let outcome = author::load_from(&over, None);
    assert_eq!(
        reported(outcome.findings()),
        [(
            "author/profile.ron",
            "translations".to_string(),
            rules::AUTHOR_CAP
        )]
    );
    let message = &outcome.findings()[0].message;
    assert!(
        message.contains("65") && message.contains("64"),
        "{message}"
    );

    let at_cap = MemorySource::from_text(
        &author::FOLDER,
        &[(
            "profile.ron",
            glossary_of(author::MAX_GLOSSARY_ENTRIES).as_str(),
        )],
    );
    assert_eq!(
        author::load_from(&at_cap, None).findings(),
        [],
        "512 glossary entries is the cap"
    );
    let over = MemorySource::from_text(
        &author::FOLDER,
        &[(
            "profile.ron",
            glossary_of(author::MAX_GLOSSARY_ENTRIES + 1).as_str(),
        )],
    );
    let outcome = author::load_from(&over, None);
    assert_eq!(
        reported(outcome.findings()),
        [(
            "author/profile.ron",
            "translations.ja.glossary".to_string(),
            rules::AUTHOR_CAP
        )]
    );
    let message = &outcome.findings()[0].message;
    assert!(
        message.contains("513") && message.contains("512"),
        "{message}"
    );

    let at_cap = MemorySource::from_text(
        &author::FOLDER,
        &[(
            "profile.ron",
            translation_rules_of(author::MAX_TRANSLATION_RULES).as_str(),
        )],
    );
    assert_eq!(
        author::load_from(&at_cap, None).findings(),
        [],
        "128 translation rules is the cap"
    );
    let over = MemorySource::from_text(
        &author::FOLDER,
        &[(
            "profile.ron",
            translation_rules_of(author::MAX_TRANSLATION_RULES + 1).as_str(),
        )],
    );
    let outcome = author::load_from(&over, None);
    assert_eq!(
        reported(outcome.findings()),
        [(
            "author/profile.ron",
            "translations.ja.rules".to_string(),
            rules::AUTHOR_CAP
        )]
    );
    let message = &outcome.findings()[0].message;
    assert!(
        message.contains("129") && message.contains("128"),
        "{message}"
    );

    let at_cap = MemorySource::from_text(
        &author::FOLDER,
        &[(
            "profile.ron",
            translation_words(author::MAX_LIST_ENTRIES).as_str(),
        )],
    );
    assert_eq!(
        author::load_from(&at_cap, None).findings(),
        [],
        "512 words in one translation rule is the cap"
    );
    let over = MemorySource::from_text(
        &author::FOLDER,
        &[(
            "profile.ron",
            translation_words(author::MAX_LIST_ENTRIES + 1).as_str(),
        )],
    );
    let outcome = author::load_from(&over, None);
    assert_eq!(
        reported(outcome.findings()),
        [(
            "author/profile.ron",
            "translations.ja.rules[0].words".to_string(),
            rules::AUTHOR_CAP
        )]
    );
    let message = &outcome.findings()[0].message;
    assert!(
        message.contains("513") && message.contains("512"),
        "{message}"
    );
}

#[test]
fn a_translation_rule_with_an_invalid_field_reports_its_translation_path() {
    let ron = r#"(
        format_version: 1,
        translations: {
            "ja": (
                text: "Guidance.",
                rules: [
                    (kind: "max_length", max: 0),
                ],
            ),
        },
    )"#;
    let source = MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron)]);
    let outcome = author::load_from(&source, None);
    assert_eq!(
        reported(outcome.findings()),
        [(
            "author/profile.ron",
            "translations.ja.rules[0].max".to_string(),
            rules::AUTHOR_RULE_INVALID
        )]
    );
    assert!(outcome.profile().is_none());
}

/// One say-line.
fn say(speaker: &str, text: &str) -> Line {
    Line::Say {
        speaker: speaker.to_string(),
        text: text.to_string(),
    }
}

/// A pack holding the `scenes` given as `(id, lines)`, with the NPCs `npcs`
/// gives as `(id, name)`.
fn pack_of(npcs: &[(&str, &str)], scenes: &[(&str, &[Line])]) -> Pack {
    Pack {
        manifest: Manifest {
            name: "translations".to_string(),
            entry: "main".to_string(),
            language: "en-US".to_string(),
            tagline: None,
            title_backdrop: None,
            scenes: Vec::new(),
        },
        state: HashMap::new(),
        scenes: scenes
            .iter()
            .map(|(id, lines)| {
                let scene = Scene {
                    id: (*id).to_string(),
                    line_numbers: (1..=lines.len()).collect(),
                    labels: HashMap::new(),
                    lines: lines.to_vec(),
                };
                ((*id).to_string(), scene)
            })
            .collect(),
        npcs: npcs
            .iter()
            .map(|(id, name)| {
                let npc = Npc {
                    id: (*id).to_string(),
                    name: (*name).to_string(),
                    model: None,
                    decisions: HashMap::new(),
                };
                ((*id).to_string(), npc)
            })
            .collect(),
        root: PathBuf::new(),
    }
}

/// One valid language folder holding `say_entries` in `scene_id`.
fn lang_with_say(tag: &str, scene_id: &str, say_entries: &[((&str, &str), &str)]) -> LangOutcome {
    let lang_ron = format!("(format_version: 1, name: \"Language {tag}\")");
    let entries: Vec<String> = say_entries
        .iter()
        .map(|((speaker, source), translated)| format!("({speaker:?}, {source:?}): {translated:?}"))
        .collect();
    let scene_ron = format!("(say: {{{}}})", entries.join(", "));
    let lang_path = format!("{tag}/lang.ron");
    let scene_path = format!("{tag}/scenes/{scene_id}.ron");
    let source = MemorySource::from_text(
        &lang::FOLDER,
        &[(&lang_path, &lang_ron), (&scene_path, &scene_ron)],
    );
    let outcome = lang::load_from(&source, None);
    assert_eq!(outcome.findings(), [], "{outcome:?}");
    outcome
}

#[test]
fn an_unmatched_voice_warning_does_not_fail_a_profile_with_translations_and_rules() {
    let ron = r#"(
        format_version: 1,
        voices: {
            "ace": (text: "Dry."),
            "Mira": (text: "Warm."),
        },
        rules: [
            (kind: "banned", words: ["forbidden"]),
        ],
        translations: {
            "ja": (text: "Use polite Japanese."),
        },
    )"#;
    let source = MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron)]);
    let pack = pack_of(
        &[("ace", "Ace Tanaka")],
        &[("main", &[say("Ace Tanaka", "A forbidden word.")])],
    );

    let outcome = author::load_from(&source, Some(&pack));
    assert_eq!(outcome.findings(), [], "{outcome:?}");
    let profile = outcome
        .profile()
        .expect("an unmatched voice warning leaves the profile loaded");
    assert!(profile.translations.contains_key("ja"));

    let findings = author::findings(profile, &pack);
    assert_eq!(
        reported(&findings),
        [
            (
                "author/profile.ron",
                "voices.Mira".to_string(),
                rules::AUTHOR_VOICE_UNMATCHED
            ),
            (
                "scenes/main.unmei",
                "line 1".to_string(),
                rules::AUTHOR_LINT_BANNED
            ),
        ],
        "{findings:?}"
    );
    assert!(findings
        .iter()
        .all(|finding| finding.severity == Severity::Warning));
}

#[test]
fn a_voice_error_and_a_translation_error_report_together() {
    let ron = r#"(
        format_version: 1,
        voices: {
            "ace": (file: "a.md", text: "Dry."),
        },
        translations: {
            "ja": (file: "missing.md"),
        },
    )"#;
    let source = MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron)]);

    let outcome = author::load_from(&source, None);
    assert!(outcome.profile().is_none());
    assert_eq!(
        reported(outcome.findings()),
        [
            ("author/missing.md", String::new(), rules::AUTHOR_FILE_READ),
            (
                "author/profile.ron",
                "voices.ace".to_string(),
                rules::AUTHOR_PARSE
            ),
        ],
        "{outcome:?}"
    );
}

#[test]
fn translation_rules_lint_only_translated_lines_and_respect_in_check() {
    let profile = loaded(
        r#"(
            format_version: 1,
            rules: [
                (kind: "banned", words: ["forbidden"]),
            ],
            translations: {
                "ja": (
                    text: "Use polite Japanese.",
                    rules: [
                        (kind: "banned", words: ["verboten"]),
                        (kind: "banned", words: ["draftonly"], in_check: false),
                        (kind: "banned", words: ["elsewhere"], scenes: ["other"]),
                    ],
                ),
            },
        )"#,
    );
    let pack = pack_of(
        &[("ace", "Ace Tanaka")],
        &[(
            "main",
            &[say("Ace Tanaka", "forbidden verboten draftonly elsewhere")],
        )],
    );
    assert_eq!(
        reported(&author::findings(&profile, &pack)),
        [(
            "scenes/main.unmei",
            "line 1".to_string(),
            rules::AUTHOR_LINT_BANNED
        )]
    );

    let languages = lang_with_say(
        "ja",
        "main",
        &[(
            ("Ace Tanaka", "forbidden verboten draftonly elsewhere"),
            "forbidden verboten draftonly elsewhere",
        )],
    );
    let findings = author::translation_findings(&profile, &pack, &languages);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(
        reported(&findings),
        [(
            "lang/ja/scenes/main.ron",
            "say[\"Ace Tanaka\", \"forbidden verboten draftonly elsewhere\"]".to_string(),
            rules::AUTHOR_LINT_BANNED
        )]
    );
    assert_eq!(findings[0].severity, Severity::Warning);
    assert!(findings[0].message.contains("verboten"), "{findings:?}");
}

#[test]
fn the_translation_linter_judges_all_rules_for_translation_drafting() {
    let profile = loaded(
        r#"(
            format_version: 1,
            translations: {
                "ja": (
                    text: "Guidance.",
                    rules: [
                        (kind: "banned", words: ["verboten"]),
                        (kind: "max_length", max: 20, in_check: false),
                    ],
                ),
            },
        )"#,
    );
    let pack = pack_of(
        &[("ace", "Ace Tanaka")],
        &[("main", &[say("Narrator", "Short.")])],
    );
    let linter = Linter::translation(&profile, "ja", &pack).expect("ja has a translation");
    let text = "verboten and far too long for the limit";
    let breaks = linter.judge("main", "Narrator", text);
    assert_eq!(breaks.len(), 2, "{breaks:?}");
    assert!(breaks.iter().any(|b| b.rule == rules::AUTHOR_LINT_BANNED));
    assert!(breaks.iter().any(|b| b.rule == rules::AUTHOR_LINT_LENGTH));
    assert_eq!(linter.judge_in_check("main", "Narrator", text).len(), 1);
    assert!(!linter.scene_rules("main").is_empty());
    assert!(Linter::translation(&profile, "es", &pack).is_none());
    assert!(Linter::new(&profile, &pack)
        .judge_in_check("main", "Narrator", text)
        .is_empty());
}
