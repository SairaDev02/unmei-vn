//! Idle-frame zero-churn ECS gates for spec #391 INV-06 and ticket #395.

use super::*;
use crate::composition::{layout_camera, schedule_app};
use crate::menu::{MenuFocus, MenuState, MenuView};
use crate::presentation::render::UiLook;
use crate::presentation::settings_view::{SettingsLabel, SettingsLabelKind};
use crate::presentation::title::TitleBackdropImage;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PrimaryWindow, WindowResolution};
use std::path::Path;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct FrameChurn {
    pub(super) text: usize,
    pub(super) node: usize,
    pub(super) overlay_node: usize,
    pub(super) drawer_node: usize,
    pub(super) image_fit_node: usize,
    pub(super) visibility: usize,
    pub(super) ui_look: bool,
    pub(super) text_color: usize,
    pub(super) background_color: usize,
    pub(super) border_color: usize,
}

#[derive(Resource, Default)]
struct FrameChurnState(FrameChurn);

fn subtree(
    roots: impl Iterator<Item = Entity>,
    children: &Query<&Children>,
) -> std::collections::HashSet<Entity> {
    let mut seen = std::collections::HashSet::new();
    let mut stack: Vec<Entity> = roots.collect();
    while let Some(entity) = stack.pop() {
        if seen.insert(entity) {
            if let Ok(list) = children.get(entity) {
                stack.extend(list.iter());
            }
        }
    }
    seen
}

#[allow(
    clippy::too_many_arguments,
    reason = "one probe reads every component category the idle-frame invariant names"
)]
fn count_frame_churn(
    texts: Query<(), Changed<Text>>,
    nodes: Query<Entity, Changed<Node>>,
    image_fits: Query<
        (),
        (
            Changed<Node>,
            With<crate::presentation::render::tree::UiImageFit>,
        ),
    >,
    visibilities: Query<(), Changed<Visibility>>,
    text_colors: Query<(), Changed<TextColor>>,
    backgrounds: Query<(), Changed<BackgroundColor>>,
    borders: Query<(), Changed<BorderColor>>,
    menus: Query<Entity, With<crate::presentation::MenuRoot>>,
    drawers: Query<Entity, With<crate::drawer::MonitorRoot>>,
    children: Query<&Children>,
    look: Option<Res<UiLook>>,
    mut state: ResMut<FrameChurnState>,
) {
    let overlay = subtree(menus.iter(), &children);
    let drawer = subtree(drawers.iter(), &children);
    let global_nodes = nodes.iter().count();
    let overlay_nodes = nodes
        .iter()
        .filter(|entity| overlay.contains(entity))
        .count();
    let drawer_nodes = nodes
        .iter()
        .filter(|entity| drawer.contains(entity))
        .count();
    state.0 = FrameChurn {
        text: texts.iter().count(),
        node: global_nodes,
        overlay_node: overlay_nodes,
        drawer_node: drawer_nodes,
        image_fit_node: image_fits.iter().count(),
        visibility: visibilities.iter().count(),
        ui_look: look.is_some_and(|look| look.is_changed()),
        text_color: text_colors.iter().count(),
        background_color: backgrounds.iter().count(),
        border_color: borders.iter().count(),
    };
}

pub(super) fn record_frame_churn(app: &mut App) {
    app.init_resource::<FrameChurnState>();
    app.add_systems(Last, count_frame_churn);
}

pub(super) fn frame_churn(app: &App) -> FrameChurn {
    app.world().resource::<FrameChurnState>().0
}

pub(super) fn idle_frames(app: &mut App, frames: usize) -> Vec<FrameChurn> {
    (0..frames)
        .map(|_| {
            app.update();
            frame_churn(app)
        })
        .collect()
}

pub(super) fn assert_zero_component_churn(surface: &str, frames: &[FrameChurn]) {
    assert!(!frames.is_empty(), "{surface} must measure idle frames");
    for (index, churn) in frames.iter().enumerate() {
        assert_eq!(
            churn.text, 0,
            "{surface} idle frame {index} changed Text: {churn:?}"
        );
        assert_eq!(
            churn.node, 0,
            "{surface} idle frame {index} changed Node: {churn:?}"
        );
        assert_eq!(
            churn.visibility, 0,
            "{surface} idle frame {index} changed Visibility: {churn:?}"
        );
        assert!(
            !churn.ui_look,
            "{surface} idle frame {index} changed UiLook: {churn:?}"
        );
    }
}

