//! §11's PNG rule for the images in `stage/`: every image is a `.png` file
//! whose bytes start with the PNG signature, and its header is at most 4096 px
//! on a side.
//!
//! An image is judged by its name and its header, never by a decoder, so the
//! check and the boot agree on every image without a renderer. The header is
//! [`crate::plugin_folder::png`]'s: the signature and the IHDR chunk's first
//! eight payload bytes, read as one bounded prefix, so a file the cap rejected
//! is never read for it.

use crate::finding::{rules, Finding, Location};
use crate::plugin_folder::png;
use crate::plugin_folder::{check_relative, Source};
use crate::plugin_value::Report;

use super::caps::MAX_IMAGE_SIDE;
use super::file;

/// Judge one authored reference to an image in `stage/` — a background's or an
/// ambient's `image` — reporting at `property`: the path must stay inside the
/// folder, name a file the folder lists and be a PNG. Returns the path when it
/// passed.
pub(super) fn reference(
    image: String,
    property: &str,
    source: &dyn Source,
    report: &mut Report,
) -> Option<String> {
    match check_relative(&image) {
        Err(reason) => {
            report.rule(property, rules::STAGE_PATH_ESCAPE, reason);
            None
        }
        Ok(()) if !source.paths().iter().any(|listed| listed == &image) => {
            report.rule(
                property,
                rules::STAGE_FILE_READ,
                format!("`{image}` is not a file in `stage/`"),
            );
            None
        }
        Ok(()) if image == file::FILE || !png::is_png(&image) => {
            report.rule(
                property,
                rules::STAGE_IMAGE_FORMAT,
                format!("`{image}` is not a PNG; every stage image has a `.png` name"),
            );
            None
        }
        Ok(()) => Some(image),
    }
}

/// Judge one file of the folder that is not `stage.ron`: its name and bytes
/// must be PNG, and its header must fit the §11 image cap.
pub(super) fn check(source: &dyn Source, path: &str, findings: &mut Vec<Finding>) {
    if !png::is_png(path) {
        findings.push(format_finding(
            source,
            path,
            format!("`{path}` is not a PNG; every stage image has a `.png` name and PNG bytes"),
        ));
        return;
    }
    let header = match png::read(source, path) {
        Ok(header) => header,
        Err(reason) => {
            findings.push(Finding::new(
                source.display(path),
                Location::File,
                rules::STAGE_FILE_READ,
                format!("cannot read the image: {reason}"),
            ));
            return;
        }
    };
    if !header.signature {
        findings.push(format_finding(
            source,
            path,
            format!("`{path}` is named `.png` but its bytes are not PNG"),
        ));
        return;
    }
    let Some((width, height)) = header.size else {
        return;
    };
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        findings.push(Finding::new(
            source.display(path),
            Location::File,
            rules::STAGE_CAP,
            format!("the image is {width}x{height}; the cap is {MAX_IMAGE_SIDE} on each side"),
        ));
    }
}

fn format_finding(source: &dyn Source, path: &str, message: String) -> Finding {
    Finding::new(
        source.display(path),
        Location::File,
        rules::STAGE_IMAGE_FORMAT,
        message,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_png_is_recognised_by_its_extension() {
        assert!(png::is_png("rain.png"));
        assert!(png::is_png("ambient/rain.PNG"));
        assert!(!png::is_png("rain.jpg"));
        assert!(!png::is_png("rain"));
        assert!(!png::is_png("png"));
    }

    #[test]
    fn a_png_header_gives_its_dimensions() {
        let mut bytes = png::SIGNATURE.to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&4096u32.to_be_bytes());
        bytes.extend_from_slice(&2048u32.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(png::Header::of(&bytes).size, Some((4096, 2048)));
    }

    #[test]
    fn a_file_that_only_looks_like_a_png_has_no_dimensions() {
        let mut bytes = png::SIGNATURE.to_vec();
        bytes.extend_from_slice(&[0; 16]);
        assert_eq!(png::Header::of(&bytes).size, None);
        assert_eq!(
            png::Header::of(b"not a png at all, not even close").size,
            None
        );
    }
}
