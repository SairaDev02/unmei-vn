//! A plugin folder's root and the folders it holds: the checks every walk makes
//! before it lists anything, and the scan a format makes when its entries are
//! folders rather than files (`lang/<tag>/`).

use std::fs;
use std::path::{Path, PathBuf};

use crate::finding::Finding;

use super::Folder;

/// The canonical root of `dir` as `folder`, once it is a directory inside the
/// pack that holds it. A folder that cannot be resolved, is not a directory or
/// resolves outside the pack never reaches a file walk.
pub(crate) fn root(folder: &Folder, dir: &Path) -> Result<PathBuf, Finding> {
    let root = fs::canonicalize(dir).map_err(|error| {
        folder.read_finding(
            folder.display(""),
            format!("cannot open the folder: {error}"),
        )
    })?;
    if !root.is_dir() {
        return Err(folder.read_finding(folder.display(""), "the folder is not a folder"));
    }
    if !inside_pack(dir, &root) {
        return Err(
            folder.escape_finding(folder.display(""), "the folder resolves outside the pack")
        );
    }
    Ok(root)
}

/// Whether the canonical plugin folder lies inside the canonical pack folder,
/// which is its parent by a pack's layout of `<pack>/<folder>/`.
fn inside_pack(folder: &Path, root: &Path) -> bool {
    let pack = match folder.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    // A pack folder that cannot be resolved cannot prove confinement either, so
    // the folder is not opened.
    fs::canonicalize(pack).is_ok_and(|pack| root.starts_with(pack))
}

/// The folders directly inside `dir`, each confined to `root` before it is
/// listed. A link that leaves `root` is the escape the walk refuses, and an
/// entry that is not a folder holds no plugin. What passed goes to the caller,
/// in the order the filesystem listed it.
pub(crate) fn child_folders(
    folder: &Folder,
    root: &Path,
    dir: &Path,
    findings: &mut Vec<Finding>,
) -> Vec<(String, PathBuf)> {
    let mut dirs = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            let file = folder.display("");
            findings.push(folder.read_finding(file, format!("cannot read the folder: {error}")));
            return dirs;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                let file = folder.display("");
                findings.push(folder.read_finding(file, format!("cannot read one entry: {error}")));
                continue;
            }
        };
        let name = match entry.file_name().into_string() {
            Ok(name) => name,
            Err(name) => {
                let file = folder.display("");
                let message = format!("`{}` is not a UTF-8 name", name.to_string_lossy());
                findings.push(folder.read_finding(file, message));
                continue;
            }
        };
        let shown = folder.display(&name);
        let path = entry.path();
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(error) => {
                findings.push(folder.read_finding(shown, format!("cannot read: {error}")));
                continue;
            }
        };
        if kind.is_symlink() {
            match fs::canonicalize(&path) {
                Ok(target) if !target.starts_with(root) => {
                    let shown = if target.is_dir() {
                        folder.display(&format!("{name}/"))
                    } else {
                        shown
                    };
                    findings.push(
                        folder.escape_finding(shown, "a link that resolves outside the folder"),
                    );
                }
                Ok(target) if target.is_dir() => dirs.push((name, path)),
                Ok(_) => findings.push(folder.read_finding(shown, "a non-directory entry")),
                Err(error) => {
                    findings.push(folder.read_finding(shown, format!("cannot read: {error}")));
                }
            }
        } else if kind.is_dir() {
            dirs.push((name, path));
        } else {
            let message = format!("a non-directory entry directly in `{}`", folder.display(""));
            findings.push(folder.read_finding(shown, message));
        }
    }
    dirs
}
