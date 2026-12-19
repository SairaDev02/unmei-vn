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

mod support;

use support::reported;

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

/// A pack whose one scene, `main`, holds `lines`.
fn pack(npcs: &[(&str, &str)], lines: &[Line]) -> Pack {
    pack_of(npcs, &[("main", lines)])
}

/// The profile `ron` writes, which every file rule accepts.
fn loaded(ron: &str) -> AuthorProfile {
    let source = MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron)]);
    let outcome = author::load_from(&source, None);
    assert_eq!(outcome.findings(), [], "{outcome:?}");
    outcome.profile().expect("the profile loads").clone()
}

/// A profile holding `rules`, and nothing else.
fn profile(rules: &str) -> AuthorProfile {
    loaded(&format!("(format_version: 1, rules: [{rules}])"))
}

/// A profile holding `rules` loaded against `pack`, so a `scenes` filter is
/// judged against the pack's own scene ids (spec §3).
fn profile_in(rules: &str, pack: &Pack) -> AuthorProfile {
    let ron = format!("(format_version: 1, rules: [{rules}])");
    let source = MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron.as_str())]);
    let outcome = author::load_from(&source, Some(pack));
    assert_eq!(outcome.findings(), [], "{outcome:?}");
    outcome.profile().expect("the profile loads").clone()
}

/// The findings `ron` gives the profile's own load against `pack` (spec §3): a
/// rule whose own fields are invalid fails the profile, so no caller drafts over
/// a rule the check would reject.
fn refused(ron: &str, pack: &Pack) -> Vec<Finding> {
    let source = MemorySource::from_text(&author::FOLDER, &[("profile.ron", ron)]);
    author::load_from(&source, Some(pack)).findings().to_vec()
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
            Line::Bg {
                id: "school".to_string(),
                transition: None,
            },
            say("Narrator", "Short"),
            Line::Bg {
                id: "hall".to_string(),
                transition: None,
            },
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
    let pack = pack_of(
        &[],
        &[
            ("main", &[say("Narrator", "Far too long")]),
            ("extra", &[say("Narrator", "Far too long")]),
        ],
    );
    let profile = profile_in("(kind: \"max_length\", max: 5, scenes: [\"extra\"])", &pack);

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

    let findings = refused(
        "(format_version: 1, rules: [(kind: \"max_length\", max: 0, in_check: false)])",
        &pack,
    );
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

/// A contraction and a combined letter are one word each, so a banned entry
/// matches neither: `don` is not in `don't`, and `cafe` is not in the `café` a
/// text spells with a combining mark (spec §3, §11 rule 8).
#[test]
fn a_contraction_and_a_combining_mark_continue_their_word() {
    let profile =
        profile("(kind: \"banned\", words: [\"don\"]), (kind: \"banned\", words: [\"cafe\"])");

    let joined = pack(&[], &[say("Narrator", "Don't stop at the cafe\u{0301}.")]);
    assert_eq!(
        author::findings(&profile, &joined),
        [],
        "a contraction and a combined letter are words of their own"
    );

    let curly = pack(&[], &[say("Narrator", "Don\u{2019}t stop.")]);
    assert_eq!(
        author::findings(&profile, &curly),
        [],
        "a curly apostrophe continues its word too"
    );

    let plain = pack(&[], &[say("Narrator", "Don and cafe are words.")]);
    assert_eq!(
        reported(&author::findings(&profile, &plain)).len(),
        2,
        "the entries still match the plain words"
    );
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
/// where in the profile it sits, and the profile's own load refuses it, so no
/// caller drafts over one.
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
        ("(kind: \"pattern\", regex: \"!{2,}\")", "rules[0].message"),
        ("(kind: \"pattern\", message: \"No!\")", "rules[0].regex"),
        (
            "(kind: \"pattern\", regex: \"!{2,\", message: \"No!\")",
            "rules[0].regex",
        ),
        (
            "(kind: \"pattern\", regex: \"a\", message: \"No!\", allowed: [\"ace\"])",
            "rules[0].allowed",
        ),
        (
            "(kind: \"pattern\", regex: \"\", message: \"No!\")",
            "rules[0].regex",
        ),
        (
            "(kind: \"pattern\", regex: \"!\", message: \"\")",
            "rules[0].message",
        ),
        (
            "(kind: \"pattern\", regex: \"!\", message: \"   \")",
            "rules[0].message",
        ),
    ];
    let pack = pack(&[("ace", "Ace Tanaka")], &[say("Ace Tanaka", "A line.")]);

    for (rule, path) in cases {
        let findings = refused(&format!("(format_version: 1, rules: [{rule}])"), &pack);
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
    }
}