pub(super) fn schedule_app_for(pack_root: PathBuf) -> App {
    let mut app = schedule_app(RuntimeConfig::new(pack_root, None).with_dev_mode(true));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        16,
    )));
    record_frame_churn(&mut app);
    app.update();
    app
}

fn schedule_layout_app_for(pack_root: PathBuf) -> App {
    let mut app = schedule_app(RuntimeConfig::new(pack_root, None).with_dev_mode(true));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        16,
    )));
    layout_camera(&mut app);
    record_frame_churn(&mut app);
    app.update();
    app
}

pub(super) fn tap_key_message(app: &mut App, key: KeyCode) {
    press_key(app, key);
    app.update();
    release_key(app, key);
    app.update();
}

pub(super) fn press_key_message(app: &mut App, key: KeyCode) {
    press_key(app, key);
    app.update();
}

pub(super) fn release_key_message(app: &mut App, key: KeyCode) {
    release_key(app, key);
    app.update();
}

pub(super) fn enter_play_by_key(app: &mut App) {
    app.world_mut().resource_mut::<MenuState>().focus = MenuFocus::TitleNewGame;
    tap_key_message(app, KeyCode::Enter);
    assert!(!menu(app).open, "Enter on New Game enters play");
}

pub(super) fn open_settings_by_key(app: &mut App) {
    if !menu(app).open {
        tap_key_message(app, KeyCode::Escape);
    }
    assert!(menu(app).open, "Escape opens the overlay");
    app.world_mut().resource_mut::<MenuState>().focus = MenuFocus::SettingsButton;
    tap_key_message(app, KeyCode::Enter);
    assert_eq!(
        menu(app).view,
        MenuView::Settings,
        "Enter on Settings opens the Settings view"
    );
}

pub(super) fn play_prose(app: &App) -> String {
    app.world()
        .resource::<crate::presentation::play::PlayFrame>()
        .prose()
        .unwrap_or_default()
        .to_string()
}

pub(super) fn play_text_strings(app: &App) -> Vec<String> {
    let Some(root) = app
        .world()
        .resource::<crate::presentation::play::PlayFrame>()
        .root()
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = app.world().get::<Text>(entity) {
            out.push(text.0.clone());
        }
        if let Some(children) = app.world().get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    out
}

pub(super) fn key_row_text(app: &App) -> Option<String> {
    app.world().iter_entities().find_map(|entity| {
        entity.get::<crate::presentation::settings_view::KeyRowText>()?;
        entity.get::<Text>().map(|text| text.0.clone())
    })
}

pub(super) fn settings_label_text(app: &App, kind: SettingsLabelKind) -> Option<String> {
    app.world().iter_entities().find_map(|entity| {
        let label = entity.get::<SettingsLabel>()?;
        (label.kind == kind)
            .then(|| entity.get::<Text>().map(|text| text.0.clone()))
            .flatten()
    })
}

pub(super) fn title_backdrop_entity(app: &App) -> Option<Entity> {
    app.world()
        .iter_entities()
        .find_map(|entity| entity.get::<TitleBackdropImage>().map(|_| entity.id()))
}

pub(super) fn update_window_resolution(app: &mut App, width: u32, height: u32) {
    let mut query = app
        .world_mut()
        .query_filtered::<&mut Window, With<PrimaryWindow>>();
    let mut window = query
        .single_mut(app.world_mut())
        .expect("the primary window");
    window.resolution = WindowResolution::new(width, height);
}

