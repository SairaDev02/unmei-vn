//! A pack's authoring profile reads apart from the pack, and its file rules are
//! its own (authoring-profile spec §1, §4, §6, §7). The profile has its own
//! entry point, so nothing here runs through `load_pack`.

use std::fs;
use std::io;
use std::path::Path;

use unmei_engine::author::{self, MemorySource, ProfileOutcome};
use unmei_engine::finding::rules;
use unmei_engine::{load_pack, Finding};

mod support;

use support::reported;

/// The spec's own example profile, which carries every part of the format: a
/// style guide, a voice named by a file and one named by inline text, and one
/// rule of each kind, with filters and a scope.
const PROFILE: &str = r#"(
    format_version: 1,
    style_guide: "style.md",
    voices: {
        "ace": (file: "voices/ace.md", samples: ["...Fine. Don't talk."]),
        "Teacher": (text: "Clipped and formal. Never uses first names."),
    },
    rules: [
        (kind: "max_length", max: 160),
        (kind: "banned", words: ["okay"], case_sensitive: false, whole_words: true),
        (kind: "speakers", allowed: ["ace"], scenes: ["first_meeting"]),
        (kind: "punctuation", ellipsis: "three_dots", dash: "em", quotes: "curly", apostrophe: "straight"),
        (kind: "max_length", max: 60, speakers: ["Narrator"], in_check: false),
        (kind: "pattern", regex: "!{2,}", message: "One exclamation mark at most."),
    ],
)"#;

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("a parent")).expect("the parent");
    fs::write(path, bytes).expect("the file");
}