/// With any `author.*` error the check reports no lint and no unmatched voice,
/// so no lint warning is shown and no voice matched against a guess
/// (spec §6, §11 rule 10).
#[test]
fn an_author_error_reports_alone_with_no_lint_and_no_unmatched_voice() {
    let pack = pack(&[], &[say("Narrator", "Far too long")]);
    let findings = refused(
        "(format_version: 1, \
         voices: { \"ghost\": (text: \"Quiet.\") }, \
         rules: [(kind: \"max_length\", max: 5), (kind: \"max_length\", max: 0)])",
        &pack,
    );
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
    let pack = pack(
        &[("ace", "Ace Tanaka")],
        &[say("Ace Tanaka", "Far too long")],
    );

    assert_eq!(
        reported(&refused(
            "(format_version: 1, \
         voices: { \"Ace Tanaka\": (text: \"Clipped.\"), \"ace\": (text: \"Dry.\"), \"ghost\": (text: \"Quiet.\") }, \
         rules: [(kind: \"max_length\", max: 0)])",
            &pack,
        )),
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
    let pack = pack_of(
        &[],
        &[
            ("main", &[say("Narrator", "A line.")]),
            ("extra", &[say("Narrator", "A line.")]),
        ],
    );
    let profile = profile_in(
        "(kind: \"max_length\", max: 5, in_check: false), \
         (kind: \"banned\", words: [\"okay\"], scenes: [\"extra\"])",
        &pack,
    );
    let linter = Linter::new(&profile, &pack);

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

/// The prompt's rules half (#293, spec §5): every rule whose `scenes` filter
/// takes the target scene is restated as one plain instruction, the rules set
/// `in_check: false` included, and a rule whose filter excludes the target scene
/// is not restated there.
#[test]
fn the_prompt_seam_restates_each_rule_that_applies_to_the_scene() {
    let pack = pack_of(
        &[("ace", "Ace Tanaka")],
        &[
            ("main", &[say("Narrator", "A line.")]),
            ("extra", &[say("Narrator", "A line.")]),
        ],
    );
    let profile = profile_in(
        "(kind: \"max_length\", max: 60), \
         (kind: \"banned\", words: [\"okay\"], speakers: [\"ace\"], in_check: false), \
         (kind: \"pattern\", regex: \"!{2,}\", message: \"One exclamation mark at most.\"), \
         (kind: \"max_length\", max: 20, scenes: [\"extra\"])",
        &pack,
    );
    let linter = Linter::new(&profile, &pack);

    assert_eq!(
        linter.scene_rules("main"),
        [
            "Keep every line to at most 60 characters.",
            "Never use any of these banned entries: `okay`. This rule applies only to lines spoken by `ace`.",
            "Never write a line matching the pattern `!{2,}`: One exclamation mark at most.",
        ],
        "the target scene's rules, `in_check: false` included, in profile order"
    );
    assert!(
        linter
            .scene_rules("extra")
            .iter()
            .any(|text| text.contains("at most 20")),
        "another scene's rule is restated for that scene: {:?}",
        linter.scene_rules("extra")
    );
}

/// The prompt's rules half names the other two kinds' demands in the same plain
/// wording: who may speak, and the one punctuation form each setting allows
/// (#293, spec §5).
#[test]
fn the_prompt_seam_restates_the_speakers_and_punctuation_kinds() {
    let profile = profile(
        "(kind: \"speakers\", allowed: [\"ace\", \"Teacher\"]), \
         (kind: \"punctuation\", ellipsis: \"three_dots\", dash: \"spaced_en\", \
          quotes: \"curly\", apostrophe: \"straight\")",
    );
    let pack = pack(&[("ace", "Ace Tanaka")], &[say("Narrator", "A line.")]);
    let linter = Linter::new(&profile, &pack);

    assert_eq!(
        linter.scene_rules("main"),
        [
            "Never use a speaker other than `ace`, `Teacher`; `Narrator` may always speak.",
            "Use exactly these forms: three full stops (`...`) for an ellipsis; a spaced en dash (` – `) for a dash; curly double quotation marks (`“ ”`) for quotations; straight apostrophes (`'`). Never use another form.",
        ]
    );
}

/// A `pattern` break is the rule's message itself, as one warning on the line it
/// matches (spec §3, §11 rule 7).
#[test]
fn a_pattern_break_is_the_rules_warning_with_the_rules_message() {
    let profile = profile(
        "(kind: \"pattern\", regex: \"!{2,}\", message: \"One exclamation mark at most.\")",
    );
    let pack = pack(
        &[],
        &[
            say("Narrator", "The gate is locked."),
            say("Narrator", "Wait!! The gate is locked!"),
        ],
    );

    let findings = author::findings(&profile, &pack);
    assert_eq!(
        reported(&findings),
        [(
            "scenes/main.unmei",
            "line 2".to_string(),
            rules::AUTHOR_LINT_PATTERN
        )],
        "`!{{2,}}` matches anywhere in the line"
    );
    assert_eq!(findings[0].severity, Severity::Warning);
    assert_eq!(
        findings[0].message, "One exclamation mark at most.",
        "the rule's `message` is the finding's message"
    );
}

/// A `pattern` rule honours its `speakers` and `scenes` filters and its
/// `in_check` scope like every other kind (spec §3, §11 rule 7).
#[test]
fn a_pattern_rule_honours_its_filters_and_its_scope() {
    let pack = pack_of(
        &[("ace", "Ace Tanaka")],
        &[
            (
                "main",
                &[
                    say("Ace Tanaka", "Well, okay then."),
                    say("Teacher", "Well, okay then."),
                    say("Ace Tanaka", "Sorry, no."),
                    say("Teacher", "Wait here."),
                ],
            ),
            ("extra", &[say("Ace Tanaka", "Well, sorry, no.")]),
        ],
    );
    let profile = profile_in(
        "(kind: \"pattern\", regex: \"okay\", message: \"No `okay`.\", speakers: [\"Teacher\"]), \
         (kind: \"pattern\", regex: \"sorry\", message: \"No apologies.\", scenes: [\"extra\"]), \
         (kind: \"pattern\", regex: \"wait\", message: \"Draft only.\", in_check: false)",
        &pack,
    );

    assert_eq!(
        reported(&author::findings(&profile, &pack)),
        [
            (
                "scenes/extra.unmei",
                "line 1".to_string(),
                rules::AUTHOR_LINT_PATTERN
            ),
            (
                "scenes/main.unmei",
                "line 2".to_string(),
                rules::AUTHOR_LINT_PATTERN
            ),
        ],
        "the speaker filter, the scene filter and `in_check: false` each hold"
    );

    let linter = Linter::new(&profile, &pack);
    let breaks = linter.judge("main", "Teacher", "We wait here.");
    assert_eq!(
        breaks.len(),
        1,
        "a draft is shaped by every rule: {breaks:?}"
    );
    assert_eq!(breaks[0].rule, rules::AUTHOR_LINT_PATTERN);
    assert_eq!(breaks[0].message, "Draft only.");
    assert_eq!(
        linter.judge_in_check("main", "Teacher", "We wait here."),
        [],
        "and the check does not lint with it"
    );
}

/// §7's character cap on one `regex`: 256 characters pass and the 257th is
/// `author.cap` (spec §11 rules 3 and 9).
#[test]
fn the_regex_character_cap_is_the_one_a_pattern_obeys() {
    let pack = pack(&[], &[say("Narrator", "A line.")]);
    let rule = |regex: &str| {
        profile(&format!(
            "(kind: \"pattern\", regex: \"{regex}\", message: \"Too long.\")"
        ))
    };

    let at_cap = rule(&"a".repeat(author::MAX_REGEX_CHARS));
    assert_eq!(
        author::findings(&at_cap, &pack),
        [],
        "256 characters is the cap and it passes"
    );

    let over = format!(
        "(format_version: 1, rules: [(kind: \"pattern\", regex: \"{}\", message: \"Too long.\")])",
        "a".repeat(author::MAX_REGEX_CHARS + 1)
    );
    let findings = refused(&over, &pack);
    assert_eq!(
        reported(&findings),
        [(
            "author/profile.ron",
            "rules[0].regex".to_string(),
            rules::AUTHOR_CAP
        )]
    );
    assert_eq!(findings[0].severity, Severity::Error);
    assert!(
        findings[0].message.contains("256") && findings[0].message.contains("257"),
        "the message names the cap and the value found: {}",
        findings[0].message
    );
}

/// §7's compiled-size cap on one `regex`: the largest repeated `\w` that
/// compiles under 1 MiB passes, and the next one is `author.cap` (spec §11
/// rules 3 and 9). `\w` is Unicode-aware, so each one adds roughly 50 KB to the
/// compiled program and a 42-character pattern already exceeds the cap, well
/// under §7's 256-character limit. The rungs are found rather than written down
/// so a dependency bump that moves the boundary re-measures it.
#[test]
fn the_compiled_size_cap_is_the_one_a_pattern_obeys() {
    let pack = pack(&[], &[say("Narrator", "-")]);
    let findings = |repeats: usize| {
        let ron = format!(
            "(format_version: 1, rules: [(kind: \"pattern\", regex: \"{}\", message: \"Too big.\")])",
            "\\\\w".repeat(repeats)
        );
        refused(&ron, &pack)
    };

    let mut largest = 1;
    while findings(largest + 1).is_empty() && largest < 64 {
        largest += 1;
    }
    assert!(
        largest >= 2,
        "the cap is not so small that no repeated `\\w` fits"
    );
    assert_eq!(
        findings(largest),
        [],
        "{largest} repeated `\\w` compile under the cap and pass"
    );

    let over = findings(largest + 1);
    assert_eq!(
        reported(&over),
        [(
            "author/profile.ron",
            "rules[0].regex".to_string(),
            rules::AUTHOR_CAP
        )],
        "{count} repeated `\\w` are over the cap: {over:?}",
        count = largest + 1
    );
    assert!(
        over[0]
            .message
            .contains(&author::MAX_REGEX_BYTES.to_string()),
        "the message names the cap: {}",
        over[0].message
    );
}

/// §3's limit on a `pattern`'s `message`: 200 characters pass and the 201st is
/// `author.rule.invalid`, because §3 constrains the field and §8's cap id covers
/// §7's caps alone (spec §3, §8).
#[test]
fn a_pattern_message_over_200_characters_is_an_invalid_rule() {
    let pack = pack(&[], &[say("Narrator", "A line.")]);
    let rule = |message: String| {
        profile(&format!(
            "(kind: \"pattern\", regex: \"zzz\", message: \"{message}\")"
        ))
    };

    assert_eq!(
        author::findings(&rule("m".repeat(author::MAX_MESSAGE_CHARS)), &pack),
        [],
        "200 characters is the limit and it passes"
    );

    let findings = refused(
        &format!(
            "(format_version: 1, rules: [(kind: \"pattern\", regex: \"zzz\", message: \"{}\")])",
            "m".repeat(author::MAX_MESSAGE_CHARS + 1)
        ),
        &pack,
    );
    assert_eq!(
        reported(&findings),
        [(
            "author/profile.ron",
            "rules[0].message".to_string(),
            rules::AUTHOR_RULE_INVALID
        )]
    );
    assert_eq!(findings[0].severity, Severity::Error);
}

/// A `regex` the crate refuses is `author.rule.invalid` carrying the crate's own
/// reason on one line, so a finding stays one line in the check's report
/// (spec §3, §11 rule 9).
#[test]
fn a_regex_that_fails_to_compile_reports_the_crates_reason_on_one_line() {
    let pack = pack(&[], &[say("Narrator", "A line.")]);

    let findings = refused(
        "(format_version: 1, rules: [(kind: \"pattern\", regex: \"(unclosed\", message: \"Balanced.\")])",
        &pack,
    );
    assert_eq!(
        reported(&findings),
        [(
            "author/profile.ron",
            "rules[0].regex".to_string(),
            rules::AUTHOR_RULE_INVALID
        )]
    );
    let message = &findings[0].message;
    assert!(!message.contains('\n'), "one line: {message}");
    assert!(
        message.len() > "the regex does not compile: ".len(),
        "the crate's reason is there: {message}"
    );
}

/// A pattern that backtracks exponentially finishes in time linear in the line,
/// because the `regex` crate does not backtrack (spec §3, §11 rule 9). The line
/// is long enough that a backtracking engine could not finish it, and the
/// ceiling is generous enough that only an unbounded search misses it.
#[test]
fn a_pathological_pattern_finishes_in_linear_time() {
    let profile = profile("(kind: \"pattern\", regex: \"(a+)+b\", message: \"No run.\")");
    let pack = pack(&[], &[say("Narrator", &"a".repeat(4000))]);

    let start = std::time::Instant::now();
    let findings = author::findings(&profile, &pack);
    let elapsed = start.elapsed();

    assert_eq!(findings, [], "`(a+)+b` does not match a run of `a`");
    assert!(
        elapsed < std::time::Duration::from_secs(5),
        "a 4000-character line takes {elapsed:?}, so the search is not linear"
    );
}
