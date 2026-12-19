use std::fs;
use std::path::Path;

use unmei_engine::finding::Severity;
use unmei_engine::lang::{self, LangOutcome};
use unmei_engine::load_pack;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("a parent")).unwrap();
    fs::write(path, text).unwrap();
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

fn errors(outcome: &LangOutcome) -> Vec<(&str, &str)> {
    outcome
        .findings()
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .map(|finding| (finding.file.as_str(), finding.rule.as_str()))
        .collect()
}

fn minimal_lang(root: &Path, tag: &str) {
    write(
        root,
        &format!("lang/{tag}/lang.ron"),
        "(format_version: 1, name: \"L\")",
    );
}

#[test]
fn copy_override_cap_passes_at_512_and_fails_at_513() {
    for (length, expected) in [
        (512usize, vec![]),
        (513, vec![("lang/ja/lang.ron", "lang.cap")]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        simple_pack(dir.path());
        write(
            dir.path(),
            "lang/ja/lang.ron",
            &format!(
                "(format_version: 1, name: \"L\", copy: {{\"title.row.continue\": \"{}\"}})",
                "a".repeat(length)
            ),
        );
        let loaded = load_pack(dir.path()).expect("the pack loads");
        assert_eq!(errors(&loaded.lang), expected, "length {length}");
    }
}

#[test]
fn speaker_cap_passes_at_256_and_fails_at_257() {
    for (count, expected) in [
        (256usize, vec![]),
        (257, vec![("lang/ja/lang.ron", "lang.cap")]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        simple_pack(dir.path());
        let entries: Vec<String> = (0..count)
            .map(|index| format!("\"s{index}\": \"v{index}\""))
            .collect();
        write(
            dir.path(),
            "lang/ja/lang.ron",
            &format!(
                "(format_version: 1, name: \"L\", speakers: {{{}}})",
                entries.join(",")
            ),
        );
        let loaded = load_pack(dir.path()).expect("the pack loads");
        assert_eq!(errors(&loaded.lang), expected, "count {count}");
    }
}

#[test]
fn values_key_cap_and_entries_cap_pass_at_the_limit_and_fail_one_over() {
    for (count, expected) in [
        (256usize, vec![]),
        (257, vec![("lang/ja/lang.ron", "lang.cap")]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        simple_pack(dir.path());
        let keys: Vec<String> = (0..count)
            .map(|index| format!("\"k{index}\": {{\"a\": \"b\"}}"))
            .collect();
        write(
            dir.path(),
            "lang/ja/lang.ron",
            &format!(
                "(format_version: 1, name: \"L\", values: {{{}}})",
                keys.join(",")
            ),
        );
        let loaded = load_pack(dir.path()).expect("the pack loads");
        assert_eq!(errors(&loaded.lang), expected, "keys {count}");
    }
    for (count, expected) in [
        (256usize, vec![]),
        (257, vec![("lang/ja/lang.ron", "lang.cap")]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        simple_pack(dir.path());
        let entries: Vec<String> = (0..count)
            .map(|index| format!("\"v{index}\": \"b\"",))
            .collect();
        write(
            dir.path(),
            "lang/ja/lang.ron",
            &format!(
                "(format_version: 1, name: \"L\", values: {{\"mood\": {{{}}}}})",
                entries.join(",")
            ),
        );
        let loaded = load_pack(dir.path()).expect("the pack loads");
        assert_eq!(errors(&loaded.lang), expected, "entries {count}");
    }
}

#[test]
fn language_folder_cap_passes_at_64_and_fails_at_65() {
    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    for tag in tags(64) {
        minimal_lang(dir.path(), &tag);
    }
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(errors(&loaded.lang), []);
    assert_eq!(loaded.lang.languages().unwrap().len(), 64);

    minimal_lang(dir.path(), "zz");
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(errors(&loaded.lang), [("lang/", "lang.cap")]);
    assert!(loaded.lang.languages().unwrap().is_empty());
}

fn tags(count: usize) -> Vec<String> {
    (0..count)
        .map(|index| {
            let first = char::from(b'a' + (index / 26) as u8);
            let second = char::from(b'a' + (index % 26) as u8);
            format!("{first}{second}")
        })
        .collect()
}

#[test]
fn file_count_cap_passes_at_256_and_fails_at_257() {
    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    minimal_lang(dir.path(), "ja");
    for index in 0..255 {
        write(
            dir.path(),
            &format!("lang/ja/scenes/s{index}.ron"),
            "(say: {}, choices: {})",
        );
    }
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(errors(&loaded.lang), []);
    assert!(loaded.lang.language("ja").is_some());

    write(
        dir.path(),
        "lang/ja/scenes/s255.ron",
        "(say: {}, choices: {})",
    );
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(errors(&loaded.lang), [("lang/ja/", "lang.cap")]);
    assert!(loaded.lang.language("ja").is_none());
}

#[test]
fn one_file_cap_passes_at_1_mib_and_fails_one_byte_over() {
    for over in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        simple_pack(dir.path());
        minimal_lang(dir.path(), "ja");
        let mut text = "(say: {}, choices: {})".to_string();
        let wanted = (lang::MAX_FILE_BYTES as usize) + usize::from(over);
        text.push_str(&" ".repeat(wanted - text.len()));
        write(dir.path(), "lang/ja/scenes/main.ron", &text);
        let loaded = load_pack(dir.path()).expect("the pack loads");
        if over {
            assert_eq!(
                errors(&loaded.lang),
                [("lang/ja/scenes/main.ron", "lang.cap")]
            );
        } else {
            assert_eq!(errors(&loaded.lang), []);
            assert!(loaded.lang.language("ja").is_some());
        }
    }
}

#[test]
fn total_folder_bytes_cap_passes_at_16_mib_and_fails_one_byte_over() {
    for over in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        simple_pack(dir.path());
        let lang_ron = "(format_version: 1, name: \"L\")";
        write(dir.path(), "lang/ja/lang.ron", lang_ron);
        let base = "(say: {}, choices: {})";
        let full = lang::MAX_FILE_BYTES as usize;
        let last = full - lang_ron.len() + usize::from(over);
        for index in 0..16 {
            let size = if index == 15 { last } else { full };
            let mut text = base.to_string();
            text.push_str(&" ".repeat(size - base.len()));
            write(dir.path(), &format!("lang/ja/scenes/s{index}.ron"), &text);
        }
        let loaded = load_pack(dir.path()).expect("the pack loads");
        if over {
            assert_eq!(errors(&loaded.lang), [("lang/ja/", "lang.cap")]);
        } else {
            assert_eq!(errors(&loaded.lang), []);
            assert!(loaded.lang.language("ja").is_some());
        }
    }
}
