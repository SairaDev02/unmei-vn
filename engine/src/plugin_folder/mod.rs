//! One confined reader for a pack's plugin folders, whatever a folder is called
//! (spec §7).
//!
//! A plugin folder is a folder the pack owns. Every path in it is relative, holds
//! no `..` and stays inside it after symlinks are followed, and its files are
//! capped before any rule reads one. Those rules belong to the format rather than
//! to one folder, so a folder is described once — its name, the rule ids it
//! reports and its file-level caps — and one walk, one confinement check and one
//! cap check serve every folder the pack holds. [`Folder`] is that description.

mod caps;
mod children;
mod file;
pub(crate) mod png;
mod source;

pub(crate) use self::children::{child_folders, root};
pub use self::source::{check_relative, extension, DirSource, MemorySource, Source};

use std::borrow::Cow;
use std::io;
use std::path::Path;

use crate::finding::{Finding, Location};

/// The rule ids a folder reports, one per file-level failure of §7. A format's
/// own rules, such as a token table's or a rule set's, are not here: the folder
/// describes only what reading the folder can say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// A file that cannot be read, and a folder that cannot be opened.
    pub file_read: &'static str,
    /// A file that is not UTF-8 or not valid RON.
    pub parse: &'static str,
    /// A `format_version` this build does not read.
    pub version: &'static str,
    /// §7's confinement: a path that would leave the folder.
    pub path_escape: &'static str,
    /// A file-level cap, and the file count the walk stopped at.
    pub cap: &'static str,
}

/// §7's three file-level caps: the folder's count, one file and every file. Each
/// is inclusive, so a file at the cap passes and its next byte fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileCaps {
    /// Files in the folder.
    pub files: usize,
    /// One file in the folder.
    pub file_bytes: u64,
    /// Every file in the folder, together.
    pub total_bytes: u64,
}

/// One plugin folder: the name findings report, the rules it reports and the
/// caps its files obey. Two formats may hold a folder of the same shape at
/// different names without the reader knowing either format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    name: Cow<'static, str>,
    rules: Rules,
    caps: FileCaps,
}

impl Folder {
    pub const fn new(name: &'static str, rules: Rules, caps: FileCaps) -> Folder {
        Folder {
            name: Cow::Borrowed(name),
            rules,
            caps,
        }
    }

    pub fn named(name: impl Into<String>, rules: Rules, caps: FileCaps) -> Folder {
        Folder {
            name: Cow::Owned(name.into()),
            rules,
            caps,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The rules this folder reports.
    pub const fn rules(&self) -> Rules {
        self.rules
    }

    /// The caps this folder's files obey.
    pub const fn caps(&self) -> FileCaps {
        self.caps
    }

    /// Whether the folder lists `path`, which is how a format asks for the file
    /// that says which version the folder is written in. A folder without it
    /// reports `file_read` at the path, and the format reads no further.
    pub fn require(&self, source: &dyn Source, path: &str, findings: &mut Vec<Finding>) -> bool {
        if source.paths().iter().any(|listed| listed == path) {
            return true;
        }
        findings
            .push(self.read_finding(self.display(path), format!("the folder holds no `{path}`")));
        false
    }

    /// The pack-relative name of a file in the folder, or of the folder itself
    /// for the empty path: `ui/surfaces/play.ron`, `ui/`.
    pub fn display(&self, path: &str) -> String {
        format!("{}/{path}", self.name)
    }

    /// Read the folder `pack_root` holds under this folder's name. `None` is a
    /// pack without it, which is not a failure; `Err` holds the findings that
    /// stopped the walk.
    pub fn open(&self, pack_root: &Path) -> Result<Option<DirSource>, Vec<Finding>> {
        let folder = pack_root.join(self.name());
        match std::fs::metadata(&folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(vec![self.read_finding(
                self.display(""),
                format!("cannot read the folder: {error}"),
            )]),
            Ok(_) => DirSource::open(self, &folder).map(Some),
        }
    }

    /// Read one file of the folder as RON, reporting the folder's own
    /// `file_read` and `parse` rules. `what` names the file in those messages.
    pub fn read_ron(
        &self,
        source: &dyn Source,
        path: &str,
        what: &str,
        findings: &mut Vec<Finding>,
    ) -> Option<ron::Value> {
        file::read_ron(self, source, path, what, findings)
    }

    /// Read one file of the folder as UTF-8 text, for the files a format sends
    /// as prose rather than parses, reporting the same two rules.
    pub fn read_text(
        &self,
        source: &dyn Source,
        path: &str,
        what: &str,
        findings: &mut Vec<Finding>,
    ) -> Option<String> {
        file::read_text(self, source, path, what, findings)
    }

    /// Judge a plugin file's `format_version` before the rest of its shape: a
    /// version this build does not read reports at `format_version` whatever
    /// fields the file adds, and a file whose version cannot be read reports
    /// the folder's `parse` rule. Returns whether this build reads the version.
    pub(crate) fn reads_version(
        &self,
        value: &ron::Value,
        file: &str,
        expected: u32,
        findings: &mut Vec<Finding>,
    ) -> bool {
        let version = match file::format_version(value) {
            Ok(version) => version,
            Err(reason) => {
                findings
                    .push(self.parse_finding(file.to_string(), format!("invalid RON: {reason}")));
                return false;
            }
        };
        if version == expected {
            return true;
        }
        findings.push(Finding::new(
            file,
            Location::Field("format_version".to_string()),
            self.rules.version,
            format!("format_version is {version}; this build reads version {expected}"),
        ));
        false
    }

    /// §7's confinement over a source that did not already guarantee it at the
    /// filesystem, so a memory source's file list obeys the same rule.
    pub fn check_paths(&self, source: &dyn Source) -> Vec<Finding> {
        source::check_paths(self, source)
    }

    /// Judge the three file-level caps in the order §7 lists them, calling
    /// `per_file` for each file the caps accepted. A format's own per-file rule
    /// runs there so it never opens a file the caps rejected.
    pub fn check_caps(
        &self,
        source: &dyn Source,
        findings: &mut Vec<Finding>,
        per_file: impl FnMut(&dyn Source, &str, &mut Vec<Finding>),
    ) {
        caps::check(self, source, findings, per_file);
    }

    pub(super) fn read_finding(&self, file: String, message: impl Into<String>) -> Finding {
        Finding::new(file, Location::File, self.rules.file_read, message)
    }

    pub(super) fn parse_finding(&self, file: String, message: impl Into<String>) -> Finding {
        Finding::new(file, Location::File, self.rules.parse, message)
    }

    pub(super) fn escape_finding(&self, file: String, message: impl Into<String>) -> Finding {
        Finding::new(file, Location::File, self.rules.path_escape, message)
    }

    pub(super) fn cap_finding(&self, file: String, message: impl Into<String>) -> Finding {
        Finding::new(file, Location::File, self.rules.cap, message)
    }
}
