//! The boot's half of §9: a launch judges the states it builds, through the same
//! code the check uses, and only when the pack brings a look of its own.

use std::path::{Path, PathBuf};

fn demo_pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/demo-pack")
        .canonicalize()
        .expect("the demo pack exists")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// A pack without a look of its own draws the reference plugin, whose own test
/// proves it passes, so a launch judges nothing and pays nothing.
#[test]
fn a_pack_without_a_look_is_not_judged_at_boot() {
    assert_eq!(super::boot_findings(&demo_pack()), []);
}

/// With the reference plugin's own `ui/` beside it, a launch reaches the title
/// twice and finds nothing to report: the look passes every layout rule.
#[test]
fn the_reference_look_reaches_the_title_and_passes() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("demo-pack");
    copy_dir(&demo_pack(), &pack);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("reference-plugin"),
        &pack.join("ui"),
    );
    let findings = super::boot_findings(&pack);
    let errors: Vec<&unmei_engine::Finding> = findings
        .iter()
        .filter(|finding| finding.severity == unmei_engine::finding::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{findings:#?}");
}
