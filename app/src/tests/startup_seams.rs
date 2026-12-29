use super::*;

#[test]
fn one_take_session_serves_every_language_slate() {
    use std::cell::Cell;
    thread_local! {
        static BUILDS: Cell<u32> = const { Cell::new(0) };
    }
    fn count_build(_app: &mut App) {
        BUILDS.with(|builds| builds.set(builds.get() + 1));
    }

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("demo-pack");
    copy_dir(&demo_pack_root(), &root);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("reference-plugin"),
        &root.join("ui"),
    );
    let lang = root.join("lang").join("ja");
    std::fs::create_dir_all(&lang).unwrap();
    std::fs::write(
        lang.join("lang.ron"),
        "(format_version: 1, name: \"日本語\")\n",
    )
    .unwrap();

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
    let speakers: Vec<String> = loaded
        .plugin
        .plugin()
        .map(|plugin| plugin.tokens.speakers.keys().cloned().collect())
        .unwrap_or_default();
    let slates: Vec<Vec<crate::states::Fixture>> = [None, Some("ja")]
        .into_iter()
        .map(|language| {
            crate::states::slate(
                &loaded.pack,
                &crate::states::Plan {
                    speakers: speakers.clone(),
                    language: language.map(str::to_string),
                    catalog: Some(catalog.clone()),
                    ..Default::default()
                },
            )
        })
        .collect();
    let plugin = loaded.plugin;

    let mut expected = plugin.findings().to_vec();
    let mut laid = Vec::new();
    for slate in slates.clone() {
        laid.extend(crate::layout::states::judge_states(&root, &loaded.pack, slate).0);
    }
    expected.extend(crate::layout::states::dedupe(laid));

    BUILDS.with(|builds| builds.set(0));
    let actual = crate::keiko::take::with_test_hook(count_build, || {
        crate::layout::plugin_language_findings(&root, &loaded.pack, &plugin, slates)
    });
    assert_eq!(actual, expected);
    assert_eq!(
        BUILDS.with(|builds| builds.get()),
        1,
        "one take session spans every language slate"
    );
}

#[test]
fn a_launch_loads_a_valid_pack_once() {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    let _ = crate::core::take_pack_loads();
    let (failure, loaded) = crate::layout::judge_pack_for_launch(&root);
    assert!(failure.is_none());
    assert!(loaded.is_ok());
    std::fs::write(root.join("pack.ron"), "(").expect("the pack copy is writable");
    let mut app = boot_app_unstarted(root, None);
    app.insert_resource(crate::layout::StartupPack(Some(loaded)));
    app.update();
    assert!(app.world().contains_resource::<Runtime>());
    assert_eq!(crate::core::take_pack_loads(), 1, "one disk load on launch");
}

#[test]
fn a_launch_loads_a_broken_pack_once_and_keeps_its_errors() {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    let manifest = std::fs::read(root.join("pack.ron")).expect("the manifest reads");
    std::fs::write(root.join("pack.ron"), "(").expect("the manifest is writable");
    let _ = crate::core::take_pack_loads();
    let (failure, loaded) = crate::layout::judge_pack_for_launch(&root);
    assert!(failure.is_none());
    let errors = loaded.expect_err("the broken manifest fails to load");
    assert!(!errors.is_empty());
    std::fs::write(root.join("pack.ron"), manifest).expect("the manifest is restored");
    let mut app = boot_app_unstarted(root, None);
    app.insert_resource(crate::layout::StartupPack(Some(Err(errors.clone()))));
    app.insert_resource(crate::failure::TapLog::default());
    app.update();
    assert_eq!(crate::core::take_pack_loads(), 1, "one disk load on launch");
    assert!(app.world().get_resource::<Runtime>().is_none());
    let Some(StartupFailure::Pack {
        errors: reported, ..
    }) = app.world().get_resource::<StartupFailure>()
    else {
        panic!("the broken pack shows the startup failure");
    };
    assert_eq!(reported, &errors);
    let (lines, _) = app.world().resource::<crate::failure::TapLog>().since(0);
    assert!(
        lines
            .iter()
            .any(|line| line.row == crate::failure::FailureRow::PackLoad.number()),
        "row 1 logs once: {lines:?}"
    );
}

#[test]
fn the_embedded_reference_plugin_is_parsed_once_per_process() {
    let first = crate::presentation::render::look::embedded_reference();
    let second = crate::presentation::render::look::embedded_reference();
    assert!(std::sync::Arc::ptr_eq(&first, &second));
}
