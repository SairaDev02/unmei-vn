//! The shared plugin-folder reader, pinned to a pack's `author/` folder: the
//! name findings report, the `author.*` rules it reports and §7's caps for this
//! format.
//!
//! The walk, the confinement checks and the caps live in
//! [`crate::plugin_folder`], so `author/` is one description rather than one
//! reader.

use crate::plugin_folder;

pub use crate::plugin_folder::Source;

/// A profile a caller holds in memory: an embedded profile and every test
/// fixture that is not a folder.
pub struct MemorySource(plugin_folder::MemorySource);

impl MemorySource {
    /// Sort the file list, so a source's paths read the same in every run.
    pub fn new(files: Vec<(String, Vec<u8>)>) -> Self {
        MemorySource(plugin_folder::MemorySource::new(&super::FOLDER, files))
    }

    /// The text form, for a profile written in a test.
    pub fn from_text(files: &[(&str, &str)]) -> Self {
        MemorySource(plugin_folder::MemorySource::from_text(
            &super::FOLDER,
            files,
        ))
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
