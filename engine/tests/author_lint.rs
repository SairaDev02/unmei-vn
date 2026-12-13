//! The four fixed lint kinds, validated and evaluated (authoring-profile spec
//! §3, §6, §11 rules 7, 8 and 10): a rule reports a hand-written break at the
//! scene file and its line, honours its `speakers` and `scenes` filters and its
//! `in_check` scope, and its own fields are judged before any line is. The draft
//! seam is [`Linter`], which #293 calls on the lines it drafted.

use std::collections::HashMap;
use std::path::PathBuf;

use unmei_engine::author::{self, AuthorProfile, Linter, MemorySource};
use unmei_engine::finding::{rules, Finding, Severity};
use unmei_engine::{Line, Manifest, Npc, Pack, Scene};

/// One say-line.
fn say(speaker: &str, text: &str) -> Line {
    Line::Say {
        speaker: speaker.to_string(),
        text: text.to_string(),
    }
}

/// A pack holding the `scenes` given as `(id, lines)`, whose numbers run 1 up as
/// a scene file's do, with the NPCs `npcs` gives as `(id, name)`.
fn pack_of(npcs: &[(&str, &str)], scenes: &[(&str, &[Line])]) -> Pack {
    Pack {
        manifest: Manifest {
            name: "lint".to_string(),
            entry: "main".to_string(),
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

/// A pack whose one scene, `main`, holds `lines`.
fn pack(npcs: &[(&str, &str)], lines: &[Line]) -> Pack {
    pack_of(npcs, &[("main", lines)])
}

/// The profile `ron` writes, which every file rule accepts.
fn loaded(ron: &str) -> AuthorProfile {
    let source = MemorySource::from_text(&[("profile.ron", ron)]);
    let outcome = author::load_from(&source);
    assert_eq!(outcome.findings(), [], "{outcome:?}");
    outcome.profile().expect("the profile loads").clone()
}

/// A profile holding `rules`, and nothing else.
fn profile(rules: &str) -> AuthorProfile {
    loaded(&format!("(format_version: 1, rules: [{rules}])"))
}

fn reported(findings: &[Finding]) -> Vec<(&str, String, &str)> {
    findings
        .iter()
        .map(|finding| {
            (
                finding.file.as_str(),
                finding.path.to_string(),
                finding.rule.as_str(),
            )
        })
        .collect()
}

/// A breaking say-line is each kind's `author.lint.*` warning, at the scene file
/// and the line the say-line sits on (spec §6, §11 rule 7).
#[test]
fn each_fixed_kind_reports_its_break_on_the_lines_own_line() {
    let profile = profile(
        "(kind: \"max_length\", max: 20), \
         (kind: \"banned\", words: [\"okay\"]), \
         (kind: \"speakers\", allowed: [\"ace\"]), \
         (kind: \"punctuation\", ellipsis: \"character\")",
    );
    let pack = pack(
        &[("ace", "Ace Tanaka")],
        &[
            say("Narrator", "The gate is long closed and the yard is empty."),
            say("Teacher", "Do not say okay."),
            say("Ace Tanaka", "Fine..."),
        ],
    );

    let findings = author::findings(&profile, &pack);
    assert_eq!(
        reported(&findings),
        [
            (
                "scenes/main.unmei",
                "line 1".to_string(),
                rules::AUTHOR_LINT_LENGTH
            ),
            (
                "scenes/main.unmei",
                "line 2".to_string(),
                rules::AUTHOR_LINT_BANNED
            ),
            (
                "scenes/main.unmei",
                "line 2".to_string(),
                rules::AUTHOR_LINT_SPEAKER
            ),
            (
                "scenes/main.unmei",
                "line 3".to_string(),
                rules::AUTHOR_LINT_PUNCTUATION
            ),
        ]
    );
    assert!(
        findings
            .iter()
            .all(|finding| finding.severity == Severity::Warning),
        "a break is a warning and never fails the pack"
    );
}

/// The scene file names the scene, not the pack, and a line's number is the one
/// it sits on in that file.
#[test]
fn a_break_names_the_scene_file_and_the_source_line() {
    let profile = profile("(kind: \"max_length\", max: 5)");
    let pack = pack(
        &[],
        &[
            Line::Bg("school".to_string()),
            say("Narrator", "Short"),
            Line::Bg("hall".to_string()),
            say("Narrator", "Far too long"),
        ],
    );

    assert_eq!(
        reported(&author::findings(&profile, &pack)),
        [(
            "scenes/main.unmei",
            "line 4".to_string(),
            rules::AUTHOR_LINT_LENGTH
        )]
    );
}

/// A `speakers` filter limits a rule to the lines whose speaker one of its keys
/// matches, by the family's speaker match, which knows an NPC's name (spec §3).
#[test]
fn a_rule_judges_only_the_speakers_its_filter_lists() {
    let profile = profile("(kind: \"max_length\", max: 5, speakers: [\"Teacher\"])");
    let pack = pack(
        &[("ace", "Ace Tanaka")],
        &[
            say("Ace Tanaka", "Far too long"),
            say("Teacher", "Far too long"),
        ],
    );

    assert_eq!(
        reported(&author::findings(&profile, &pack)),
        [(
            "scenes/main.unmei",
            "line 2".to_string(),
            rules::AUTHOR_LINT_LENGTH
        )]
    );
}

/// A `scenes` filter limits a rule to the listed scene ids (spec §3).
#[test]
fn a_rule_judges_only_the_scenes_its_filter_lists() {
    let profile = profile("(kind: \"max_length\", max: 5, scenes: [\"extra\"])");
    let pack = pack_of(
        &[],
        &[
            ("main", &[say("Narrator", "Far too long")]),
            ("extra", &[say("Narrator", "Far too long")]),
        ],
    );

    assert_eq!(
        reported(&author::findings(&profile, &pack)),
        [(
            "scenes/extra.unmei",
            "line 1".to_string(),
            rules::AUTHOR_LINT_LENGTH
        )]
    );
}

/// A rule set `in_check: false` lints no hand-written line, and its own fields
/// are still judged (spec §3, §11 rule 7).
#[test]
fn a_rule_out_of_check_lints_nothing_and_is_still_validated() {
    let pack = pack(&[], &[say("Narrator", "Far too long")]);
    let shapes_drafts = profile("(kind: \"max_length\", max: 5, in_check: false)");
    assert_eq!(author::findings(&shapes_drafts, &pack), []);

    let broken = profile("(kind: \"max_length\", max: 0, in_check: false)");
    let findings = author::findings(&broken, &pack);
    assert_eq!(
        reported(&findings),
        [(
            "author/profile.ron",
            "rules[0].max".to_string(),
            rules::AUTHOR_RULE_INVALID
        )]
    );
    assert_eq!(findings[0].severity, Severity::Error);
}

/// `max_length` counts Unicode scalar values, so a combining mark counts as one
/// and its base's grapheme counts as two (spec §3, §11 rule 8).
#[test]
fn max_length_counts_unicode_scalar_values() {
    let pack = pack(&[], &[say("Narrator", "cafe\u{301}")]);

    let over = profile("(kind: \"max_length\", max: 4)");
    assert_eq!(
        reported(&author::findings(&over, &pack)),
        [(
            "scenes/main.unmei",
            "line 1".to_string(),
            rules::AUTHOR_LINT_LENGTH
        )],
        "five scalar values break a max of four"
    );
    let at = profile("(kind: \"max_length\", max: 5)");
    assert_eq!(author::findings(&at, &pack), []);
}

/// `banned` matches at Unicode word boundaries and ignores case unless the rule
/// sets `case_sensitive`, and a multi-word entry is one phrase (spec §3, §11
/// rule 8).
#[test]
fn banned_matches_at_word_boundaries_and_ignores_case_unless_told_otherwise() {
    let lines = pack(
        &[],
        &[
            say("Narrator", "Okay, then."),
            say("Narrator", "okayish"),
            say("Narrator", "OKAY"),
            say("Narrator", "okay."),
        ],
    );

    let lax = profile("(kind: \"banned\", words: [\"okay\"])");
    assert_eq!(
        reported(&author::findings(&lax, &lines)),
        [
            (
                "scenes/main.unmei",
                "line 1".to_string(),
                rules::AUTHOR_LINT_BANNED
            ),
            (
                "scenes/main.unmei",
                "line 3".to_string(),
                rules::AUTHOR_LINT_BANNED
            ),
            (
                "scenes/main.unmei",
                "line 4".to_string(),
                rules::AUTHOR_LINT_BANNED
            ),
        ],
        "`okay` matches `Okay,`, `OKAY` and `okay.`, never `okayish`"
    );

    let exact = profile("(kind: \"banned\", words: [\"okay\"], case_sensitive: true)");
    assert_eq!(
        reported(&author::findings(&exact, &lines)),
        [(
            "scenes/main.unmei",
            "line 4".to_string(),
            rules::AUTHOR_LINT_BANNED
        )]
    );

    let phrase = pack(&[], &[say("Narrator", "I will come as well.")]);
    let words = profile("(kind: \"banned\", words: [\"as well\"])");
    assert_eq!(
        reported(&author::findings(&words, &phrase)),
        [(
            "scenes/main.unmei",
            "line 1".to_string(),
            rules::AUTHOR_LINT_BANNED
        )],
        "a multi-word entry is one phrase"
    );
}

/// A run of Japanese characters is one word to Unicode's word boundaries, so a
/// pack that writes them sets `whole_words: false` to match inside the run
/// (spec §3, §11 rule 8).
#[test]
fn banned_without_whole_words_matches_inside_a_run_of_japanese() {
    let pack = pack(&[], &[say("Narrator", "今日はokayです")]);

    let at_boundaries = profile("(kind: \"banned\", words: [\"okay\"])");
    assert_eq!(author::findings(&at_boundaries, &pack), []);

    let anywhere = profile("(kind: \"banned\", words: [\"okay\"], whole_words: false)");
    assert_eq!(
        reported(&author::findings(&anywhere, &pack)),
        [(
            "scenes/main.unmei",
            "line 1".to_string(),
            rules::AUTHOR_LINT_BANNED
        )]
    );
}

/// Each `punctuation` setting forbids exactly the forms spec §3's table names,
/// and nothing else (spec §11 rule 8).
#[test]
fn each_punctuation_form_forbids_exactly_the_specs_table() {
    let cases: &[(&str, &str, bool)] = &[
        ("ellipsis: \"three_dots\"", "Wait…", true),
        ("ellipsis: \"three_dots\"", "Wait...", false),
        ("ellipsis: \"character\"", "Wait...", true),
        ("ellipsis: \"character\"", "Wait....", true),
        ("ellipsis: \"character\"", "Wait..", false),
        ("ellipsis: \"character\"", "Wait…", false),
        ("dash: \"em\"", "Wait—here", false),
        ("dash: \"em\"", "Wait--here", true),
        ("dash: \"em\"", "Wait – here", true),
        ("dash: \"spaced_en\"", "Wait – here", false),
        ("dash: \"spaced_en\"", "Wait—here", true),
        ("dash: \"spaced_en\"", "Wait--here", true),
        ("dash: \"double_hyphen\"", "Wait--here", false),
        ("dash: \"double_hyphen\"", "Wait—here", true),
        ("dash: \"double_hyphen\"", "Wait – here", true),
        ("quotes: \"straight\"", "\"Wait\"", false),
        ("quotes: \"straight\"", "“Wait”", true),
        ("quotes: \"curly\"", "“Wait”", false),
        ("quotes: \"curly\"", "\"Wait\"", true),
        ("apostrophe: \"straight\"", "It's fine", false),
        ("apostrophe: \"straight\"", "It’s fine", true),
        ("apostrophe: \"straight\"", "‘Hello’", true),
        ("apostrophe: \"curly\"", "It’s fine", false),
        ("apostrophe: \"curly\"", "'Wait'", true),
    ];

    for (setting, text, breaks) in cases {
        let profile = profile(&format!("(kind: \"punctuation\", {setting})"));
        let pack = pack(&[], &[say("Narrator", text)]);
        assert_eq!(
            !author::findings(&profile, &pack).is_empty(),
            *breaks,
            "`{setting}` over {text:?}"
        );
    }
}

/// A straight-typed contraction is no quotation mark, so `quotes` and
/// `apostrophe` are judged apart: a rule may want curly double marks beside a
/// straight apostrophe, which spec §3's amendment allows (spec §11 rule 8).
#[test]
fn quotes_and_apostrophe_are_judged_apart() {
    let clean = pack(&[], &[say("Narrator", "It's “fine”.")]);
    let mix = profile("(kind: \"punctuation\", quotes: \"curly\", apostrophe: \"straight\")");
    assert_eq!(
        author::findings(&mix, &clean),
        [],
        "a straight apostrophe passes beside curly double marks"
    );

    let swapped = pack(&[], &[say("Narrator", "It’s “fine”.")]);
    let findings = author::findings(&mix, &swapped);
    assert_eq!(
        reported(&findings),
        [(
            "scenes/main.unmei",
            "line 1".to_string(),
            rules::AUTHOR_LINT_PUNCTUATION
        )],
        "{findings:?}"
    );
    assert!(
        findings[0].message.contains("apostrophe"),
        "the message names the setting the line breaks: {}",
        findings[0].message
    );

    let other = profile("(kind: \"punctuation\", quotes: \"straight\", apostrophe: \"curly\")");
    let findings = author::findings(&other, &clean);
    assert!(
        findings[0].message.contains("quotes"),
        "the same line breaks the other setting: {}",
        findings[0].message
    );
}

/// A `speakers` rule always allows `Narrator`, whatever its `allowed` list says
/// (spec §3, §11 rule 8).
#[test]
fn a_speakers_rule_always_allows_narrator() {
    let profile = profile("(kind: \"speakers\", allowed: [\"ace\"])");
    let pack = pack(
        &[("ace", "Ace Tanaka")],
        &[
            say("Narrator", "The gate opens."),
            say("Ace Tanaka", "Fine."),
            say("Teacher", "Take your seats."),
        ],
    );

    let findings = author::findings(&profile, &pack);
    assert_eq!(
        reported(&findings),
        [(
            "scenes/main.unmei",
            "line 3".to_string(),
            rules::AUTHOR_LINT_SPEAKER
        )]
    );
    assert!(
        findings[0].message.contains("Teacher") && findings[0].message.contains("ace"),
        "the message names the speaker and what the rule allows: {}",
        findings[0].message
    );
}

/// Every invalid rule spec §3 lists is `author.rule.invalid`, an error naming
/// where in the profile it sits, and the draft seam refuses the same rules.
#[test]
fn each_invalid_rule_is_an_author_rule_invalid_error() {
    let cases: &[(&str, &str)] = &[
        ("(kind: \"rhyme\")", "rules[0].kind"),
        (
            "(kind: \"max_length\", max: 160, words: [\"okay\"])",
            "rules[0].words",
        ),
        ("(kind: \"max_length\")", "rules[0].max"),
        ("(kind: \"max_length\", max: 0)", "rules[0].max"),
        ("(kind: \"banned\")", "rules[0].words"),
        ("(kind: \"banned\", words: [])", "rules[0].words"),
        ("(kind: \"speakers\")", "rules[0].allowed"),
        ("(kind: \"speakers\", allowed: [])", "rules[0].allowed"),
        ("(kind: \"punctuation\")", "rules[0]"),
        (
            "(kind: \"punctuation\", ellipsis: \"four_dots\")",
            "rules[0].ellipsis",
        ),
        (
            "(kind: \"banned\", words: [\"okay\"], max: 20)",
            "rules[0].max",
        ),
        (
            "(kind: \"max_length\", max: 20, whole_words: false)",
            "rules[0].whole_words",
        ),
        (
            "(kind: \"speakers\", allowed: [\"ace\"], scenes: [\"ghost\"])",
            "rules[0].scenes",
        ),
    ];
    let pack = pack(&[("ace", "Ace Tanaka")], &[say("Ace Tanaka", "A line.")]);

    for (rule, path) in cases {
        let profile = profile(rule);
        let findings = author::findings(&profile, &pack);
        assert_eq!(
            reported(&findings),
            [(
                "author/profile.ron",
                (*path).to_string(),
                rules::AUTHOR_RULE_INVALID
            )],
            "`{rule}`"
        );
        assert_eq!(findings[0].severity, Severity::Error, "`{rule}`");

        let Err(refused) = Linter::new(&profile, &pack) else {
            panic!("`{rule}` must not reach a say-line")
        };
        assert_eq!(reported(&refused), reported(&findings), "`{rule}`");
    }
}

/// With any `author.*` error the check reports no lint and no unmatched voice,
/// so no lint warning is shown and no voice matched against a guess
/// (spec §6, §11 rule 10).
#[test]
fn an_author_error_reports_alone_with_no_lint_and_no_unmatched_voice() {
    let profile = loaded(
        "(format_version: 1, \
         voices: { \"ghost\": (text: \"Quiet.\") }, \
         rules: [(kind: \"max_length\", max: 5), (kind: \"max_length\", max: 0)])",
    );
    let pack = pack(&[], &[say("Narrator", "Far too long")]);

    let findings = author::findings(&profile, &pack);
    assert_eq!(
        reported(&findings),
        [(
            "author/profile.ron",
            "rules[1].max".to_string(),
            rules::AUTHOR_RULE_INVALID
        )]
    );
}

/// An error of one profile family hides the other's warnings, never its errors:
/// the author fixes every error in one pass (spec §11 rule 10).
#[test]
fn every_author_error_reports_together_and_no_warning_does() {
    let profile = loaded(
        "(format_version: 1, \
         voices: { \"Ace Tanaka\": (text: \"Clipped.\"), \"ace\": (text: \"Dry.\"), \"ghost\": (text: \"Quiet.\") }, \
         rules: [(kind: \"max_length\", max: 0)])",
    );
    let pack = pack(
        &[("ace", "Ace Tanaka")],
        &[say("Ace Tanaka", "Far too long")],
    );

    assert_eq!(
        reported(&author::findings(&profile, &pack)),
        [
            (
                "author/profile.ron",
                "voices.ace".to_string(),
                rules::AUTHOR_PARSE
            ),
            (
                "author/profile.ron",
                "rules[0].max".to_string(),
                rules::AUTHOR_RULE_INVALID
            ),
        ]
    );
}

/// The draft seam judges a line against every rule whose filters apply, the ones
/// set `in_check: false` included, and names the rule and its message so a
/// rejection can carry both (spec §3, §5; #293).
#[test]
fn the_draft_seam_yields_each_break_with_its_rule_and_message() {
    let profile = profile(
        "(kind: \"max_length\", max: 5, in_check: false), \
         (kind: \"banned\", words: [\"okay\"], scenes: [\"extra\"])",
    );
    let pack = pack_of(
        &[],
        &[
            ("main", &[say("Narrator", "A line.")]),
            ("extra", &[say("Narrator", "A line.")]),
        ],
    );
    let linter = Linter::new(&profile, &pack).expect("the rules are valid");

    let breaks = linter.judge("main", "Narrator", "Hello there");
    assert_eq!(
        breaks.len(),
        1,
        "a draft is shaped by every rule: {breaks:?}"
    );
    assert_eq!(breaks[0].rule, rules::AUTHOR_LINT_LENGTH);
    assert!(
        breaks[0].message.contains("11"),
        "the message names the count: {}",
        breaks[0].message
    );

    assert_eq!(
        linter.judge("main", "Narrator", "okay"),
        [],
        "the scenes filter keeps the rule off another scene's line"
    );
    let breaks = linter.judge("extra", "Narrator", "okay");
    assert_eq!(breaks.len(), 1, "{breaks:?}");
    assert_eq!(breaks[0].rule, rules::AUTHOR_LINT_BANNED);

    assert_eq!(
        linter.judge_in_check("extra", "Narrator", "okay").len(),
        1,
        "the check lints with a rule in check"
    );
    assert_eq!(
        linter.judge_in_check("main", "Narrator", "Hello there"),
        [],
        "and not with one set `in_check: false`"
    );
}