pub(super) fn write_churn_plugin(pack: &Path) {
    let ui = pack.join("ui");
    std::fs::create_dir_all(ui.join("art")).unwrap();
    std::fs::create_dir_all(ui.join("surfaces")).unwrap();
    let mut mark = image::RgbaImage::new(2, 2);
    mark.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
    mark.save(ui.join("art/mark.png")).unwrap();
    std::fs::write(
        ui.join("plugin.ron"),
        r#"(
    format_version: 1,
    name: "Idle fixture",
    images: [ (file: "art/mark.png") ],
)
"#,
    )
    .unwrap();
    std::fs::write(
        ui.join("tokens.ron"),
        r#"(
    colors: { "ink": (r: 0.9, g: 0.9, b: 0.9, a: 1.0) },
    typography: {
        "own": (face: "IBM Plex Sans", weight: 400, size_px: 16.0, line_height_px: 20.0),
    },
)
"#,
    )
    .unwrap();
    std::fs::write(
        ui.join("surfaces/play.ron"),
        r#"(
    kind: "box",
    direction: "column",
    width: "fill",
    height: "fill",
    children: [
        (kind: "box", width: 8.0, height: 8.0,
            fill: "{colors.ink}",
            border: (width: 1.0, color: "{colors.ink}"),
            loop: (period_ms: 1000, easing: "linear",
                keyframes: [ (opacity: 1.0), (opacity: 0.5), (opacity: 1.0) ])),
        (kind: "glyph", glyph: "❧", typography: "{typography.own}", fill: "{colors.ink}",
            transform: (x: 5.0, rotation_deg: 2.0),
            loop: (period_ms: 1000, easing: "linear",
                keyframes: [ (opacity: 1.0), (opacity: 0.5), (opacity: 1.0) ])),
        (kind: "image", file: "art/mark.png", fit: "cover", width: 4.0, height: 4.0),
        (kind: "image", file: "art/mark.png", fit: "contain", width: 4.0, height: 4.0),
        (kind: "slot", slot: "prose", typography: "{typography.own}", color: "{colors.ink}"),
        (kind: "slot", slot: "advance-marker"),
        (kind: "slot", slot: "deciding-marker"),
        (kind: "list", list: "choices", item: (kind: "box", children: [
            (kind: "slot", slot: "choice.number", typography: "{typography.own}", color: "{colors.ink}"),
            (kind: "slot", slot: "choice.text", typography: "{typography.own}", color: "{colors.ink}"),
            (kind: "slot", slot: "play.choice.1", position: "absolute", width: "fill", height: "fill"),
        ])),
        (kind: "slot", slot: "quick-row"),
        (kind: "slot", slot: "play.save", typography: "{typography.own}", color: "{colors.ink}"),
        (kind: "slot", slot: "play.load", typography: "{typography.own}", color: "{colors.ink}"),
        (kind: "slot", slot: "play.auto", typography: "{typography.own}", color: "{colors.ink}"),
        (kind: "slot", slot: "play.skip", typography: "{typography.own}", color: "{colors.ink}"),
        (kind: "slot", slot: "play.log", typography: "{typography.own}", color: "{colors.ink}"),
        (kind: "slot", slot: "play.menu", typography: "{typography.own}", color: "{colors.ink}"),
    ],
)
"#,
    )
    .unwrap();
}

#[test]
fn play_idle_frames_have_zero_text_node_visibility_and_look_churn() {
    let pack = temp_pack();
    let mut app = schedule_app_for(pack.path().join("pack"));
    enter_play_by_key(&mut app);
    set_text_speed(&mut app, 0.0);
    for _ in 0..3 {
        app.update();
    }
    let parked = say_parts(&app);
    assert_eq!(
        play_prose(&app),
        parked.1,
        "the parked line draws fully revealed"
    );
    assert!(
        play_text_strings(&app).contains(&parked.1),
        "the play frame slot carries the revealed prose"
    );
    let frames = idle_frames(&mut app, 3);
    assert_zero_component_churn("play", &frames);
}

#[test]
fn title_idle_frames_have_zero_backdrop_title_and_look_churn() {
    let mut app = title_asset_app(None);
    record_frame_churn(&mut app);
    pump_until_watch_drains(&mut app);
    let backdrop = title_backdrop_entity(&app).expect("the declared backdrop draws");
    assert!(
        app.world().get::<Node>(backdrop).is_some(),
        "the backdrop has a layout node"
    );
    for _ in 0..2 {
        app.update();
    }
    let frames = idle_frames(&mut app, 3);
    assert_zero_component_churn("title", &frames);
}

#[test]
fn settings_overlay_idle_frames_have_zero_component_and_look_churn() {
    let pack = temp_pack();
    let mut app = schedule_app_for(pack.path().join("pack"));
    enter_play_by_key(&mut app);
    open_settings_by_key(&mut app);
    assert!(
        app.world().iter_entities().any(|entity| entity
            .get::<crate::presentation::settings_view::KeyPlaceholder>()
            .is_some()),
        "the Settings key row placeholder is built"
    );
    for _ in 0..3 {
        app.update();
    }
    let frames = idle_frames(&mut app, 3);
    for (index, churn) in frames.iter().enumerate() {
        assert_eq!(
            churn.text, 0,
            "settings idle frame {index} changed Text: {churn:?}"
        );
        assert_eq!(
            churn.overlay_node, 0,
            "settings idle frame {index} changed overlay Node: {churn:?}"
        );
        assert_eq!(
            churn.visibility, 0,
            "settings idle frame {index} changed Visibility: {churn:?}"
        );
        assert!(
            !churn.ui_look,
            "settings idle frame {index} changed UiLook: {churn:?}"
        );
    }
}

