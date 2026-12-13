//! The shared plugin-folder reader, pinned to a pack's `ui/` folder: the name
//! findings report, the `ui.*` rules it reports and §7's caps for this format.
//!
//! The walk, the confinement checks and the caps live in [`crate::plugin_folder`],
//! so `ui/` is one description rather than one reader. Confinement stays a
//! property of the source: no path either source hands a rule names a file
//! outside `ui/`, and a path a plugin writes itself is checked by
//! [`check_relative`] before anything reads it.

use std::path::Path;

use crate::finding::Finding;
use crate::plugin_folder;

use super::FOLDER;

pub use crate::plugin_folder::Source;
pub(super) use crate::plugin_folder::{check_relative, extension};

/// The pack-relative name of a `ui/` file or, for the empty path, of the folder
/// itself: `ui/surfaces/play.ron`, `ui/`.
pub(super) fn display(path: &str) -> String {
    FOLDER.display(path)
}

/// Read one `ui/` file as RON, reporting `ui.file.read` or `ui.parse`.
pub(super) fn read_ron(
    source: &dyn Source,
    path: &str,
    what: &str,
    findings: &mut Vec<Finding>,
) -> Option<ron::Value> {
    FOLDER.read_ron(source, path, what, findings)
}

/// A pack's `ui/` folder, walked once when it opens.
pub struct DirSource(plugin_folder::DirSource);

impl DirSource {
    /// Walk `folder`, checking every entry's confinement before it is listed. A
    /// walk that cannot complete returns its findings, because a partial file
    /// list is not a plugin: no rule runs over one.
    pub fn open(folder: &Path) -> Result<DirSource, Vec<Finding>> {
        plugin_folder::DirSource::open(&FOLDER, folder).map(DirSource)
    }
}

impl Source for DirSource {
    fn paths(&self) -> &[String] {
        self.0.paths()
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        self.0.read(path)
    }

    fn size(&self, path: &str) -> u64 {
        self.0.size(path)
    }

    fn display(&self, path: &str) -> String {
        self.0.display(path)
    }
}

/// A plugin a caller holds in memory: the embedded reference plugin, the
/// export's file list and every test fixture that is not a folder.
pub struct MemorySource(plugin_folder::MemorySource);

impl MemorySource {
    /// Sort the file list, so a source's paths read the same in every run.
    pub fn new(files: Vec<(String, Vec<u8>)>) -> Self {
        MemorySource(plugin_folder::MemorySource::new(&FOLDER, files))
    }

    /// The text form, for the reference plugin's `include_str!` files and for
    /// tests.
    pub fn from_text(files: &[(&str, &str)]) -> Self {
        MemorySource(plugin_folder::MemorySource::from_text(&FOLDER, files))
    }
}

impl Source for MemorySource {
    fn paths(&self) -> &[String] {
        self.0.paths()
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        self.0.read(path)
    }

    fn size(&self, path: &str) -> u64 {
        self.0.size(path)
    }

    fn display(&self, path: &str) -> String {
        self.0.display(path)
    }
}
