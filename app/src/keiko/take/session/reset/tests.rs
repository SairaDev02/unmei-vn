//! The reset's lists cover a whole player start (#329): every resource type
//! and every entity kind that outlives the reset is reset, despawned or kept
//! on purpose, so a case's result cannot depend on the cases before it.
//!
//! Names come from Bevy's `debug` feature, which `app/Cargo.toml` turns on for
//! tests only; without it Bevy reports every type under one placeholder.

use std::path::Path;

use bevy::ecs::resource::IsResource;
use bevy::prelude::*;
use unmei_engine::keiko::{parse_case, Case};
use unmei_engine::{load_pack, Pack};

use super::super::{Session, TakeRequest};
use super::{despawn_state_entities, EntityFate, Fate, Names, Rule, ENTITY_KINDS, RESOURCES};

/// Reaches every surface a case can: settings, the gallery, play with a
/// choice, the overlay, the timeline, the Monitor, a save and a confirmed
/// load. A rendered take adds a click and a frame.
const TOUR: &str = "keiko 1
dev
decide ace.greet fallback
setting play.text_speed 0

activate title.settings
expect surface settings
press Escape
expect surface title
activate title.gallery
expect surface gallery
press Escape
expect surface title
new-game
expect surface play
advance
advance
pick \"Stay silent\"
save 1
menu
expect surface play
menu
activate overlay.timeline
expect surface timeline
press Escape
press Escape
expect surface play
press F3
expect monitor open
press Escape
expect monitor closed
load 1
activate confirm.yes
expect surface play
";

fn request<'a>(
    case: &'a Case,
    pack: &'a Pack,
    root: &'a Path,
    layout: bool,
    draw: bool,
) -> TakeRequest<'a> {
    TakeRequest {
        case,
        case_file: "tests/tour.keiko".to_string(),
        original_pack: root,
        pack,
        take_index: 1,
        keep: false,
        live: None,
        frames: None,
        draw,
        reference_look: false,
        layout,
        sample: None,
        stage_background: None,
        stage_positions: None,
    }
}

fn covers(rule: &Rule, name: &str) -> bool {
    match rule.names {
        Names::Type(of) => of() == name,
        Names::Path(paths) => paths.contains(&name),
        Names::Under(prefixes) => {
            !name.contains("unmei") && prefixes.iter().any(|prefix| name.starts_with(prefix))
        }
    }
}

fn unlisted_resources(world: &World) -> Vec<String> {
    let mut names: Vec<String> = world
        .iter_resources()
        .map(|(info, _)| info.name().to_string())
        .collect();
    for (id, data) in world.storages().non_sends.iter() {
        if data.is_present() {
            if let Some(info) = world.components().get_info(id) {
                names.push(info.name().to_string());
            }
        }
    }
    names.retain(|name| !RESOURCES.iter().any(|rule| covers(rule, name)));
    names.sort();
    names.dedup();
    names
}

fn kept(entity: &EntityRef) -> bool {
    ENTITY_KINDS
        .iter()
        .any(|kind| matches!(kind.fate, EntityFate::Keep(_)) && (kind.matches)(entity))
}

/// Runs the reset's entity step, then describes each survivor no kept kind
/// covers by its component types.
fn unlisted_entities(world: &mut World) -> Vec<String> {
    despawn_state_entities(world);
    let mut kinds: Vec<String> = world
        .iter_entities()
        .filter(|entity| !entity.contains::<IsResource>() && !kept(entity))
        .map(|entity| {
            let mut components: Vec<String> = entity
                .archetype()
                .components()
                .iter()
                .filter_map(|id| world.components().get_info(*id))
                .map(|info| info.name().to_string())
                .collect();
            components.sort();
            components.join(", ")
        })
        .collect();
    kinds.sort();
    kinds.dedup();
    kinds
}

/// Plays the tour in one player start and returns what the reset's lists miss.
fn tour(mut session: Session, layout: bool, draw: bool) -> (Vec<String>, Vec<String>) {
    let dir = crate::tests::temp_pack();
    let root = dir.path().join("pack");
    let pack = load_pack(&root).expect("the demo pack loads").pack;
    let text = if draw {
        format!("{TOUR}click play.menu\nframe end\n")
    } else {
        TOUR.to_string()
    };
    let case = parse_case("tests/tour.keiko", &text).expect("the tour parses");
    let result = session.run(request(&case, &pack, &root, layout, draw));
    assert!(result.outcome.is_ok(), "the tour: {:?}", result.outcome);
    let live = session
        .apps
        .values_mut()
        .next()
        .expect("the tour's player start");
    assert_eq!(live.rendered, draw, "the tour ran in the mode it asked for");
    let world = live.app.world_mut();
    (unlisted_resources(world), unlisted_entities(world))
}

#[test]
fn every_resource_and_entity_kind_in_a_player_start_is_listed() {
    let rendered = crate::keiko::render::available();
    for (mode, layout, draw) in [
        ("plain", false, false),
        ("layout", true, false),
        ("rendered", false, true),
    ] {
        if draw && !rendered {
            continue;
        }
        let (resources, entities) = tour(Session::new(), layout, draw);
        assert!(
            resources.is_empty() && entities.is_empty(),
            "a {mode} player start holds state the reset does not list; add each to \
             `RESOURCES` or `ENTITY_KINDS` in `session/reset.rs`, reset or kept with a \
             reason.\nresources: {resources:#?}\nentity kinds: {entities:#?}"
        );
    }
}

#[derive(Resource)]
struct StrayResource;

#[derive(Component)]
struct StrayComponent;

#[test]
fn the_check_names_an_unlisted_resource_and_entity_kind() {
    let session = Session::with_setup(|app| {
        app.insert_resource(StrayResource);
        app.world_mut().spawn(StrayComponent);
    });
    let (resources, entities) = tour(session, false, false);
    assert_eq!(resources, [std::any::type_name::<StrayResource>()]);
    assert_eq!(entities, [std::any::type_name::<StrayComponent>()]);
}

#[test]
fn every_kept_row_gives_a_one_line_reason() {
    let reasons = RESOURCES
        .iter()
        .filter_map(|rule| match rule.fate {
            Fate::Keep(why) => Some(why),
            Fate::Act(_) => None,
        })
        .chain(ENTITY_KINDS.iter().filter_map(|kind| match kind.fate {
            EntityFate::Keep(why) => Some(why),
            EntityFate::Despawn => None,
        }));
    for why in reasons {
        assert!(
            !why.trim().is_empty() && !why.contains('\n'),
            "a kept row's reason is one line: {why:?}"
        );
    }
}
