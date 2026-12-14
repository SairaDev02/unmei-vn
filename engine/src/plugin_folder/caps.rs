//! Spec §7's file-level caps: the folder's count, one file and every file.
//!
//! A cap is an error naming the cap and the value found, and each one is
//! inclusive: a file at the cap passes and its next byte fails. The folder's
//! count and its totals come from the source's sizes, so an oversized folder is
//! rejected without loading its files. A format's own per-file rule runs through
//! `per_file`, where the caps see each file, so it never opens one they rejected.

use crate::finding::Finding;

use super::{Folder, Source};

pub(super) fn check(
    folder: &Folder,
    source: &dyn Source,
    findings: &mut Vec<Finding>,
    mut per_file: impl FnMut(&dyn Source, &str, &mut Vec<Finding>),
) {
    let caps = folder.caps();
    let paths = source.paths();
    let name = folder.display("");
    if paths.len() > caps.files {
        findings.push(folder.cap_finding(
            name.clone(),
            format!(
                "the folder `{name}` holds {} files; the cap is {}",
                paths.len(),
                caps.files
            ),
        ));
    }

    let mut total = 0;
    for path in paths {
        let size = source.size(path);
        if size > caps.file_bytes {
            findings.push(folder.cap_finding(
                source.display(path),
                format!(
                    "the file is {size} bytes; the cap for one file is {}",
                    caps.file_bytes
                ),
            ));
            continue;
        }
        total += size;
        per_file(source, path, findings);
        if total > caps.total_bytes {
            findings.push(folder.cap_finding(
                name.clone(),
                format!(
                    "the folder `{name}` holds {total} bytes; the cap is {}",
                    caps.total_bytes
                ),
            ));
            // The folder has already failed, and the rest of it is exactly
            // what the cap says not to read.
            return;
        }
    }
}
