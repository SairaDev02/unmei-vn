//! The pack's UI plugin: the `ui/` folder, the manifest it holds and the
//! folder-level rules that decide whether a player reads it (UI plugin spec §2,
//! §7, §8).
//!
//! The module is Bevy-free, and every source reaches the rules through one
//! function, [`load_from`]: the check, the boot, the embedded reference plugin
//! and the export therefore accept exactly the same plugins (R24). Everything a
//! plugin's files must satisfy becomes a [`Finding`] in its own outcome and
//! never a reason for [`crate::load_pack`] to fail, because the pack still
//! plays (R14).
//!
//! The passes run in one order — the paths a source lists, the folder's caps,
//! the manifest and its copy overrides, the tokens, the fonts, the images and the
//! interface sounds, then each surface tree and its interface, then the face and
//! tone its text shows — and each pass ends the plugin when it found an error, so
//! a folder that breaks a cap is never read on, a token table that failed is
//! never resolved in a tree and a font that no file carries never reaches the
//! renderer. A tree's loops are judged by §6 while its surface parses it, which
//! is where the tree and the surface id meet; its slots are judged against the
//! surface's table once every tree has parsed, because a table speaks about a
//! whole tree.

mod caps;
mod fonts;
mod images;
mod interface;
mod manifest;
mod motion;
mod node;
mod overrides;
mod paint;
mod slots;
mod sounds;
mod source;
mod speakers;
mod style;
mod surface;
mod text;
mod text_names;
mod tokens;

use std::collections::BTreeMap;
use std::path::Path;

use crate::finding::{rules, sort_findings, Finding, Severity};
use crate::plugin_folder::{FileCaps, Folder, Rules};

pub use self::caps::{
    MAX_COPY_CHARS, MAX_DEPTH, MAX_FILES, MAX_FILE_BYTES, MAX_IMAGE_SIDE, MAX_NODES, MAX_SPEAKERS,
    MAX_TOTAL_BYTES,
};
pub use self::fonts::{embedded, EmbeddedFace, EMBEDDED_FACES};
pub use self::interface::{shows_text, surface, ListSpec, SurfaceSpec, SURFACES};
pub use self::manifest::{FontDecl, ImageDecl, Manifest, Numbering, TextSpeed, FORMAT_VERSION};
pub use self::motion::{Motion, MIN_PERIOD_MS};
pub use self::node::{
    BoxNode, ControlStates, Fit, GlyphNode, ImageNode, ListNode, Node, NodeKind, SlotNode,
    TextNode, MAX_GLYPH_CHARS,
};
pub use self::paint::{
    Border, Center, Fill, GradientStop, Paint, Radius, Shadow, StateOverrides, Transform,
};
pub use self::sounds::EVENTS;
pub use self::source::{DirSource, Source};
pub use self::speakers::{speaker_findings, SpeakerStyle};
pub use self::style::{
    AlignItems, Component, Dimension, Direction, JustifyContent, Offsets, Padding, Position, Style,
    TextStyle,
};
pub use self::surface::{ORNAMENT_SLOTS, SURFACE_IDS};
pub use self::tokens::{Color, Tokens, Typography};
pub use crate::motion::{Easing, Keyframe, MAX_FLASHES_PER_SECOND};
pub use crate::plugin_folder::MemorySource;

/// The folder a plugin lives in, relative to the pack root: its name, the rules
/// it reports and the file-level caps of §7.
pub const FOLDER: Folder = Folder::new(
    "ui",
    Rules {
        file_read: rules::UI_FILE_READ,
        parse: rules::UI_PARSE,
        version: rules::UI_VERSION,
        path_escape: rules::UI_PATH_ESCAPE,
        cap: rules::UI_CAP,
    },
    FileCaps {
        files: caps::MAX_FILES,
        file_bytes: caps::MAX_FILE_BYTES,
        total_bytes: caps::MAX_TOTAL_BYTES,
    },
);

/// A plugin that passed every static rule: the manifest this build reads, its
/// resolved tokens and the surface trees it restyles. A surface the plugin has
/// no tree for keeps the reference plugin's, so the map is the plugin's own
/// restyling and not a complete set of ten.
#[derive(Clone, Debug, PartialEq)]
pub struct UiPlugin {
    pub manifest: Manifest,
    pub tokens: Tokens,
    pub surfaces: BTreeMap<String, Node>,
    /// The warnings the static rules reported. This plugin loaded, so every
    /// finding here is a warning: an error stops one (sounds and speaker style
    /// spec §10).
    pub warnings: Vec<Finding>,
}

