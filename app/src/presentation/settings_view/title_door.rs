//! The title door's Settings view: the pack backdrop behind a bounded,
//! top-anchored panel holding the shared body.

use bevy::prelude::*;

use super::super::assets::AssetWatch;
use super::super::overlay::confirm_dialog;
use super::super::style::{TextFaces, FAINT, PANEL_BG};
use super::super::title::{
    spawn_title_backdrop, title_gradient, veil_gradient, TITLE_SETTINGS_WIDTH,
};
use super::super::MenuRoot;
use super::groups::{settings_body, settings_scroll};
use crate::credentials::CredentialsState;
use crate::menu::MenuState;
use crate::settings::SettingsState;
use crate::Runtime;
use unmei_engine::copy;

/// The title door's Settings view: the body the plugin's `settings` tree draws,
/// inside a top-anchored panel, with `← Back to title` and no rail, Resume or
/// `Exit to title`. It keeps the title's backdrop, and Default look §3's veil
/// stands over it — the same stops the `title` tree authors. The panel and the
/// body's scroll host stay the player's: the format has no panel and no scroll.
#[allow(clippy::too_many_arguments)]
pub(in crate::presentation) fn build_title_settings(
    commands: &mut Commands,
    faces: &TextFaces,
    menu: &MenuState,
    runtime: &Runtime,
    settings: Option<&SettingsState>,
    credentials: Option<&CredentialsState>,
    asset_server: Option<&AssetServer>,
    watch: Option<&mut AssetWatch>,
    look: Option<&super::super::render::UiLook>,
) {
    let backdrop = runtime.runner.pack().manifest.title_backdrop.clone();
    let back = look
        .map(|look| look.copy("settings.back.title").to_string())
        .unwrap_or_else(|| copy::text("settings.back.title").to_string());
    commands
        .spawn((
            MenuRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: UiRect::top(Val::Px(52.0)),
                ..default()
            },
            title_gradient(),
        ))
        .with_children(|root| {
            // The same pack backdrop stands behind Settings opened from the
            // title (`docs/title-and-menu.md` § Title layout §5).
            spawn_title_backdrop(root, backdrop.as_deref(), asset_server, watch);
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                veil_gradient(),
            ));
            root.spawn((
                Node {
                    width: Val::Px(TITLE_SETTINGS_WIDTH),
                    max_width: Val::Percent(100.0),
                    // The panel is bounded to the root's content box, so its
                    // inner viewport is real and the panel never runs past the
                    // window edge (`docs/title-and-menu.md` § Title layout §5,
                    // `### Validation`).
                    max_height: Val::Percent(100.0),
                    min_height: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(20.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor::all(FAINT),
            ))
            .with_children(|panel| {
                // The tree's own split is the viewport: the box holding the
                // heading and the groups scrolls, and the back control beside it
                // stays on screen at any scroll position.
                let Some(rendered) =
                    settings_body(panel, look, faces, menu, settings, credentials, &back)
                else {
                    return;
                };
                settings_scroll(&mut panel.commands(), &rendered);
            });

            if let Some(confirm) = menu.confirm {
                confirm_dialog(root, look, faces, confirm, credentials, runtime);
            }
        });
}
