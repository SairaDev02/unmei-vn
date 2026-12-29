//! The UI plugin's caps: §7's three file-level values and the ones that count
//! what a file holds, plus the PNG header the image cap reads.
//!
//! A cap is an error naming the cap and the value found, and each one is
//! inclusive: a file at 16 MiB passes and its next byte fails. The folder's
//! count and its totals are [`crate::plugin_folder`]'s, which reads the source's
//! sizes, so an oversized plugin is rejected without loading its files; only a
//! shipped PNG is opened, because its dimensions sit in its header. The three
//! caps that count what a file holds — 2,000 nodes and depth 32 in one surface
//! tree, 512 characters in one copy override — belong to the passes that parse
//! those files (tickets #106 and #107). Their values live here so the format's
//! one cap table has one home; the node pass reads the tree's two.

use std::collections::BTreeMap;

use crate::finding::{Finding, Location};
use crate::plugin_folder::png::{self, Header};

use super::source::Source;
use super::FOLDER;

/// Files in the plugin folder.
pub const MAX_FILES: usize = 256;

/// One file in the plugin folder.
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// Every file in the plugin folder, together.
pub const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

/// One side of a shipped image.
pub const MAX_IMAGE_SIDE: u32 = 4096;

/// Nodes in one surface tree, the root included.
pub const MAX_NODES: usize = 2_000;

/// Depth of one surface tree, the root counted as 1.
pub const MAX_DEPTH: usize = 32;

/// Characters in one copy override, the smallest of the caps.
pub const MAX_COPY_CHARS: usize = 512;

/// Entries in one `speakers` map (sounds and speaker style spec §4, §9).
pub const MAX_SPEAKERS: usize = 128;

/// Every shipped PNG's header, by path, as the passes after the caps read it.
pub(super) type Headers = BTreeMap<String, Header>;

pub(super) fn check(source: &dyn Source, findings: &mut Vec<Finding>) -> Headers {
    let mut headers = Headers::new();
    FOLDER.check_caps(source, findings, |source, path, findings| {
        if let Some(header) = image_side(source, path, findings) {
            headers.insert(path.to_string(), header);
        }
    });
    headers
}

/// One shipped PNG's dimensions, read once where the caps accept the file, so a
/// file the caps rejected is never opened for its header.
fn image_side(source: &dyn Source, path: &str, findings: &mut Vec<Finding>) -> Option<Header> {
    if !png::is_png(path) {
        return None;
    }
    let header = match png::read(source, path) {
        Ok(header) => header,
        Err(reason) => {
            findings.push(Finding::new(
                source.display(path),
                Location::File,
                FOLDER.rules().file_read,
                format!("cannot read the image: {reason}"),
            ));
            return None;
        }
    };
    if let Some((width, height)) = header.size {
        if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
            findings.push(Finding::new(
                source.display(path),
                Location::File,
                FOLDER.rules().cap,
                format!("the image is {width}x{height}; the cap is {MAX_IMAGE_SIDE} on each side"),
            ));
        }
    }
    Some(header)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_png_header_gives_its_dimensions() {
        let mut bytes = png::SIGNATURE.to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&4096u32.to_be_bytes());
        bytes.extend_from_slice(&2048u32.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(Header::of(&bytes).size, Some((4096, 2048)));
    }

    #[test]
    fn a_file_that_only_looks_like_a_png_has_no_dimensions() {
        let mut bytes = png::SIGNATURE.to_vec();
        bytes.extend_from_slice(&[0; 16]);
        assert_eq!(Header::of(&bytes).size, None);
        assert_eq!(Header::of(b"not a png at all, not even close").size, None);
    }
}