#[test]
fn monitor_drawer_idle_frames_have_zero_node_status_and_look_churn() {
    let pack = temp_pack();
    let mut app = schedule_app_for(pack.path().join("pack"));
    tap_key_message(&mut app, KeyCode::F3);
    assert!(drawer_open(&app), "F3 opens the Monitor drawer");
    for _ in 0..3 {
        app.update();
    }
    assert!(
        app.world()
            .iter_entities()
            .any(|entity| entity.get::<MonitorStatusText>().is_some()),
        "the drawer status line is built"
    );
    let frames = idle_frames(&mut app, 3);
    for (index, churn) in frames.iter().enumerate() {
        assert_eq!(
            churn.text, 0,
            "monitor drawer idle frame {index} changed Text: {churn:?}"
        );
        assert_eq!(
            churn.drawer_node, 0,
            "monitor drawer idle frame {index} changed drawer Node: {churn:?}"
        );
        assert_eq!(
            churn.visibility, 0,
            "monitor drawer idle frame {index} changed Visibility: {churn:?}"
        );
        assert!(
            !churn.ui_look,
            "monitor drawer idle frame {index} changed UiLook: {churn:?}"
        );
    }
}

#[test]
fn image_fit_idle_frames_have_zero_node_churn() {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    write_churn_plugin(&root);
    let mut app = schedule_layout_app_for(root);
    enter_play_by_key(&mut app);
    set_text_speed(&mut app, 0.0);
    for _ in 0..3 {
        app.update();
    }
    let fitted = app
        .world_mut()
        .query::<(&crate::presentation::render::tree::UiImageFit, &ChildOf)>()
        .iter(app.world())
        .count();
    assert_eq!(fitted, 2, "the cover and contain images carry UiImageFit");
    let frames = idle_frames(&mut app, 3);
    for (index, churn) in frames.iter().enumerate() {
        assert_eq!(
            churn.image_fit_node, 0,
            "image fit idle frame {index} changed image fit Node: {churn:?}"
        );
    }
}

#[test]
fn reduce_motion_idle_frames_have_zero_motion_color_writes() {
    let pack = temp_pack();
    let root = pack.path().join("pack");
    write_churn_plugin(&root);
    let mut app = schedule_layout_app_for(root);
    enter_play_by_key(&mut app);
    set_text_speed(&mut app, 0.0);
    for _ in 0..2 {
        app.update();
    }
    app.world_mut()
        .resource_mut::<SettingsState>()
        .toggle_reduce_motion();
    assert!(app.world().resource::<SettingsState>().reduce_motion());
    for _ in 0..2 {
        app.update();
    }
    let frames = idle_frames(&mut app, 3);
    for (index, churn) in frames.iter().enumerate() {
        assert_eq!(
            churn.text_color, 0,
            "reduce_motion idle frame {index} wrote TextColor: {churn:?}"
        );
        assert_eq!(
            churn.background_color, 0,
            "reduce_motion idle frame {index} wrote BackgroundColor: {churn:?}"
        );
        assert_eq!(
            churn.border_color, 0,
            "reduce_motion idle frame {index} wrote BorderColor: {churn:?}"
        );
    }
    let glyph = text_entity(&app, "❧");
    assert_eq!(
        app.world()
            .get::<TextColor>(glyph)
            .map(|tone| tone.0.alpha()),
        Some(1.0),
        "the looped glyph rests at its first keyframe"
    );
    let boxed = app
        .world()
        .iter_entities()
        .find_map(|entity| {
            let fill = entity.get::<BackgroundColor>()?;
            let edge = entity.get::<bevy::ui::BorderColor>()?;
            (fill.0.alpha() > 0.0 && edge.top.alpha() > 0.0).then_some(entity.id())
        })
        .expect("the looped box is painted");
    assert_eq!(
        app.world()
            .get::<BackgroundColor>(boxed)
            .map(|fill| fill.0.alpha()),
        Some(1.0),
        "the looped box's fill rests at its first keyframe"
    );
    assert_eq!(
        app.world()
            .get::<bevy::ui::BorderColor>(boxed)
            .map(|edge| edge.top.alpha()),
        Some(1.0),
        "the looped box's border rests at its first keyframe"
    );
}
