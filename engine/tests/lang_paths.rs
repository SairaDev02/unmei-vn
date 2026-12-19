use std::fs;
use std::io;
use std::path::Path;

use unmei_engine::finding::Severity;
use unmei_engine::lang::{self, LangOutcome, MemorySource};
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

fn symlink_file(target: &Path, link: &Path) -> io::Result<()> {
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

fn symlink_dir(target: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, link)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link);
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

#[test]
fn dot_dot_and_absolute_source_paths_escape_before_any_read() {
    for (path, shown) in [
        ("../escape/lang.ron", "lang/../escape/lang.ron"),
        ("ja/../../escape/lang.ron", "lang/ja/../../escape/lang.ron"),
        ("/abs/lang.ron", "lang//abs/lang.ron"),
        ("ja\\lang.ron", "lang/ja\\lang.ron"),
    ] {
        let source = MemorySource::from_text(
            &lang::FOLDER,
            &[
                (path, "(format_version: 1, name: \"Escape\")"),
                ("ja/lang.ron", "(format_version: 1, name: \"L\")"),
            ],
        );
        let outcome = lang::load_from(&source, None);
        assert_eq!(
            errors(&outcome),
            [(shown, "lang.path.escape")],
            "{path}: {:?}",
            outcome.findings()
        );
        assert!(outcome.languages().unwrap().is_empty());
    }
}

#[test]
fn a_symlink_out_of_a_language_folder_escapes_before_reading_its_target() {
    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    write(
        dir.path(),
        "lang/ja/lang.ron",
        "(format_version: 1, name: \"L\")",
    );
    let bait = dir.path().join("outside-bait.ron");
    fs::write(&bait, "(this is not valid ron").unwrap();
    let link = dir.path().join("lang/ja/scenes/main.ron");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    if let Err(error) = symlink_file(&bait, &link) {
        eprintln!("skipped: the platform refused a symlink: {error}");
        return;
    }
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(
        errors(&loaded.lang),
        [("lang/ja/scenes/main.ron", "lang.path.escape")]
    );
    assert!(loaded.lang.language("ja").is_none());
}

#[test]
fn a_lang_folder_symlink_out_of_the_pack_escapes() {
    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    let outside = tempfile::tempdir().unwrap();
    write(
        outside.path(),
        "ja/lang.ron",
        "(format_version: 1, name: \"Outside\")",
    );
    let link = dir.path().join("lang");
    if let Err(error) = symlink_dir(outside.path(), &link) {
        eprintln!("skipped: the platform refused a symlink: {error}");
        return;
    }
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(errors(&loaded.lang), [("lang/", "lang.path.escape")]);
    assert!(loaded.lang.languages().unwrap().is_empty());
}

#[test]
fn a_tag_folder_symlink_out_of_lang_escapes() {
    let dir = tempfile::tempdir().unwrap();
    simple_pack(dir.path());
    let outside = tempfile::tempdir().unwrap();
    write(
        outside.path(),
        "lang.ron",
        "(format_version: 1, name: \"Outside\")",
    );
    fs::create_dir_all(dir.path().join("lang")).unwrap();
    let link = dir.path().join("lang/ja");
    if let Err(error) = symlink_dir(outside.path(), &link) {
        eprintln!("skipped: the platform refused a symlink: {error}");
        return;
    }
    let loaded = load_pack(dir.path()).expect("the pack loads");
    assert_eq!(errors(&loaded.lang), [("lang/ja/", "lang.path.escape")]);
    assert!(loaded.lang.languages().unwrap().is_empty());
}