fn messages(findings: &[Finding]) -> String {
    findings
        .iter()
        .map(|finding| finding.message.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Link `target` at `link`. Windows without Developer Mode or the symlink
/// privilege refuses to create one, and a test that cannot make its link skips
/// rather than failing; every other platform runs the case for real.
fn symlink(target: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link);
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// A profile with `count` voices, each naming inline text.
fn voices(count: usize) -> String {
    let entries: Vec<String> = (0..count)
        .map(|index| format!("        \"v{index}\": (text: \"hi\"),"))
        .collect();
    format!(
        "(format_version: 1, voices: {{\n{}\n}})",
        entries.join("\n")
    )
}

/// A profile with `count` `max_length` rules.
fn rules_of(count: usize) -> String {
    let entries: Vec<&str> =
        std::iter::repeat_n("(kind: \"max_length\", max: 160)", count).collect();
    format!("(format_version: 1, rules: [{}])", entries.join(", "))
}

/// A profile with one `banned` rule whose `list` holds `count` words.
fn banned(count: usize, list: &str) -> String {
    let entries: Vec<String> = (0..count).map(|index| format!("\"w{index}\"")).collect();
    let kind = if list == "words" {
        "banned"
    } else {
        "speakers"
    };
    format!(
        "(format_version: 1, rules: [(kind: \"{kind}\", {list}: [{}])])",
        entries.join(", ")
    )
}

/// A profile with `count` files: `profile.ron` and the rest filler, which no rule
/// reads.
fn files_of(count: usize) -> Vec<(String, Vec<u8>)> {
    let mut files = vec![("profile.ron".to_string(), b"(format_version: 1)".to_vec())];
    for index in 1..count {
        files.push((format!("filler-{index}.bin"), vec![b'.'; 4]));
    }
    files
}

/// A pack that holds no `author/` has no profile, which is not a failure
/// (spec §1, §11 rule 1).
#[test]
fn a_pack_without_an_author_folder_is_absent() {
    let pack = tempfile::tempdir().expect("a temp dir");
    write(
        &pack.path().join("pack.ron"),
        b"(name: \"none\", entry: \"main\")",
    );

    let outcome = author::load(pack.path(), None);
    assert!(
        matches!(outcome, ProfileOutcome::Absent),
        "a pack without `author/` has no profile: {outcome:?}"
    );
    assert!(outcome.findings().is_empty(), "absence is not a finding");
    assert!(outcome.profile().is_none());
}

/// The loaded outcome carries what drafting needs: the style guide's text, and
/// the voices and rules as the profile authored them (spec §4, §5).
#[test]
fn the_profile_carries_the_style_guide_the_voices_and_the_rules() {
    let pack = tempfile::tempdir().expect("a temp dir");
    write(&pack.path().join("author/profile.ron"), PROFILE.as_bytes());
    write(
        &pack.path().join("author/style.md"),
        b"Clipped and formal.\n",
    );
    write(
        &pack.path().join("author/voices/ace.md"),
        b"Short sentences.\n",
    );

    let outcome = author::load(pack.path(), None);
    assert_eq!(reported(outcome.findings()), [], "{outcome:?}");
    let profile = outcome.profile().expect("the profile loads");

    let style = profile
        .style_guide
        .as_ref()
        .expect("the style guide is read");
    assert_eq!(style.file, "author/style.md");
    assert_eq!(style.text, "Clipped and formal.\n");

    let keys: Vec<&str> = profile.voices.keys().map(String::as_str).collect();
    assert_eq!(keys, ["Teacher", "ace"]);
    let ace = &profile.voices["ace"];
    assert_eq!(
        ace.text, "Short sentences.\n",
        "a voice's Markdown file is read"
    );
    assert_eq!(ace.samples, ["...Fine. Don't talk."]);
    assert_eq!(
        profile.voices["Teacher"].text, "Clipped and formal. Never uses first names.",
        "a voice's inline text is kept as it is written"
    );
    assert_eq!(profile.voices["Teacher"].samples, [] as [String; 0]);

    assert_eq!(profile.rules.len(), 6);
    let banned = &profile.rules[1];
    assert_eq!(banned.kind, "banned");
    assert_eq!(banned.words.as_deref(), Some(&["okay".to_string()][..]));
    assert_eq!(banned.case_sensitive, Some(false));
    assert_eq!(banned.whole_words, Some(true));
    let scoped = &profile.rules[4];
    assert_eq!(scoped.max, Some(60));
    assert_eq!(scoped.speakers, ["Narrator"]);
    assert!(!scoped.in_check, "`in_check: false` shapes drafts only");
    assert!(profile.rules[0].in_check, "`in_check` defaults to true");
    assert_eq!(profile.rules[5].regex.as_deref(), Some("!{2,}"));
    assert_eq!(
        profile.rules[4].scenes,
        [] as [String; 0],
        "an absent filter is no filter"
    );
}

/// A present `author/` folder without `profile.ron` cannot be read as a profile
/// (spec §1).
#[test]
fn a_folder_with_no_profile_reports_the_read_rule() {
    let pack = tempfile::tempdir().expect("a temp dir");
    write(&pack.path().join("author/style.md"), b"Plain.");

    let outcome = author::load(pack.path(), None);
    assert_eq!(
        reported(outcome.findings()),
        [("author/profile.ron", String::new(), rules::AUTHOR_FILE_READ)]
    );
    assert!(outcome.profile().is_none());
}

/// A style guide the profile names and the folder does not hold is a file the
/// profile cannot read.
#[test]
fn a_style_guide_that_is_not_there_reports_the_read_rule() {
    let pack = tempfile::tempdir().expect("a temp dir");
    write(
        &pack.path().join("author/profile.ron"),
        b"(format_version: 1, style_guide: \"style.md\")",
    );

    let outcome = author::load(pack.path(), None);
    assert_eq!(
        reported(outcome.findings()),
        [("author/style.md", String::new(), rules::AUTHOR_FILE_READ)]
    );
}

/// Invalid RON, a file that is not UTF-8 and an unknown field are the one parse
/// rule (spec §1, §8).
#[test]
fn a_profile_the_format_does_not_accept_reports_the_parse_rule() {
    for (name, bytes) in [
        ("invalid RON", b"(format_version: 1".to_vec()),
        ("not UTF-8", vec![0xff, 0xfe]),
        ("an unknown field", {
            b"(format_version: 1, style: \"style.md\")".to_vec()
        }),
        ("an unknown voice field", {
            b"(format_version: 1, voices: {\"ace\": (tone: \"dry\")})".to_vec()
        }),
        ("an unknown rule field", {
            b"(format_version: 1, rules: [(kind: \"max_length\", max: 1, tone: \"dry\")])".to_vec()
        }),
    ] {
        let source = MemorySource::new(&author::FOLDER, vec![("profile.ron".to_string(), bytes)]);
        let outcome = author::load_from(&source, None);
        assert_eq!(
            reported(outcome.findings()),
            [("author/profile.ron", String::new(), rules::AUTHOR_PARSE)],
            "{name}"
        );
    }
}

/// A style guide that is not UTF-8 is a parse failure of the file the profile
/// named.
#[test]
fn a_style_guide_that_is_not_utf8_reports_the_parse_rule() {
    let source = MemorySource::new(
        &author::FOLDER,
        vec![
            (
                "profile.ron".to_string(),
                b"(format_version: 1, style_guide: \"style.md\")".to_vec(),
            ),
            ("style.md".to_string(), vec![0xff, 0xfe]),
        ],
    );
    let outcome = author::load_from(&source, None);
    assert_eq!(
        reported(outcome.findings()),
        [("author/style.md", String::new(), rules::AUTHOR_PARSE)]
    );
}

/// A voice gives exactly one of a Markdown file inside `author/` and an inline
/// string, and both or neither is the parse rule (spec §2, §8, §11 rule 5).
#[test]
fn a_voice_with_both_or_neither_of_file_and_text_is_a_parse_failure() {
    for (name, voices) in [
        (
            "both",
            "{\"ace\": (file: \"voices/ace.md\", text: \"Clipped.\")}",
        ),
        ("neither", "{\"ace\": (samples: [\"Fine.\"])}"),
    ] {
        let profile = format!("(format_version: 1, voices: {voices})");
        let source = MemorySource::from_text(
            &author::FOLDER,
            &[
                ("profile.ron", profile.as_str()),
                ("voices/ace.md", "Short sentences.\n"),
            ],
        );
        let outcome = author::load_from(&source, None);
        assert_eq!(
            reported(outcome.findings()),
            [(
                "author/profile.ron",
                "voices.ace".to_string(),
                rules::AUTHOR_PARSE
            )],
            "{name}"
        );
        assert!(outcome.profile().is_none(), "{name}: the profile fails");
    }
}

/// A voice file is confined to `author/` like every other path the profile
/// names, and it is judged before anything reads it (spec §7, §11 rule 4): the
/// file behind an escaping path would otherwise report its own read failure.
#[test]
fn a_voice_file_that_leaves_the_folder_escapes() {
    for path in ["../ace.md", "/etc/ace.md", "voices/../../ace.md"] {
        let profile = format!("(format_version: 1, voices: {{\"ace\": (file: \"{path}\")}})");
        let source = MemorySource::from_text(
            &author::FOLDER,
            &[
                ("profile.ron", profile.as_str()),
                ("styles/ace.md", "Short sentences.\n"),
            ],
        );
        let outcome = author::load_from(&source, None);
        assert_eq!(
            reported(outcome.findings()),
            [(
                "author/profile.ron",
                "voices.ace.file".to_string(),
                rules::AUTHOR_PATH_ESCAPE
            )],
            "`{path}` escapes"
        );
    }
}

/// A voice file the folder does not hold cannot be read, and one that is not
/// UTF-8 cannot be parsed (spec §2, §8).
#[test]
fn a_voice_file_that_cannot_be_read_or_parsed_reports_its_rule() {
    let profile = "(format_version: 1, voices: {\"ace\": (file: \"voices/ace.md\")})";
    let missing = MemorySource::from_text(&author::FOLDER, &[("profile.ron", profile)]);
    assert_eq!(
        reported(author::load_from(&missing, None).findings()),
        [(
            "author/voices/ace.md",
            String::new(),
            rules::AUTHOR_FILE_READ
        )]
    );

    let bytes = MemorySource::new(
        &author::FOLDER,
        vec![
            ("profile.ron".to_string(), profile.as_bytes().to_vec()),
            ("voices/ace.md".to_string(), vec![0xff, 0xfe]),
        ],
    );
    assert_eq!(
        reported(author::load_from(&bytes, None).findings()),
        [("author/voices/ace.md", String::new(), rules::AUTHOR_PARSE)]
    );
}

/// The format version is 1, matched exactly (spec §1).
#[test]
fn a_version_this_build_does_not_read_reports_the_version_rule() {
    for version in [0, 2] {
        let profile = format!("(format_version: {version})");
        let source = MemorySource::from_text(
            &author::FOLDER,
            &[("profile.ron", profile.as_str()), ("style.md", "Plain.")],
        );
        let outcome = author::load_from(&source, None);
        assert_eq!(
            reported(outcome.findings()),
            [(
                "author/profile.ron",
                "format_version".to_string(),
                rules::AUTHOR_VERSION
            )],
            "version {version}"
        );
        assert!(
            messages(outcome.findings()).contains("this build reads version 1"),
            "{}",
            messages(outcome.findings())
        );
    }
}

/// §7's confinement applies to the one path a profile names, and it is judged
/// before anything reads it.
#[test]
fn a_style_guide_that_leaves_the_folder_escapes() {
    for path in ["../style.md", "/etc/style.md", "notes/../../style.md"] {
        let profile = format!("(format_version: 1, style_guide: \"{path}\")");
        let source = MemorySource::from_text(
            &author::FOLDER,
            &[("profile.ron", profile.as_str()), ("style.md", "Plain.")],
        );
        let outcome = author::load_from(&source, None);
        assert_eq!(
            reported(outcome.findings()),
            [(
                "author/profile.ron",
                "style_guide".to_string(),
                rules::AUTHOR_PATH_ESCAPE
            )],
            "`{path}` escapes"
        );
    }
}

/// A link out of `author/` is reported at the link, and no file behind it is
/// read: the folder itself refuses the escape.
#[test]
fn a_link_out_of_the_folder_escapes() {
    let pack = tempfile::tempdir().expect("a temp dir");
    write(
        &pack.path().join("author/profile.ron"),
        b"(format_version: 1, style_guide: \"style.md\")",
    );
    write(&pack.path().join("pit/style.md"), b"Outside the folder.");
    let link = pack.path().join("author/style.md");
    if let Err(error) = symlink(&pack.path().join("pit/style.md"), &link) {
        eprintln!("skipped: the platform refused a symlink: {error}");
        return;
    }

    let outcome = author::load(pack.path(), None);
    assert_eq!(
        reported(outcome.findings()),
        [("author/style.md", String::new(), rules::AUTHOR_PATH_ESCAPE)]
    );
}

/// §7's voice cap counts the profile's voices, and names the cap and the value
/// found (spec §11 rule 3).
#[test]
fn the_voice_cap_is_the_one_the_profile_obeys() {
    let at_cap = MemorySource::from_text(
        &author::FOLDER,
        &[("profile.ron", voices(author::MAX_VOICES).as_str())],
    );
    assert_eq!(
        author::load_from(&at_cap, None).findings(),
        [],
        "128 is the cap"
    );

    let over = MemorySource::from_text(
        &author::FOLDER,
        &[("profile.ron", voices(author::MAX_VOICES + 1).as_str())],
    );
    let outcome = author::load_from(&over, None);
    assert_eq!(
        reported(outcome.findings()),
        [(
            "author/profile.ron",
            "voices".to_string(),
            rules::AUTHOR_CAP
        )]
    );
    let message = messages(outcome.findings());
    assert!(message.contains("129"), "the value found: {message}");
    assert!(message.contains("128"), "the cap: {message}");
}

/// §7's sample cap counts one voice's samples.
#[test]
fn the_sample_cap_is_the_one_a_voice_obeys() {
    let profile = |count: usize| {
        let samples: Vec<String> = (0..count).map(|index| format!("\"s{index}\"")).collect();
        format!(
            "(format_version: 1, voices: {{\"ace\": (text: \"hi\", samples: [{}])}})",
            samples.join(", ")
        )
    };
    let at_cap = MemorySource::from_text(
        &author::FOLDER,
        &[("profile.ron", profile(author::MAX_SAMPLES).as_str())],
    );
    assert_eq!(
        author::load_from(&at_cap, None).findings(),
        [],
        "16 is the cap"
    );

    let over = MemorySource::from_text(
        &author::FOLDER,
        &[("profile.ron", profile(author::MAX_SAMPLES + 1).as_str())],
    );
    let outcome = author::load_from(&over, None);
    assert_eq!(
        reported(outcome.findings()),
        [(
            "author/profile.ron",
            "voices.ace.samples".to_string(),
            rules::AUTHOR_CAP
        )]
    );
    let message = messages(outcome.findings());
    assert!(
        message.contains("17") && message.contains("16"),
        "{message}"
    );
}

/// §7's rule cap counts the profile's rules.
#[test]
fn the_rule_cap_is_the_one_the_profile_obeys() {
    let at_cap = MemorySource::from_text(
        &author::FOLDER,
        &[("profile.ron", rules_of(author::MAX_RULES).as_str())],
    );
    assert_eq!(
        author::load_from(&at_cap, None).findings(),
        [],
        "128 is the cap"
    );

    let over = MemorySource::from_text(
        &author::FOLDER,
        &[("profile.ron", rules_of(author::MAX_RULES + 1).as_str())],
    );
    let outcome = author::load_from(&over, None);
    assert_eq!(
        reported(outcome.findings()),
        [("author/profile.ron", "rules".to_string(), rules::AUTHOR_CAP)]
    );
    let message = messages(outcome.findings());
    assert!(
        message.contains("129") && message.contains("128"),
        "{message}"
    );
}

/// §7's list cap counts the entries of one `words` or `allowed` list.
#[test]
fn the_list_cap_is_the_one_a_words_or_allowed_list_obeys() {
    for list in ["words", "allowed"] {
        let at_cap = MemorySource::from_text(
            &author::FOLDER,
            &[(
                "profile.ron",
                banned(author::MAX_LIST_ENTRIES, list).as_str(),
            )],
        );
        assert_eq!(
            author::load_from(&at_cap, None).findings(),
            [],
            "{list}: 512 is the cap"
        );

        let over = MemorySource::from_text(
            &author::FOLDER,
            &[(
                "profile.ron",
                banned(author::MAX_LIST_ENTRIES + 1, list).as_str(),
            )],
        );
        let outcome = author::load_from(&over, None);
        assert_eq!(
            reported(outcome.findings()),
            [(
                "author/profile.ron",
                format!("rules[0].{list}"),
                rules::AUTHOR_CAP
            )],
            "{list}"
        );
        let message = messages(outcome.findings());
        assert!(
            message.contains("513") && message.contains("512"),
            "{message}"
        );
    }
}

/// §7's file caps are the author folder's: its count, one file and all of them.
#[test]
fn the_file_caps_are_the_author_folders() {
    let at_cap = MemorySource::new(&author::FOLDER, files_of(author::MAX_FILES));
    assert_eq!(
        author::load_from(&at_cap, None).findings(),
        [],
        "64 files is the cap"
    );
    let over = MemorySource::new(&author::FOLDER, files_of(author::MAX_FILES + 1));
    let outcome = author::load_from(&over, None);
    assert_eq!(
        reported(outcome.findings()),
        [("author/", String::new(), rules::AUTHOR_CAP)]
    );

    let file = |size: usize| {
        MemorySource::new(
            &author::FOLDER,
            vec![
                ("profile.ron".to_string(), b"(format_version: 1)".to_vec()),
                ("big.md".to_string(), vec![b'.'; size]),
            ],
        )
    };
    let at_cap = author::MAX_FILE_BYTES as usize;
    assert_eq!(
        author::load_from(&file(at_cap), None).findings(),
        [],
        "256 KiB is the cap for one file"
    );
    let outcome = author::load_from(&file(at_cap + 1), None);
    assert_eq!(
        reported(outcome.findings()),
        [("author/big.md", String::new(), rules::AUTHOR_CAP)]
    );

    let profile = "(format_version: 1)";
    let every_file = |room: usize| {
        let mut files = vec![
            ("profile.ron".to_string(), profile.as_bytes().to_vec()),
            ("a.bin".to_string(), vec![b'.'; at_cap]),
            ("b.bin".to_string(), vec![b'.'; at_cap]),
            ("c.bin".to_string(), vec![b'.'; at_cap]),
            ("d.bin".to_string(), vec![b'.'; room]),
        ];
        files.retain(|(_, bytes)| !bytes.is_empty());
        MemorySource::new(&author::FOLDER, files)
    };
    let room = author::MAX_TOTAL_BYTES as usize - profile.len() - 3 * at_cap;
    assert_eq!(
        author::load_from(&every_file(room), None).findings(),
        [],
        "1 MiB is the cap for every file"
    );
    let outcome = author::load_from(&every_file(room + 1), None);
    assert_eq!(
        reported(outcome.findings()),
        [("author/", String::new(), rules::AUTHOR_CAP)]
    );
    let message = messages(outcome.findings());
    assert!(
        message.contains("1048577") || message.contains("1048576"),
        "the value found: {message}"
    );
}

/// The boot's loader never reads the profile (spec §4, §11 rule 15): a pack
/// whose `author/` is broken still loads with no `author.*` finding.
#[test]
fn loading_a_pack_never_reads_its_profile() {
    let pack = tempfile::tempdir().expect("a temp dir");
    write(
        &pack.path().join("pack.ron"),
        b"(name: \"boot\", entry: \"main\")",
    );
    write(&pack.path().join("state.ron"), b"(met_ace: false,)");
    write(
        &pack.path().join("scenes/main.unmei"),
        b"Narrator: Hello.\n",
    );
    fs::create_dir_all(pack.path().join("npcs")).expect("the npcs folder");
    write(
        &pack.path().join("author/profile.ron"),
        b"(format_version: 2",
    );

    let loaded = load_pack(pack.path()).expect("the pack loads");
    let author_findings: Vec<&Finding> = loaded
        .warnings
        .iter()
        .filter(|finding| finding.rule.starts_with("author."))
        .collect();
    assert_eq!(author_findings, [] as [&Finding; 0]);
}
