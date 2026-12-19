//! The contents page's Backlog section, drawn from the contents surface's
//! `backlog.entries` list, its entry slots and its copy keys. The history is
//! source-keyed state; [`crate::backlog::render_entry`] supplies the words.

use bevy::prelude::*;
use bevy::text::{LineBreak, TextLayout};
use bevy::ui::ScrollPosition;
use bevy::ui_widgets::ScrollArea;

use super::super::render::tree::{self, Bind, Rendered, Surface, Words};
use crate::backlog::{self, BacklogBody, BacklogEntryItem, BacklogState, RenderedEntry};
use crate::menu::{MenuAction, MenuState, MenuView};
use crate::Runtime;

const ENTRIES: &str = "backlog.entries";
const LEDGER: &str = "contents.ledger";

pub(crate) fn mount(
    commands: &mut Commands,
    surface: &Surface,
    bound: &Rendered,
    menu: &MenuState,
    runtime: &Runtime,
    backlog: Option<&BacklogState>,
) {
    let Some(body) = bound.lists.get(ENTRIES).copied() else {
        return;
    };
    if menu.view != MenuView::Backlog {
        commands
            .entity(body)
            .entry::<Node>()
            .and_modify(|mut node| node.display = Display::None);
        return;
    }
    if let Some(ledger) = bound.lists.get(LEDGER).copied() {
        commands
            .entity(ledger)
            .entry::<Node>()
            .and_modify(|mut node| node.display = Display::None);
    }
    let entries = backlog.map(BacklogState::entries).unwrap_or(&[]);
    if entries.is_empty() {
        if let Some(holder) = tree::slot_holder(bound, "backlog.empty") {
            for box_entity in holder.boxes {
                commands
                    .entity(box_entity)
                    .entry::<Node>()
                    .and_modify(|mut node| {
                        node.flex_grow = 1.0;
                        node.min_height = Val::Px(0.0);
                    });
            }
        }
        commands
            .entity(body)
            .entry::<Node>()
            .and_modify(|mut node| node.display = Display::None);
        return;
    }
    commands
        .entity(body)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.height = Val::Auto;
            node.flex_grow = 1.0;
            node.min_height = Val::Px(0.0);
            node.overflow = Overflow::scroll_y();
            node.align_items = AlignItems::Start;
        });
    commands.entity(body).insert((
        BacklogBody { anchored: false },
        ScrollArea,
        ScrollPosition(Vec2::new(0.0, f32::MAX)),
    ));
    let Some(item) = bound.items.get(ENTRIES).cloned() else {
        return;
    };
    let look = surface.look;
    let active = look.active_language();
    let catalog = look.catalog();
    let pack = runtime.runner.pack();
    commands.entity(body).with_children(|list| {
        for (index, entry) in entries.iter().enumerate() {
            let rendered = match catalog {
                Some(catalog) => backlog::render_entry_in(entry, catalog, active, pack),
                None => backlog::render_entry(entry),
            };
            let bind = EntryBind { rendered };
            let drawn = surface.spawn_item(&item.node, list, &bind, None, item.opacity);
            if let Some(root) = drawn.root {
                list.commands()
                    .entity(root)
                    .insert(BacklogEntryItem { index });
            }
            for entity in drawn.slots.values() {
                list.commands().entity(*entity).insert(TextLayout {
                    linebreak: LineBreak::WordOrCharacter,
                    ..default()
                });
            }
        }
    });
}

struct EntryBind {
    rendered: RenderedEntry,
}

impl Bind for EntryBind {
    fn words(&self, name: &str) -> Option<Words> {
        match (&self.rendered, name) {
            (
                RenderedEntry::Say {
                    speaker: Some(speaker),
                    ..
                },
                "backlog.entry.speaker",
            ) => Some(Words::text(speaker.clone())),
            (RenderedEntry::Say { prose, .. }, "backlog.entry.prose") => {
                Some(Words::text(prose.clone()))
            }
            (RenderedEntry::Choice { text }, "backlog.entry.choice") => {
                Some(Words::with("backlog.choice", &[("text", text)]))
            }
            (RenderedEntry::Decision { npc }, "backlog.entry.decision") => {
                Some(Words::with("backlog.decided", &[("npc", npc)]))
            }
            _ => None,
        }
    }

    fn shows(&self, name: &str) -> bool {
        match name {
            "backlog.entry.speaker" => matches!(
                &self.rendered,
                RenderedEntry::Say {
                    speaker: Some(_),
                    ..
                }
            ),
            "backlog.entry.prose" => matches!(&self.rendered, RenderedEntry::Say { .. }),
            "backlog.entry.choice" => matches!(&self.rendered, RenderedEntry::Choice { .. }),
            "backlog.entry.decision" => matches!(&self.rendered, RenderedEntry::Decision { .. }),
            _ => true,
        }
    }

    fn action(&self, _name: &str) -> Option<MenuAction> {
        None
    }
}
