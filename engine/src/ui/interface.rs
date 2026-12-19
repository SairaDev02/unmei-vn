//! The per-surface interface tables: what each surface requires, what it also
//! allows, and which copy keys it may show (spec §5).
//!
//! A table is the surface's contract with a plugin: the engine's content and
//! controls appear as named slots, so a tree that places a name the surface does
//! not have is a mistake and not a restyling. The tables hold names only. The
//! text behind a copy key and its placeholders are [`crate::copy`]'s, and the
//! node a name refers to is [`super::node`]'s.
//!
//! Two names are not engine content: [`super::ORNAMENT_SLOTS`] carry the
//! plugin's own marker nodes, which is why a loop is allowed inside them
//! (spec §6).
//!
//! Every table below is the reference the format page documents, and the page is
//! checked against these tables, so a slot added here is a slot the page must
//! list.

/// One surface's list: the slot the list fills and what one item's template
/// places.
///
/// A list's `slot` is also one of its surface's required slots, because the
/// engine fills that slot with the list's items.
#[derive(Clone, Copy, Debug)]
pub struct ListSpec {
    /// The list's slot, such as `title.rows`.
    pub slot: &'static str,
    /// The item slots every item places.
    pub item_slots: &'static [&'static str],
    /// The item slots an item may also place.
    pub optional_item_slots: &'static [&'static str],
    /// The controls one item places, one row each: the engine shows the row's
    /// own control and lays every control out in the item template. An entry
    /// ending in `.<n>` is an indexed family (`gallery.card.<n>`); the template
    /// places one member and the engine numbers it per item.
    pub item_controls: &'static [&'static str],
}

/// One surface's interface (spec §5).
#[derive(Clone, Copy, Debug)]
pub struct SurfaceSpec {
    /// The surface id, which is also one of [`super::SURFACE_IDS`].
    pub id: &'static str,
    /// The slots a tree must place, engine content and lists alike.
    pub slots: &'static [&'static str],
    /// The slots a tree may also place.
    pub optional_slots: &'static [&'static str],
    /// The controls a tree must place, named by Keiko control id. A control a
    /// placed list carries in its item template counts as placed.
    pub controls: &'static [&'static str],
    /// The controls a tree must place only when the plugin blips: a `speakers`
    /// entry of the same plugin's `tokens.ron` sets `blip` (sounds and speaker
    /// style spec §7). A plugin that blips nothing may leave them out.
    pub blip_controls: &'static [&'static str],
    /// The controls a tree must place only when the pack has a `lang/` folder.
    pub lang_controls: &'static [&'static str],
    /// The surface's lists, each also one of [`Self::slots`].
    pub lists: &'static [ListSpec],
    /// The copy keys a `text` node on this surface may name.
    pub copy_keys: &'static [&'static str],
}

const TITLE_ROWS: ListSpec = ListSpec {
    slot: "title.rows",
    item_slots: &["title.row.label"],
    optional_item_slots: &["title.row.reason"],
    item_controls: &[
        "title.continue",
        "title.new-game",
        "title.settings",
        "title.gallery",
        "title.quit",
    ],
};

/// The Settings body's three audio rows, which the title door draws too.
const AUDIO_ROWS: ListSpec = ListSpec {
    slot: "settings.audio-rows",
    item_slots: &["settings.audio.label", "settings.audio.value"],
    optional_item_slots: &[],
    item_controls: &["settings.master", "settings.music", "settings.sfx"],
};

/// The play frame's options, in script order: one control per option, numbered
/// by the list (`play.choice.<n>`), so an option takes focus like a menu control
/// and Keiko names it.
const CHOICES: ListSpec = ListSpec {
    slot: "choices",
    item_slots: &["choice.number", "choice.text"],
    optional_item_slots: &[],
    item_controls: &["play.choice.<n>"],
};

const CONTENTS_SECTIONS: ListSpec = ListSpec {
    slot: "contents.sections",
    item_slots: &["contents.section.label"],
    optional_item_slots: &[],
    item_controls: &[
        "overlay.save-tab",
        "overlay.load-tab",
        "contents.section.backlog",
        "overlay.timeline",
        "overlay.gallery",
        "overlay.settings",
    ],
};

