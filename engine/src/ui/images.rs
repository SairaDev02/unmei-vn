//! The plugin's images: every declared image is a PNG (spec §11, §15 rule 39).
//!
//! An image is judged by its declaration and its header, never by a decoder:
//! the name the manifest wrote must end `.png`, in either case as the font
//! extensions are read, and the file's first eight bytes must be the PNG
//! signature. A plugin therefore fails at the check for the same reason the
//! player would skip the texture at boot, so the check and the boot agree on
//! every image (rule 25). The image cap is [`super::caps`]'s: it measures the
//! header of every PNG in the folder, declared or not, and the signature this
//! pass judges is the header the cap already read.

use crate::finding::{rules, Finding, Location};
use crate::plugin_folder::png;

use super::caps::Headers;
use super::manifest::Manifest;
use super::source::Source;

/// Rule 39: every image the manifest declares has a `.png` name and PNG bytes.
/// A declared file the folder does not hold is left to the renderer, which logs
/// and skips it: the format rule speaks about the name and the bytes an author
/// shipped, and a missing file has neither.
pub(super) fn check(
    source: &dyn Source,
    manifest: &Manifest,
    headers: &Headers,
    findings: &mut Vec<Finding>,
) {
    for image in &manifest.images {
        let file = image.file.as_str();
        if !png::is_png(file) {
            findings.push(finding(
                source,
                file,
                format!(
                    "`{file}` is not a PNG; every plugin image has a `.png` name and PNG bytes"
                ),
            ));
            continue;
        }
        let Some(header) = headers.get(file) else {
            continue;
        };
        if !header.signature {
            findings.push(finding(
                source,
                file,
                format!("`{file}` is named `.png` but its bytes are not PNG"),
            ));
        }
    }
}

fn finding(source: &dyn Source, file: &str, message: String) -> Finding {
    Finding::new(
        source.display(file),
        Location::File,
        rules::UI_IMAGE_FORMAT,
        message,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The extension alone decides, in either case, and nothing else is a PNG.
    #[test]
    fn a_png_is_recognised_by_its_extension() {
        assert!(png::is_png("ornament/arch.png"));
        assert!(png::is_png("a/b/c/arch.PNG"));
        assert!(!png::is_png("ornament/arch.jpg"));
        assert!(!png::is_png("ornament/arch"));
        assert!(!png::is_png("png"));
    }
}
