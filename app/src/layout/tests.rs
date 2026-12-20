//! The boot's half of §9: a launch judges the states it builds, through the same
//! code the check uses, and only when the pack brings a look of its own.

use std::path::{Path, PathBuf};

use super::snapshot::Named;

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

/// The one-time legacy save the picker's state needs beside the pack, in the
/// engine's own format (Keiko spec §4.2).
const LEGACY_SAVE: &str = "(
    version: 1,
    state: {},
    scene_id: \"first_meeting\",
    pc: 0,
    wait: None,
    staging: (background: None, sprites: {}, bgm: None),
)";

/// The Text speed row keeps its label clear of its track in both Settings
/// doors under every built-in copy table: the label column holds its width and
/// the label wraps inside it, so a longer translation reaches no column after
/// its own (issue #370).
#[test]
fn the_text_speed_label_clears_the_track_in_every_built_in_copy_table() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("demo-pack");
    copy_dir(&demo_pack(), &root);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("reference-plugin"),
        &root.join("ui"),
    );
    for (tag, name) in [("ja", "日本語"), ("zh-Hans", "简体中文"), ("es", "Español")] {
        let lang = root.join("lang").join(tag);
        std::fs::create_dir_all(&lang).unwrap();
        std::fs::write(
            lang.join("lang.ron"),
            format!("(format_version: 1, name: \"{name}\")\n"),
        )
        .unwrap();
    }
    let loaded = unmei_engine::load_pack(&root).expect("the demo pack loads");
    let catalog = std::sync::Arc::new(crate::language::LanguageCatalog {
        source: loaded.pack.manifest.language.clone(),
        languages: loaded.lang.languages().cloned().unwrap_or_default(),
        plugin_copy: loaded
            .plugin
            .plugin()
            .map(|plugin| plugin.manifest.copy.clone())
            .unwrap_or_default(),
    });
    for tag in [None, Some("ja"), Some("zh-Hans"), Some("es")] {
        let builtin = tag.unwrap_or("en-US");
        let wanted = unmei_engine::copy::builtin_text(builtin, "settings.control.text-speed")
            .expect("the copy table names the Text speed label");
        let fixtures: Vec<_> = crate::states::slate(
            &loaded.pack,
            &crate::states::Plan {
                language: tag.map(str::to_string),
                catalog: Some(catalog.clone()),
                ..Default::default()
            },
        )
        .into_iter()
        .filter(|fixture| {
            matches!(
                fixture.name.as_str(),
                "title-settings" | "contents-settings"
            )
        })
        .collect();
        assert_eq!(
            fixtures.len(),
            2,
            "{builtin}: both Settings doors are planned"
        );
        let (_, surfaces) = super::states::judge_states(&root, &loaded.pack, fixtures);
        let doors: Vec<&super::snapshot::LaidOut> = surfaces
            .iter()
            .filter(|surface| surface.surface == "settings")
            .collect();
        assert_eq!(
            doors.len(),
            2,
            "{builtin}: both Settings doors are laid out"
        );
        for door in doors {
            let control = door
                .named
                .iter()
                .find(|(id, _, kind)| id == "settings.text-speed" && *kind == Named::Control)
                .map(|(_, at, _)| *at)
                .unwrap_or_else(|| panic!("{builtin}: the Text speed control is drawn"));
            let row = door.nodes[control]
                .parent
                .expect("the control sits in its row");
            let mut columns: Vec<usize> = door
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, node)| node.parent == Some(row))
                .map(|(at, _)| at)
                .collect();
            columns.sort_unstable();
            assert!(columns.len() >= 3, "{builtin}: the row holds its columns");
            let track = &door.nodes[columns[columns.len() - 2]];
            let (_, label) = door
                .nodes
                .iter()
                .enumerate()
                .find(|(_, node)| node.text.as_ref().is_some_and(|text| text.words == wanted))
                .unwrap_or_else(|| panic!("{builtin}: the row draws `{wanted}`"));
            let overlap = label.rect.intersect(track.rect);
            assert!(
                overlap.width() <= 0.0 || overlap.height() <= 0.0,
                "{builtin}: the label {:?} runs under the track {:?}",
                label.rect,
                track.rect
            );
            assert!(
                door.nodes[row].rect.contains(label.rect.min)
                    && door.nodes[row].rect.contains(label.rect.max),
                "{builtin}: the label {:?} leaves its row {:?}",
                label.rect,
                door.nodes[row].rect
            );
        }
    }
}

/// Every tree the player draws is judged, and passes: §12's whole slate laid out
/// with the reference `ui/` lent to a demo pack, and with a one-time legacy save
/// beside it so the picker's state is reachable, reaches nine of the ten surface
/// ids and reports no rule error. The tenth — `title-settings` — is the one file
/// no state mounts: the title's door draws the `settings` tree inside its own
/// 720px panel (Default look §3), so the door's own surface file is a contract
/// the player never spawns. A look that only passes on the surfaces a demo
/// playthrough happens to draw is not what "the reference plugin passes every
/// rule" means (ui-plugin spec §13, rule 22).
#[test]
fn every_reference_tree_is_judged_and_passes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("demo-pack");
    copy_dir(&demo_pack(), &root);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("reference-plugin"),
        &root.join("ui"),
    );
    std::fs::write(dir.path().join("demo-pack.save.ron"), LEGACY_SAVE).expect("the legacy save");

    let loaded = unmei_engine::load_pack(&root).expect("the demo pack loads");
    let fixtures = crate::states::slate(&loaded.pack, &crate::states::Plan::default());
    let (findings, surfaces) = super::states::judge_states(&root, &loaded.pack, fixtures);

    let judged: std::collections::BTreeSet<&str> = surfaces
        .iter()
        .map(|surface| surface.surface.as_str())
        .collect();
    let unjudged: Vec<&str> = unmei_engine::ui::SURFACE_IDS
        .iter()
        .copied()
        .filter(|surface| !judged.contains(surface))
        .collect();
    assert_eq!(
        unjudged,
        ["title-settings"],
        "judged: {judged:?}\n{findings:#?}"
    );
    let errors: Vec<&unmei_engine::Finding> = findings
        .iter()
        .filter(|finding| finding.severity == unmei_engine::finding::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{findings:#?}");
}