const BACKLOG_ENTRIES: ListSpec = ListSpec {
    slot: "backlog.entries",
    item_slots: &[
        "backlog.entry.speaker",
        "backlog.entry.prose",
        "backlog.entry.choice",
        "backlog.entry.decision",
    ],
    optional_item_slots: &[],
    item_controls: &[],
};

/// The ledger's rows: the three manual slots, the autosave and the legacy entry
/// the engine appends in save mode.
const CONTENTS_LEDGER: ListSpec = ListSpec {
    slot: "contents.ledger",
    item_slots: &[
        "contents.ledger.label",
        "contents.ledger.detail",
        "contents.ledger.saved-at",
        "contents.ledger.action",
    ],
    optional_item_slots: &["contents.ledger.kind", "contents.ledger.status"],
    item_controls: &[
        "overlay.slot.1",
        "overlay.slot.2",
        "overlay.slot.3",
        "overlay.slot.autosave",
        "overlay.legacy",
    ],
};

const GALLERY_CARDS: ListSpec = ListSpec {
    slot: "gallery.cards",
    item_slots: &["gallery.card.label", "gallery.card.art"],
    optional_item_slots: &[],
    item_controls: &["gallery.card.<n>"],
};

/// The still view's one entry, browsed left and right.
const STILL_ENTRY: ListSpec = ListSpec {
    slot: "still.entry",
    item_slots: &["still.label", "still.art"],
    optional_item_slots: &[],
    item_controls: &[],
};

const TIMELINE_CARDS: ListSpec = ListSpec {
    slot: "timeline.cards",
    item_slots: &["timeline.card.label"],
    optional_item_slots: &[],
    item_controls: &["timeline.card.<n>"],
};

const LEGACY_TARGETS: ListSpec = ListSpec {
    slot: "legacy.targets",
    item_slots: &["legacy.target.label", "legacy.target.detail"],
    optional_item_slots: &[],
    item_controls: &["legacy.target.1", "legacy.target.2", "legacy.target.3"],
};

/// The Settings body plus its back control. Both doors draw the way out
/// (`← Back to slots` from the contents page, `← Back to title` from the
/// title), so the surface that lays the body out can reach it.
const SETTINGS_CONTROLS: &[&str] = &[
    "settings.back",
    "settings.master",
    "settings.music",
    "settings.sfx",
    "settings.mute",
    "settings.reset-audio",
    "settings.text-speed",
    "settings.auto",
    "settings.fullscreen",
    "settings.reduce-motion",
    "settings.reset-play",
    "settings.key",
    "settings.copy-path",
    "settings.clear-key",
];

/// The one control a Settings tree draws only when the plugin blips (sounds and
/// speaker style spec §7). Both doors draw the shared body, so both surfaces
/// require it under the same condition.
const SETTINGS_BLIP_CONTROLS: &[&str] = &["settings.voice-blips"];

/// The Language control a Settings tree draws only when the pack has a `lang/`
/// folder. Both Settings doors draw the shared body, so both require it then.
const SETTINGS_LANG_CONTROLS: &[&str] = &["settings.language"];

/// The Settings body's words. The `title-settings` door draws that body, so both
/// surfaces may show them; `settings.back.title` is the door's own label.
const SETTINGS_KEYS: &[&str] = &[
    "settings.heading",
    "settings.group.audio",
    "settings.group.play",
    "settings.group.decisions",
    "settings.control.master",
    "settings.control.music",
    "settings.control.sfx",
    "settings.control.mute",
    "settings.voice-blips",
    "settings.control.reset-audio",
    "settings.control.text-speed",
    "settings.control.language",
    "settings.language.partial",
    "settings.control.auto",
    "settings.control.fullscreen",
    "settings.control.reduce-motion",
    "settings.control.reset-play",
    "settings.control.copy-path",
    "settings.control.copy-path.copied",
    "settings.control.clear-key",
    "settings.value.on",
    "settings.value.off",
    "settings.key.not-set",
    "settings.key.set",
    "settings.key.set-unchecked",
    "settings.key.checking",
    "settings.key.invalid-shape",
    "settings.key.invalid-rejected",
    "settings.key.invalid-openrouter",
    "settings.key.from-environment",
    "settings.key.from-environment-openrouter",
    "settings.key.env-note",
    "settings.key.placeholder",
    "settings.key.path",
    "settings.back.slots",
    "settings.back.title",
    "settings.text-speed.instant",
    "settings.text-speed.fast",
    "settings.text-speed.normal",
    "settings.text-speed.slow",
    "settings.text-speed.slowest",
];

