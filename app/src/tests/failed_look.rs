use super::*;
use crate::failure::{FailureRow, PluginFailure, TapLog};
use crate::layout;
use crate::presentation::render::UiLook;
use unmei_engine::ui::PluginOutcome;

/// A demo pack with a `ui/` whose title places one control off the frame: a
/// valid tree that only the layout rules catch.
fn pack_with_a_look(look: &Path) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("pack");
    copy_dir(&demo_pack_root(), &pack);
    copy_dir(look, &pack.join("ui"));
    (dir, pack)
}

/// The reference plugin's own folder, lent to a copy of the demo pack.
fn reference_look() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("reference-plugin")
}

/// The preview's fixture: the reference plugin with `title.new-game` at x 1300.
fn failed_look() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/preview/failed-look/ui")
}

/// A boot app over `pack`, told the look failed exactly as `main` tells it: one
/// judgement before the app exists feeds both carriers — the config switch the
/// renderer reads and the findings row 27 reports — so the first frame already
/// draws the look in force (spec §10).
fn boot_over(pack: &Path) -> App {
    let failure = layout::judge_pack(pack).expect("the fixture's plugin fails a rule");
    let mut app = boot_app_unstarted_dev(pack.to_path_buf(), None, true);
    app.insert_resource(
        RuntimeConfig::new(pack.to_path_buf(), None)
            .with_dev_mode(true)
            .with_reference_look(true),
    );
    app.insert_resource(failure);
    app.update();
    app.init_resource::<crate::presentation::MenuBuilt>();
    build_menu_ui(&mut app);
    app
}

/// Every surface is the reference look's: the defective plugin is dropped as a
/// whole, never a mix (spec §10). The off-frame control proves it in the drawn
/// tree, not only in the resource.
#[test]
fn a_failed_plugin_draws_the_reference_look_on_every_surface() {
    let (_dir, pack) = pack_with_a_look(&failed_look());
    let app = boot_over(&pack);

    let look = app.world().resource::<UiLook>();
    for surface in [
        "title",
        "play",
        "contents",
        "settings",
        "confirm",
        "timeline",
        "gallery",
        "still",
        "title-settings",
        "legacy-picker",
    ] {
        assert!(
            !look.owned(surface),
            "`{surface}` must not be drawn from the pack's plugin"
        );
    }
    let reference = match unmei_engine::ui::load_from(&crate::reference_plugin::source()) {
        PluginOutcome::Loaded(plugin) => plugin,
        _ => panic!("the embedded reference plugin loads"),
    };
    assert_eq!(
        look.surface("title"),
        reference.surfaces.get("title"),
        "the title is the reference tree"
    );

    let control = app
        .world()
        .iter_entities()
        .find_map(|entity| {
            entity
                .get::<crate::presentation::render::tree::DrawnName>()
                .filter(|drawn| drawn.name == "title.new-game")
                .map(|_| entity.id())
        })
        .expect("the title draws a New Game control");
    let transform = app
        .world()
        .get::<bevy::ui::UiGlobalTransform>(control)
        .expect("the title's New Game is laid out");
    assert!(
        transform.translation.x <= 1280.0,
        "the reference's own x, not the pack's 1300: {}",
        transform.translation
    );
}

/// Row 27's two surfaces: the Notice shows the one sentence, and the funnel's
/// line starts with it and names the rule that dropped the plugin (spec §10).
#[test]
fn a_failed_plugin_shows_the_notice_and_logs_the_rule() {
    let (_dir, pack) = pack_with_a_look(&failed_look());
    let mut app = boot_app_unstarted_dev(pack.clone(), None, true);
    app.insert_resource(TapLog::default());
    let failure = layout::judge_pack(&pack).expect("the fixture's plugin fails a rule");
    app.insert_resource(failure);
    app.update();

    let notice = app.world().resource::<Notice>();
    assert_eq!(
        notice.text.as_deref(),
        Some("This pack's look failed to load. Showing the default look.")
    );
    let (lines, _) = app.world().resource::<TapLog>().since(0);
    let line = lines
        .iter()
        .find(|line| line.row == FailureRow::PluginFailed.number())
        .unwrap_or_else(|| panic!("row 27 logs once: {lines:?}"));
    assert_eq!(line.level, "error");
    assert!(
        line.text
            .starts_with("This pack's look failed to load. Showing the default look."),
        "the log line starts with the Notice's text: {:?}",
        line.text
    );
    assert!(
        line.text.contains("[ui.layout.outside]"),
        "the log names the rule: {:?}",
        line.text
    );
}

/// Rule 25's direction: a plugin the check accepts boots without the Notice —
/// the reference look's own `ui/` passes every rule the boot runs.
#[test]
fn a_plugin_that_passes_the_check_boots_without_the_notice() {
    let (_dir, pack) = pack_with_a_look(&reference_look());
    assert!(
        layout::judge_pack(&pack).is_none(),
        "the reference look passes the boot's rules"
    );
    let mut app = boot_app_unstarted_dev(pack, None, true);
    app.update();
    assert!(
        !app.world().resource::<Notice>().is_showing(),
        "no Notice for a plugin that stands"
    );
}

/// A static failure drops the plugin on the same terms: the boot's judgement is
/// the loader's findings, and the log names `ui.version`.
#[test]
fn a_static_failure_drops_the_plugin_with_its_own_rule() {
    let (_dir, pack) =
        pack_with_a_look(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/check/ui-version/ui"));
    let failure = layout::judge_pack(&pack).expect("format version 2 fails");
    assert!(
        failure.detail().contains("[ui.version]"),
        "{}",
        failure.detail()
    );
    let mut app = boot_app_unstarted_dev(pack.clone(), None, true);
    app.insert_resource(
        RuntimeConfig::new(pack, None)
            .with_dev_mode(true)
            .with_reference_look(true),
    );
    app.insert_resource(failure);
    app.update();
    assert!(!app.world().resource::<UiLook>().owned("title"));
    assert!(app.world().resource::<Notice>().is_showing());
}

/// A pack that brings no `ui/` is not judged and is not dropped: the reference
/// look is what it draws by place, not by failure.
#[test]
fn a_pack_with_no_plugin_is_not_a_failure() {
    assert!(layout::judge_pack(&demo_pack_root()).is_none());
}

/// The boot judges the title states only, which is a subset of the check's
/// slate, so the check can never accept a plugin the boot drops (rule 25).
#[test]
fn the_boot_s_findings_are_a_subset_of_the_check_s() {
    let (_dir, pack) = pack_with_a_look(&failed_look());
    let boot = layout::boot_findings(&pack);
    let loaded = unmei_engine::load_pack(&pack).expect("the fixture loads");
    let all = layout::plugin_findings(
        &pack,
        &loaded.pack,
        &loaded.plugin,
        crate::states::slate(&loaded.pack, &crate::states::Plan::default()),
    );
    assert!(
        !boot.is_empty(),
        "the fixture's title defect is a boot finding"
    );
    for finding in &boot {
        assert!(
            all.iter().any(|other| other == finding),
            "the check reports every boot finding: {finding:?}"
        );
    }
    assert!(
        PluginFailure::of(all).is_some(),
        "the check's list fails the plugin too"
    );
}