/// What a pack's `ui/` folder gives the player (spec §8): no folder at all, a
/// plugin this build reads, or the findings that stopped it. A failure is the
/// plugin's alone; the pack still plays.
///
/// A loaded plugin owns its manifest, resolved tokens and trees, which makes it
/// the large variant. The outcome lives once per pack rather than in a
/// collection, so boxing it would add an indirection to every read and change
/// the shape ticket #105 published.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum PluginOutcome {
    /// The pack has no `ui/` folder, which is not a failure.
    Absent,
    /// The plugin passed every static rule.
    Loaded(UiPlugin),
    /// The plugin's findings, in the order the check reports them.
    Failed(Vec<Finding>),
}

impl PluginOutcome {
    /// The plugin's findings, in the order the check reports them: none when the
    /// pack has no plugin, a loaded plugin's warnings, and every finding of one
    /// that stopped. A plugin error fails the look and a warning never does (UI
    /// plugin spec §8; sounds and speaker style spec §10).
    pub fn findings(&self) -> &[Finding] {
        match self {
            PluginOutcome::Absent => &[],
            PluginOutcome::Loaded(plugin) => &plugin.warnings,
            PluginOutcome::Failed(findings) => findings,
        }
    }

    /// The plugin the player renders from, when it loaded.
    pub fn plugin(&self) -> Option<&UiPlugin> {
        match self {
            PluginOutcome::Loaded(plugin) => Some(plugin),
            PluginOutcome::Absent | PluginOutcome::Failed(_) => None,
        }
    }

    fn failed(mut findings: Vec<Finding>) -> Self {
        sort_findings(&mut findings);
        PluginOutcome::Failed(findings)
    }
}

/// Read the plugin in `pack_root`'s `ui/` folder (spec §2). The pack's
/// `lang/` folder presence decides whether `settings.language` is required.
pub fn load(pack_root: &Path) -> PluginOutcome {
    let has_lang = pack_root.join(crate::lang::FOLDER.name()).is_dir();
    match FOLDER.open(pack_root) {
        Ok(Some(source)) => load_from_with(&source, has_lang),
        Ok(None) => PluginOutcome::Absent,
        Err(findings) => PluginOutcome::failed(findings),
    }
}

/// Run every static plugin rule over one source (spec §8, R24).
pub fn load_from(source: &dyn Source) -> PluginOutcome {
    load_from_with(source, false)
}

/// [`load_from`] with the pack facts the interface rules need: `has_lang` is
/// whether the pack has a `lang/` folder, which makes `settings.language`
/// required on both Settings surfaces (language-pack spec §6).
pub fn load_from_with(source: &dyn Source, has_lang: bool) -> PluginOutcome {
    // §7's confinement comes first: a path is checked before any file it names
    // is opened, and a source still holding one that leaves the folder stops
    // here.
    let findings = FOLDER.check_paths(source);
    if stops(&findings) {
        return PluginOutcome::failed(findings);
    }

    let mut findings = Vec::new();
    let headers = caps::check(source, &mut findings);
    // The passes after this one open files, and a folder over a cap is exactly
    // what the caps say not to open, so its content shapes no finding.
    if stops(&findings) {
        return PluginOutcome::failed(findings);
    }

    let Some(manifest) = manifest::check(source, &mut findings) else {
        return PluginOutcome::failed(findings);
    };
    if stops(&findings) {
        return PluginOutcome::failed(findings);
    }

    // An override is judged as soon as its manifest is read: no other file
    // decides whether a key or its placeholders are the table's.
    overrides::check(&manifest, &mut findings);
    if stops(&findings) {
        return PluginOutcome::failed(findings);
    }

    let Some(tokens) = tokens::check(source, &mut findings) else {
        return PluginOutcome::failed(findings);
    };
    if stops(&findings) {
        return PluginOutcome::failed(findings);
    }

    fonts::check(source, &manifest, &tokens, &mut findings);
    images::check(source, &manifest, &headers, &mut findings);
    sounds::check(source, &manifest, &mut findings);
    speakers::check_files(source, &tokens, &mut findings);
    if stops(&findings) {
        return PluginOutcome::failed(findings);
    }

    let Some(surfaces) = surface::check(source, &tokens, &mut findings) else {
        return PluginOutcome::failed(findings);
    };
    if stops(&findings) {
        return PluginOutcome::failed(findings);
    }

    let blips = tokens.speakers.values().any(|style| style.blip.is_some());
    slots::check(&surfaces, blips, has_lang, &mut findings);
    if stops(&findings) {
        return PluginOutcome::failed(findings);
    }
    text::check(&surfaces, &mut findings);
    if stops(&findings) {
        return PluginOutcome::failed(findings);
    }
    sort_findings(&mut findings);
    PluginOutcome::Loaded(UiPlugin {
        manifest,
        tokens,
        surfaces,
        warnings: findings,
    })
}

/// Whether the passes so far found an error. A warning is reported and the plugin
/// is read on, so a style written ahead of its scenes never changes a player's
/// look (sounds and speaker style spec §10).
fn stops(findings: &[Finding]) -> bool {
    findings
        .iter()
        .any(|finding| finding.severity == Severity::Error)
}
