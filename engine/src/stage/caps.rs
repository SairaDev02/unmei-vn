//! Spec §11's caps for the stage plugin: the folder's three file-level values
//! and the ones that count what the folder and its file hold.
//!
//! A cap is an error naming the cap and the value found, and each one is
//! inclusive: a file at 16 MiB passes and its next byte fails. The folder's
//! count and its totals are [`crate::plugin_folder`]'s, which reads the source's
//! sizes, so an oversized folder is rejected without loading its files. Every
//! file in `stage/` other than `stage.ron` is an image, so the folder's per-file
//! pass is where [`super::images`] judges its format and size. The caps that
//! count entries in the fields later tickets add — `npcs`, `backgrounds`,
//! `effects`, `transitions`, `ambients`, `looks`, a track's keyframes and its
//! duration — live here as the format's one cap table, and the passes that
//! parse those fields read them.

use crate::finding::Finding;
use crate::plugin_folder::Source;

use super::file;
use super::images;
use super::FOLDER;

/// Files in the plugin folder.
pub const MAX_FILES: usize = 256;

/// One file in the plugin folder.
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// Every file in the plugin folder, together.
pub const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

/// One side of a shipped image.
pub const MAX_IMAGE_SIDE: u32 = 4096;

/// Entries in the `npcs` map.
pub const MAX_NPC_ENTRIES: usize = 128;

/// Entries in the `backgrounds` map.
pub const MAX_BACKGROUND_ENTRIES: usize = 128;

/// Entries in the `effects` map.
pub const MAX_EFFECT_ENTRIES: usize = 64;

/// Entries in the `transitions` map.
pub const MAX_TRANSITION_ENTRIES: usize = 64;

/// Entries in the `ambients` map.
pub const MAX_AMBIENT_ENTRIES: usize = 64;

/// Entries in the `looks` map.
pub const MAX_LOOK_ENTRIES: usize = 64;

/// Keyframes in one track or loop.
pub const MAX_KEYFRAMES: usize = 64;

/// One track's duration, in milliseconds.
pub const MAX_TRACK_MS: u32 = 10_000;

pub(super) fn check(source: &dyn Source, findings: &mut Vec<Finding>) {
    FOLDER.check_caps(source, findings, |source, path, findings| {
        if path == file::FILE {
            return;
        }
        images::check(source, path, findings);
    });
}