/// The ten surfaces of format version 1, in the order the surface trees are
/// listed. A surface with no tree keeps the reference plugin's, so a table is a
/// set of rules for the tree a plugin writes and not a demand that it write one.
pub const SURFACES: &[SurfaceSpec] = &[
    SurfaceSpec {
        id: "title",
        slots: &["pack.name", "title.continue-reason", "title.rows"],
        optional_slots: &["title.tagline", "title.backdrop"],
        controls: &[
            "title.continue",
            "title.new-game",
            "title.settings",
            "title.gallery",
            "title.quit",
        ],
        blip_controls: &[],
        lang_controls: &[],
        lists: &[TITLE_ROWS],
        copy_keys: &[
            "title.row.continue",
            "title.row.new-game",
            "title.row.settings",
            "title.row.gallery",
            "title.row.quit",
            "title.legend",
            "title.continue.empty",
            "title.continue.autosave",
        ],
    },
    SurfaceSpec {
        id: "title-settings",
        slots: &[
            "pack.name",
            "title.backdrop",
            "settings.audio-rows",
            "settings.key-state",
            "settings.key-path",
        ],
        optional_slots: &["settings.key-placeholder", "settings.copy-path-label"],
        controls: SETTINGS_CONTROLS,
        blip_controls: SETTINGS_BLIP_CONTROLS,
        lang_controls: SETTINGS_LANG_CONTROLS,
        lists: &[AUDIO_ROWS],
        copy_keys: SETTINGS_KEYS,
    },
    SurfaceSpec {
        id: "play",
        slots: &[
            "prose",
            "advance-marker",
            "deciding-marker",
            "choices",
            "quick-row",
        ],
        optional_slots: &["speaker", "deciding", "scene-end"],
        controls: &[
            "play.save",
            "play.load",
            "play.auto",
            "play.skip",
            "play.log",
            "play.menu",
        ],
        blip_controls: &[],
        lang_controls: &[],
        lists: &[CHOICES],
        copy_keys: &[
            "play.quick.save",
            "play.quick.load",
            "play.quick.auto",
            "play.quick.skip",
            "play.quick.log",
            "play.quick.menu",
            "play.deciding",
            "play.end-of-scene",
        ],
    },
    SurfaceSpec {
        id: "contents",
        slots: &["contents.sections", "contents.ledger", "backlog.entries"],
        optional_slots: &[
            "pack.name",
            "contents.scene",
            "backlog.empty",
            "backlog.legend",
        ],
        controls: &[
            "overlay.resume",
            "overlay.exit-to-title",
            "overlay.save-tab",
            "overlay.load-tab",
            "contents.section.backlog",
            "overlay.timeline",
            "overlay.gallery",
            "overlay.settings",
        ],
        blip_controls: &[],
        lang_controls: &[],
        lists: &[CONTENTS_SECTIONS, CONTENTS_LEDGER, BACKLOG_ENTRIES],
        copy_keys: &[
            "contents.label",
            "contents.heading.save",
            "contents.heading.load",
            "contents.rail.scene",
            "contents.rail.resume",
            "contents.rail.exit-to-title",
            "contents.tab.save",
            "contents.tab.load",
            "contents.tab.backlog",
            "contents.tab.timeline",
            "contents.tab.gallery",
            "contents.tab.settings",
            "contents.card.legacy-import",
            "contents.slot.1",
            "contents.slot.2",
            "contents.slot.3",
            "contents.slot.autosave",
            "contents.slot.manual",
            "contents.slot.kind.manual",
            "contents.slot.kind.autosave",
            "contents.slot.status.empty",
            "contents.slot.status.ok",
            "contents.slot.status.unreadable",
            "contents.slot.none",
            "contents.slot.saved-at.none",
            "contents.action.save-here",
            "contents.action.overwrite",
            "contents.action.load",
            "contents.action.load-only",
            "backlog.heading",
            "backlog.choice",
            "backlog.decided",
            "backlog.empty",
            "backlog.legend",
        ],
    },
    SurfaceSpec {
        id: "settings",
        slots: &[
            "settings.heading",
            "settings.audio-rows",
            "settings.key-state",
            "settings.key-path",
        ],
        optional_slots: &["settings.key-placeholder", "settings.copy-path-label"],
        controls: SETTINGS_CONTROLS,
        blip_controls: SETTINGS_BLIP_CONTROLS,
        lang_controls: SETTINGS_LANG_CONTROLS,
        lists: &[AUDIO_ROWS],
        copy_keys: SETTINGS_KEYS,
    },
    SurfaceSpec {
        id: "gallery",
        slots: &["gallery.cards"],
        optional_slots: &["gallery.empty"],
        controls: &[],
        blip_controls: &[],
        lang_controls: &[],
        lists: &[GALLERY_CARDS],
        copy_keys: &[
            "gallery.heading",
            "gallery.empty",
            "gallery.legend",
            "gallery.back.slots",
            "gallery.back.title",
        ],
    },
    SurfaceSpec {
        id: "still",
        slots: &["still.entry"],
        optional_slots: &[],
        controls: &[],
        blip_controls: &[],
        lang_controls: &[],
        lists: &[STILL_ENTRY],
        copy_keys: &["still.legend"],
    },
    SurfaceSpec {
        id: "timeline",
        slots: &["timeline.cards", "timeline.explanation"],
        optional_slots: &["timeline.empty"],
        controls: &[],
        blip_controls: &[],
        lang_controls: &[],
        lists: &[TIMELINE_CARDS],
        copy_keys: &[
            "timeline.heading",
            "timeline.back",
            "timeline.explanation",
            "timeline.empty",
            "timeline.locked",
            "timeline.legend",
        ],
    },
    SurfaceSpec {
        id: "legacy-picker",
        slots: &["legacy.heading", "legacy.targets"],
        optional_slots: &[],
        controls: &["legacy.cancel"],
        blip_controls: &[],
        lang_controls: &[],
        lists: &[LEGACY_TARGETS],
        copy_keys: &[
            "legacy-picker.heading",
            "legacy-picker.prompt",
            "legacy-picker.cancel",
            "legacy-picker.target.overwrite",
        ],
    },
    SurfaceSpec {
        id: "confirm",
        slots: &[
            "confirm.prompt",
            "confirm.accept-label",
            "confirm.yes",
            "confirm.no",
        ],
        optional_slots: &["confirm.detail"],
        controls: &["confirm.yes", "confirm.no"],
        blip_controls: &[],
        lang_controls: &[],
        lists: &[],
        copy_keys: &[
            "confirm.overwrite.title",
            "confirm.overwrite.prompt",
            "confirm.load.title",
            "confirm.load.prompt",
            "confirm.reset-audio.title",
            "confirm.reset-audio.prompt",
            "confirm.reset-play.title",
            "confirm.reset-play.prompt",
            "confirm.new-game.title",
            "confirm.new-game.prompt",
            "confirm.quit.title",
            "confirm.quit.prompt",
            "confirm.exit-to-title.title",
            "confirm.exit-to-title.prompt",
            "confirm.clear-key.title",
            "confirm.clear-key.prompt",
            "confirm.clear-key.none",
            "confirm.timeline-jump.title",
            "confirm.timeline-jump.detail",
            "confirm.button.yes",
            "confirm.button.start",
            "confirm.button.quit",
            "confirm.button.exit",
            "confirm.button.jump",
            "confirm.button.cancel",
        ],
    },
];

/// The table for the surface `id` names.
pub fn surface(id: &str) -> Option<&'static SurfaceSpec> {
    SURFACES.iter().find(|spec| spec.id == id)
}

pub use super::text_names::shows_text;
